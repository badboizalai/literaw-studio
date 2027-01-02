import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { test } from 'node:test'

import { validate } from '../gen-latest-json.mjs'
import { run as promote } from '../promote-manifest.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const schemaPath = join(root, 'packaging/update-manifest.schema.json')
const schema = JSON.parse(readFileSync(schemaPath, 'utf8'))
const signature = 'A'.repeat(200)
const noNetwork = `data:text/javascript,globalThis.fetch=()=>{throw new Error('network used')}`

function fixture(t, version = '1.2.0') {
  const dir = mkdtempSync(join(tmpdir(), 'literaw-latest-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const exe = `LiteRAW-Studio_${version}_x64-setup.exe`
  writeFileSync(join(dir, exe), 'installer bytes')
  writeFileSync(join(dir, `${exe}.sig`), `${signature}\n`)
  writeFileSync(join(dir, 'CHANGELOG.md'),
    `# Nhật ký\n\n## [${version}] - 2027-01-02\n\n### Sửa lỗi\n- Lỗi A\n\n## 1.1.0 — 01/01/2027\n- Cũ\n`)
  writeFileSync(join(dir, 'CHANGELOG.en.md'), `## ${version}\n- Bug A\n`)
  return dir
}

const node = (dir, script, args, env = {}) => spawnSync(process.execPath,
  ['--import', noNetwork, join(root, 'scripts', script), ...args],
  { cwd: dir, encoding: 'utf8', env: { ...process.env, NODE_TEST_CONTEXT: '', ...env } })

const generate = (dir, tag = 'v1.2.0', extra = ['--base-url', 'https://dl.literaw.example']) =>
  node(dir, 'gen-latest-json.mjs', ['--tag', tag, '--dist', dir, '--changelog', 'CHANGELOG.md',
    '--schema', schemaPath, '--out', 'latest.json', ...extra], { LITERAW_DL_BASE_URL: '' })

const read = (dir, file) => JSON.parse(readFileSync(join(dir, file), 'utf8'))

// TC-INT-UPD-014
test('packaging schema is the approved contract', () => {
  const contract = 'specs/features/SPEC-D03-auto-update/contracts/update-manifest.schema.json'
  assert.deepEqual(schema, JSON.parse(readFileSync(join(root, contract), 'utf8')))
})

// TC-INT-UPD-014
test('schema check rejects bad manifests', () => {
  const good = {
    version: '1.2.0', notes: 'x', pub_date: '2027-01-02T00:00:00Z',
    platforms: { 'windows-x86_64': { signature, url: 'https://dl.a.example/v1.2.0/LiteRAW-Studio_1.2.0_x64-setup.exe' } },
  }
  validate(schema, 'client', good)
  const platform = good.platforms['windows-x86_64']
  for (const bad of [
    { ...good, version: '1.2' },
    { ...good, extra: 1 },
    { ...good, notes: 'x'.repeat(4001) },
    { ...good, pub_date: 'yesterday' },
    { ...good, platforms: {} },
    { ...good, platforms: { 'windows-x86_64': { ...platform, signature: 'short' } } },
    { ...good, platforms: { 'windows-x86_64': { ...platform, url: 'http://evil.example/a.exe' } } },
    { ...good, platforms: { 'windows-x86_64': { ...platform, size: 1.5 } } },
  ]) assert.throws(() => validate(schema, 'client', bad), /schema/)
  assert.throws(() => validate(schema, 'server', good), /schema/)
})

// TC-INT-UPD-014
test('latest.json is built from tag, signature and changelog', t => {
  const dir = fixture(t)
  const result = generate(dir)
  assert.equal(result.status, 0, result.stderr)
  const latest = read(dir, 'latest.json')
  validate(schema, 'client', latest)
  assert.equal(latest.version, '1.2.0')
  assert.equal(latest.notes, '**Sửa lỗi**\n- Lỗi A')
  assert.equal(latest.notes_en, '- Bug A')
  const platform = latest.platforms['windows-x86_64']
  assert.equal(platform.signature, signature)
  assert.equal(platform.size, 15)
  assert.match(platform.sha256, /^[0-9a-f]{64}$/)
  assert.equal(platform.url, 'https://dl.literaw.example/v1.2.0/LiteRAW-Studio_1.2.0_x64-setup.exe')
  assert.equal(readFileSync(join(dir, 'CHANGELOG_RELEASE.md'), 'utf8'),
    '**Sửa lỗi**\n- Lỗi A\n\n---\n\n- Bug A\n')
})

// TC-INT-UPD-014
test('latest.json is not written on bad input', t => {
  const dir = fixture(t)
  for (const [tag, extra, error] of [
    ['v1.3.0', undefined, /1\.3\.0/],
    ['1.2.0', undefined, /tag/],
    ['v1.2.0', [], /base-url/],
    ['v1.2.0', ['--base-url', 'https://evil.example'], /schema/],
  ]) {
    const result = generate(dir, tag, extra)
    assert.equal(result.status, 1)
    assert.match(result.stderr, error)
  }
  writeFileSync(join(dir, 'CHANGELOG.en.md'), '## 1.1.0\n- old\n')
  assert.match(generate(dir).stderr, /CHANGELOG\.en\.md/)
  assert.equal(existsSync(join(dir, 'latest.json')), false)
})

// TC-INT-UPD-014
test('promote --dry-run runs offline, writes audit JSONL and no KV', t => {
  const dir = fixture(t)
  assert.equal(generate(dir).status, 0)
  const result = node(dir, 'promote-manifest.mjs', ['--channel', 'stable', '--manifest', 'latest.json',
    '--rollout', '10', '--actor', 'me', '--run', '7', '--dry-run'], { CF_API_TOKEN: '' })
  assert.equal(result.status, 0, result.stderr)
  const record = JSON.parse(result.stdout)
  validate(schema, 'server', record)
  assert.equal(record.rollout_percent, 10)
  const audit = readFileSync(join(dir, 'promote-audit.jsonl'), 'utf8').trim().split('\n').map(JSON.parse)
  assert.deepEqual(audit.map(a => [a.field, a.old, a.new, a.by, a.run_id]),
    [['version', null, '1.2.0', 'me', '7'], ['rollout_percent', null, 10, 'me', '7']])
})

// TC-INT-UPD-014
test('rollout, block and unblock change only their field and keep history', async t => {
  const dir = fixture(t)
  assert.equal(generate(dir).status, 0)
  const call = async (...args) => {
    const record = await promote(['--channel', 'stable', '--actor', 'me', '--dry-run',
      '--audit-log', join(dir, 'audit.jsonl'), ...args], {})
    writeFileSync(join(dir, 'record.json'), JSON.stringify(record))
    return record
  }
  const current = ['--current', join(dir, 'record.json')]
  await call('--manifest', join(dir, 'latest.json'), '--rollout', '10')
  assert.equal((await call(...current, '--action', 'rollout', '--rollout', '30', '--version', '')).rollout_percent, 30)
  const blocked = await call(...current, '--action', 'block', '--version', '1.2.0', '--rollout', '30')
  assert.deepEqual(blocked.blocked_versions, ['1.2.0'])
  assert.equal(blocked.audit.length, 4)
  const next = await call(...current, '--manifest', join(dir, 'latest.json'), '--rollout', '10')
  assert.deepEqual(next.blocked_versions, ['1.2.0'], 'a new promote keeps blocks')
  const unblocked = await call(...current, '--action', 'unblock', '--version', '1.2.0')
  assert.deepEqual(unblocked.blocked_versions, [])

  for (const [args, error] of [
    [[...current, '--action', 'rollout', '--rollout', '50'], /rollout/],
    [[...current, '--action', 'rollout', '--rollout', '30', '--version', '9.9.9'], /9\.9\.9/],
    [[...current, '--action', 'block'], /version/],
    [['--action', 'rollout', '--rollout', '30'], /no record/],
    [['--action', 'delete'], /action/],
  ]) await assert.rejects(call(...args), error)

  const beta = { ...read(dir, 'latest.json'), version: '1.3.0-beta.1' }
  writeFileSync(join(dir, 'beta.json'), JSON.stringify(beta))
  await assert.rejects(call('--manifest', join(dir, 'beta.json'), '--rollout', '10'), /stable/)
})

// TC-INT-UPD-014
test('promote writes KV and never overwrites after a failed read', async t => {
  const dir = fixture(t)
  assert.equal(generate(dir).status, 0)
  const args = ['--channel', 'stable', '--manifest', join(dir, 'latest.json'), '--rollout', '10',
    '--actor', 'me', '--audit-log', join(dir, 'audit.jsonl')]
  const env = { CF_API_TOKEN: 'secret', CF_ACCOUNT_ID: 'acc', CF_KV_NAMESPACE_ID: 'ns' }
  const calls = []
  const api = status => async (url, init = {}) => {
    calls.push([init.method ?? 'GET', url, init.body])
    return new Response('{}', { status: init.method ? 200 : status })
  }
  await assert.rejects(promote(args, env, api(500)), /500/)
  assert.deepEqual(calls.map(c => c[0]), ['GET'])
  assert.equal(existsSync(join(dir, 'audit.jsonl')), false)

  calls.length = 0
  await promote(args, env, api(404))
  assert.deepEqual(calls.map(c => c[0]), ['GET', 'PUT'])
  assert.equal(calls[1][1],
    'https://api.cloudflare.com/client/v4/accounts/acc/storage/kv/namespaces/ns/values/update%2Fstable')
  validate(schema, 'server', JSON.parse(calls[1][2]))
  await assert.rejects(promote(args, {}, api(404)), /CF_API_TOKEN/)
})
