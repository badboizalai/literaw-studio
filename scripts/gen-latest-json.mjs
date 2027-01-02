// Builds latest.json (SPEC-D03, REQ-D03-21) from the tag, the signed installer's .sig and the changelogs.
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'

const ANNOTATIONS = ['$schema', '$id', '$comment', '$defs', 'title', 'description']

// shortcut: only the keywords this schema uses (an unknown one throws); switch to ajv if it grows.
function errors(root, rule, value, path) {
  const out = []
  const fail = what => out.push(`${path} ${what}`)
  const child = (r, v, p) => out.push(...errors(root, r, v, p))
  const isObject = value !== null && typeof value === 'object' && !Array.isArray(value)
  for (const [key, arg] of Object.entries(rule)) {
    if (ANNOTATIONS.includes(key)) continue
    switch (key) {
      case '$ref':
        child(arg.slice(2).split('/').reduce((node, part) => node[part], root), value, path)
        break
      case 'oneOf':
        if (arg.filter(r => errors(root, r, value, path).length === 0).length !== 1) fail('matches no single shape')
        break
      case 'type': {
        const ok = { object: isObject, array: Array.isArray(value), string: typeof value === 'string',
          integer: Number.isInteger(value) }[arg]
        if (!ok) fail(`is not ${arg}`)
        break
      }
      case 'required':
        if (isObject) for (const name of arg) if (!Object.hasOwn(value, name)) fail(`lacks ${name}`)
        break
      case 'properties':
        if (isObject) for (const [name, r] of Object.entries(arg)) {
          if (Object.hasOwn(value, name)) child(r, value[name], `${path}.${name}`)
        }
        break
      case 'additionalProperties':
        if (arg !== false) throw new Error(`schema: unsupported additionalProperties at ${path}`)
        if (isObject) for (const name of Object.keys(value)) {
          if (!Object.hasOwn(rule.properties ?? {}, name)) fail(`has unknown ${name}`)
        }
        break
      case 'items':
        if (Array.isArray(value)) value.forEach((v, i) => child(arg, v, `${path}[${i}]`))
        break
      case 'uniqueItems':
        if (arg && Array.isArray(value) && new Set(value).size !== value.length) fail('has duplicates')
        break
      case 'enum':
        if (!arg.includes(value)) fail(`is not one of ${arg.join(', ')}`)
        break
      case 'pattern':
        if (typeof value === 'string' && !new RegExp(arg, 'u').test(value)) fail(`does not match ${arg}`)
        break
      case 'format':
        if (arg !== 'date-time') throw new Error(`schema: unsupported format ${arg}`)
        if (typeof value === 'string' && !(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)$/.test(value)
          && !Number.isNaN(Date.parse(value)))) fail('is not a date-time')
        break
      case 'minLength':
        if (typeof value === 'string' && [...value].length < arg) fail(`is shorter than ${arg}`)
        break
      case 'maxLength':
        if (typeof value === 'string' && [...value].length > arg) fail(`is longer than ${arg}`)
        break
      case 'minimum':
        if (typeof value === 'number' && value < arg) fail(`is below ${arg}`)
        break
      case 'maximum':
        if (typeof value === 'number' && value > arg) fail(`is above ${arg}`)
        break
      default:
        throw new Error(`schema: unsupported keyword ${key}`)
    }
  }
  return out
}

/** Throws unless `value` matches `#/$defs/<def>` of the manifest schema. */
export function validate(schema, def, value) {
  const found = errors(schema, schema.$defs[def], value, def)
  if (found.length) throw new Error(`schema: ${found.join('; ')}`)
}

function releaseNotes(path, version) {
  const lines = readFileSync(path, 'utf8').split(/\r?\n/)
  const escaped = version.replace(/[.+]/g, '\\$&')
  const heading = new RegExp(`^## \\[?v?${escaped}\\]?(\\s|$)`)
  const start = lines.findIndex(line => heading.test(line))
  const rest = start < 0 ? [] : lines.slice(start + 1)
  const end = rest.findIndex(line => /^##? /.test(line))
  const notes = rest.slice(0, end < 0 ? undefined : end).join('\n')
    // The updater's Markdown subset has lists and bold, no headings.
    .replace(/^#{3,} +(.*)$/gm, '**$1**').trim()
  if (!notes) throw new Error(`${path}: no notes for ${version}`)
  return notes
}

function main(argv) {
  const { values } = parseArgs({ args: argv, options: Object.fromEntries(
    ['tag', 'dist', 'changelog', 'schema', 'out', 'base-url'].map(name => [name, { type: 'string' }])) })
  for (const name of ['tag', 'dist', 'changelog', 'schema', 'out']) {
    if (!values[name]) throw new Error(`Missing --${name}`)
  }
  if (!values.tag.startsWith('v')) throw new Error(`tag must look like v1.2.3, got ${values.tag}`)
  // No default domain: a placeholder must never reach a published manifest unnoticed.
  const base = values['base-url'] || process.env.LITERAW_DL_BASE_URL
  if (!base) throw new Error('Missing --base-url (or LITERAW_DL_BASE_URL), e.g. https://dl.<domain>')

  const version = values.tag.slice(1)
  const name = `LiteRAW-Studio_${version}_x64-setup.exe`
  const installer = readFileSync(join(values.dist, name))
  const notes = releaseNotes(values.changelog, version)
  const english = releaseNotes(values.changelog.replace(/\.md$/, '.en.md'), version)
  const manifest = {
    version,
    notes,
    notes_en: english,
    pub_date: new Date().toISOString(),
    platforms: { 'windows-x86_64': {
      signature: readFileSync(join(values.dist, `${name}.sig`), 'utf8').trim(),
      url: `${base.replace(/\/+$/, '')}/v${version}/${name}`,
      size: installer.length,
      sha256: createHash('sha256').update(installer).digest('hex'),
    } },
  }
  validate(JSON.parse(readFileSync(values.schema, 'utf8')), 'client', manifest)
  writeFileSync(values.out, `${JSON.stringify(manifest, null, 2)}\n`)
  // release.yml's `publish` job uses this as the GitHub release body.
  writeFileSync(join(dirname(values.out), 'CHANGELOG_RELEASE.md'), `${notes}\n\n---\n\n${english}\n`)
  console.log(`latest.json OK: ${version}`)
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    main(process.argv.slice(2))
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
