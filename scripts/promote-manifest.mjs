// Writes the channel record `update/<channel>` to Workers KV (SPEC-D03, REQ-D03-21/-22) with an audit trail.
// Env: CF_API_TOKEN, CF_ACCOUNT_ID, CF_KV_NAMESPACE_ID. `--dry-run` uses no network and prints the record.
import { appendFileSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { isDeepStrictEqual, parseArgs } from 'node:util'

import { validate } from './gen-latest-json.mjs'

const schema = JSON.parse(readFileSync(new URL('../packaging/update-manifest.schema.json', import.meta.url), 'utf8'))

function kv(env, channel, fetchFn) {
  for (const name of ['CF_API_TOKEN', 'CF_ACCOUNT_ID', 'CF_KV_NAMESPACE_ID']) {
    if (!env[name]) throw new Error(`Missing environment variable ${name}`)
  }
  const url = `https://api.cloudflare.com/client/v4/accounts/${env.CF_ACCOUNT_ID}`
    + `/storage/kv/namespaces/${env.CF_KV_NAMESPACE_ID}/values/${encodeURIComponent(`update/${channel}`)}`
  const headers = { Authorization: `Bearer ${env.CF_API_TOKEN}` }
  return {
    async get() {
      const response = await fetchFn(url, { headers })
      // Only 404 means "no record": anything else must not lead to an overwrite of blocks and audit.
      if (response.status === 404) return null
      if (!response.ok) throw new Error(`KV read failed: HTTP ${response.status}`)
      return response.json()
    },
    async put(record) {
      const response = await fetchFn(url, { method: 'PUT', headers, body: JSON.stringify(record) })
      if (!response.ok) throw new Error(`KV write failed: HTTP ${response.status}`)
    },
  }
}

function change(old, channel, options) {
  const { action = 'promote', version } = options
  if (!['promote', 'rollout', 'block', 'unblock'].includes(action)) throw new Error(`Unknown --action ${action}`)
  if (action !== 'promote' && !old) throw new Error(`no record for channel ${channel}`)
  const percent = () => {
    const value = options.rollout ? Number(options.rollout) : NaN
    if (![0, 10, 30, 100].includes(value)) throw new Error('--rollout must be 0, 10, 30 or 100')
    return value
  }
  if (action === 'promote') {
    if (!options.manifest) throw new Error('Missing --manifest')
    const manifest = JSON.parse(readFileSync(options.manifest, 'utf8'))
    validate(schema, 'client', manifest)
    if (channel === 'stable' && manifest.version.includes('-')) {
      throw new Error(`stable channel cannot take prerelease ${manifest.version}`)
    }
    return { blocked_versions: [], ...old, ...manifest, channel, rollout_percent: percent() }
  }
  if (action === 'rollout') {
    if (version && version !== old.version) {
      throw new Error(`channel ${channel} serves ${old.version}, not ${version}`)
    }
    return { ...old, rollout_percent: percent() }
  }
  if (!version) throw new Error(`--version is required to ${action}`)
  const others = old.blocked_versions.filter(v => v !== version)
  return { ...old, blocked_versions: action === 'unblock' ? others : [...others, version] }
}

// shortcut: read-modify-write without a lock; give the workflows one `concurrency` group if promotes can race.
export async function run(argv, env = process.env, fetchFn = fetch) {
  const { values } = parseArgs({ args: argv, options: {
    ...Object.fromEntries(['channel', 'action', 'manifest', 'rollout', 'version', 'actor', 'run', 'current', 'audit-log']
      .map(name => [name, { type: 'string' }])),
    'dry-run': { type: 'boolean' },
  } })
  const { channel, actor } = values
  if (!['stable', 'beta'].includes(channel)) throw new Error('--channel must be stable or beta')
  if (!actor) throw new Error('Missing --actor')
  const dryRun = values['dry-run']
  if (values.current && !dryRun) throw new Error('--current is only for --dry-run')

  const store = dryRun ? null : kv(env, channel, fetchFn)
  const old = store ? await store.get()
    : values.current ? JSON.parse(readFileSync(values.current, 'utf8')) : null
  if (old) validate(schema, 'server', old)
  const record = change(old, channel, values)

  const at = new Date().toISOString()
  const entries = ['version', 'rollout_percent', 'blocked_versions']
    .filter(field => !isDeepStrictEqual(old?.[field] ?? null, record[field])
      && !(field === 'blocked_versions' && !old && record[field].length === 0))
    .map(field => ({ at, by: actor, ...(values.run && { run_id: values.run }),
      field, old: old?.[field] ?? null, new: record[field] }))
  record.audit = [...(old?.audit ?? []), ...entries]
  validate(schema, 'server', record)

  await store?.put(record)
  appendFileSync(values['audit-log'] ?? 'promote-audit.jsonl', entries.map(e => `${JSON.stringify(e)}\n`).join(''))
  return record
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    console.log(JSON.stringify(await run(process.argv.slice(2))))
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
