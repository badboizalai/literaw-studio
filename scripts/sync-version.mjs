import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { test } from 'node:test'

const root = fileURLToPath(new URL('../', import.meta.url))
const app = 'crates/literaw-app'
const readJson = (path, directory = root) => JSON.parse(readFileSync(join(directory, path), 'utf8'))

if (process.env.NODE_TEST_CONTEXT) {
  // TC-INT-PKG-001
  test('release and offline layers match the bundle contract', () => {
    const spec = 'specs/features/SPEC-D01-nsis-installer-portable/contracts'
    const { $comment, $offlineOverride, ...expected } = readJson(`${spec}/tauri.bundle.conf.json`)
    // The implemented runtime manifest also requires the CRT imported by ONNX Runtime.
    expected.bundle.resources['resources/runtime/msvcp140_1.dll'] = 'msvcp140_1.dll'
    const base = readJson(`${app}/tauri.conf.json`)
    const releasePatch = readJson(`${app}/tauri.release.conf.json`)
    assert.equal(releasePatch.bundle.windows.signCommand, null)
    const release = merge(base, releasePatch)
    assert.deepEqual(
      Object.fromEntries(Object.keys(expected).map(key => [key, release[key]])),
      merge({}, expected),
    )
    assert.equal(base.identifier, release.identifier)
    const offline = readJson(`${app}/tauri.offline.conf.json`)
    assert.deepEqual(offline, $offlineOverride)
    assert.deepEqual(merge(release, offline), merge(merge(base, expected), $offlineOverride))
  })

  // TC-INT-PKG-001
  test('check rejects config or tag drift and preserves prerelease SemVer', t => {
    const fixture = mkdtempSync(join(tmpdir(), 'literaw-version-'))
    t.after(() => rmSync(fixture, { recursive: true, force: true }))
    for (const file of ['Cargo.toml', `${app}/package.json`,
      `${app}/tauri.conf.json`, `${app}/tauri.release.conf.json`, `${app}/tauri.offline.conf.json`,
      'scripts/sync-version.mjs']) {
      cpSync(join(root, file), join(fixture, file))
    }
    writeFileSync(join(fixture, 'Cargo.toml'), '[workspace.package]\nversion = "0.9.0-beta.1"\n')
    for (const name of ['package.json', 'tauri.conf.json']) {
      const path = `${app}/${name}`
      writeFileSync(join(fixture, path), JSON.stringify({ ...readJson(path, fixture), version: '0.9.0-beta.1' }))
    }
    const check = tag => spawnSync(process.execPath, ['scripts/sync-version.mjs', '--check', '--tag', tag], {
      cwd: fixture, encoding: 'utf8', env: { ...process.env, NODE_TEST_CONTEXT: '' },
    })
    const pass = check('v0.9.0-beta.1')
    assert.equal(pass.status, 0, pass.stderr)
    assert.match(check('v0.9.0').stderr, /tag.*0\.9\.0-beta\.1/i)
    const resource = spawnSync(process.execPath, ['scripts/sync-version.mjs', '--resource-config'], {
      cwd: fixture, encoding: 'utf8',
      env: { ...process.env, NODE_TEST_CONTEXT: '', GITHUB_RUN_NUMBER: '42',
        TAURI_CONFIG: '{"bundle":{"windows":{"webviewInstallMode":{"type":"offlineInstaller"}}}}' },
    })
    assert.equal(resource.status, 0, resource.stderr)
    assert.deepEqual(JSON.parse(resource.stdout), {
      version: '0.9.0-beta.1+42',
      bundle: { windows: { webviewInstallMode: { type: 'offlineInstaller' } } },
    })
    const path = `${app}/tauri.conf.json`
    writeFileSync(join(fixture, path), JSON.stringify({ ...readJson(path, fixture), version: '0.9.0' }))
    assert.match(check('v0.9.0-beta.1').stderr, /tauri\.conf\.json.*0\.9\.0-beta\.1/)
  })

  // TC-INT-PKG-001
  test('Windows NSIS smoke builds both variants and checks the PE version', {
    skip: process.platform !== 'win32' || process.env.LITERAW_NSIS_SMOKE !== '1',
  }, t => {
    const target = 'x86_64-pc-windows-msvc'
    const targetDir = mkdtempSync(join(tmpdir(), 'literaw-nsis-'))
    t.after(() => rmSync(targetDir, { recursive: true, force: true }))
    const output = join(targetDir, target, 'release')
    const installers = join(output, 'bundle', 'nsis')
    const env = {
      ...process.env,
      NODE_TEST_CONTEXT: '',
      GITHUB_RUN_NUMBER: process.env.GITHUB_RUN_NUMBER ?? '42',
      CARGO_TARGET_DIR: targetDir,
    }

    for (const configs of [
      ['--config', 'tauri.release.conf.json'],
      ['--config', 'tauri.release.conf.json', '--config', 'tauri.offline.conf.json'],
    ]) {
      const result = spawnSync('pnpm', ['tauri', 'build', '--target', target, ...configs, '--bundles', 'nsis'], {
        cwd: root, env, shell: true, stdio: 'inherit',
      })
      if (result.error) throw result.error
      assert.equal(result.status, 0, configs.join(' '))
      assert.ok(readdirSync(installers).some(name => name.endsWith('-setup.exe')))
      const version = spawnSync(process.execPath, ['scripts/sync-version.mjs', '--check',
        '--exe', join(output, 'literaw-studio.exe')], { cwd: root, env, encoding: 'utf8' })
      assert.equal(version.status, 0, version.stderr)
      assert.match(version.stdout, /Windows file version OK/)
      rmSync(installers, { recursive: true })
    }
  })
}

function merge(base, patch) {
  if (patch === null || typeof patch !== 'object' || Array.isArray(patch)) return patch
  const result = { ...base }
  for (const [key, value] of Object.entries(patch)) {
    if (value === null) delete result[key]
    else result[key] = merge(result[key], value)
  }
  return result
}

function versionParts(version) {
  const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([\da-zA-Z-]+(?:\.[\da-zA-Z-]+)*))?(?:\+([\da-zA-Z-]+(?:\.[\da-zA-Z-]+)*))?$/.exec(version)
  if (!match || match[4]?.split('.').some(part => /^0\d+$/.test(part))) {
    throw new Error(`Invalid workspace SemVer: ${version}`)
  }
  const core = match.slice(1, 4)
  const build = process.env.GITHUB_RUN_NUMBER ?? '0'
  if (!/^\d+$/.test(build) || [...core, build].some(part => Number(part) > 65535)) {
    throw new Error('Windows version components must be integers in 0..65535')
  }
  return { core: core.join('.'), build: Number(build), prerelease: match[4] }
}

function workspaceVersion() {
  const cargo = readFileSync(join(root, 'Cargo.toml'), 'utf8')
  const packageTable = cargo.split(/^\s*\[workspace\.package\]\s*$/m)[1]?.split(/^\s*\[/m)[0]
  const version = packageTable?.match(/^\s*version\s*=\s*"([^"]+)"\s*(?:#.*)?$/m)?.[1]
  if (!version) throw new Error('Missing [workspace.package] version in Cargo.toml')
  return version
}

function checkVersion(args) {
  let tag = process.env.GITHUB_REF_TYPE === 'tag' ? process.env.GITHUB_REF_NAME : undefined
  let exe
  while (args.length) {
    const option = args.shift()
    const value = args.shift()
    if (!value || value.startsWith('--')) throw new Error(`Missing value for ${option}`)
    if (option === '--tag') tag = value
    else if (option === '--exe') exe = value
    else throw new Error(`Unknown option: ${option}`)
  }

  const version = workspaceVersion()
  const { core, build } = versionParts(version)
  const base = readJson(`${app}/tauri.conf.json`)
  const release = merge(base, readJson(`${app}/tauri.release.conf.json`))
  const offline = merge(release, readJson(`${app}/tauri.offline.conf.json`))
  for (const [name, actual] of [
    ['package.json', readJson(`${app}/package.json`).version],
    ['tauri.conf.json', base.version],
    ['release config', release.version],
    ['offline config', offline.version],
  ]) {
    if (actual !== version) throw new Error(`${name}: expected ${version}, got ${actual}`)
  }
  if (tag !== undefined && tag !== `v${version}`) {
    throw new Error(`tag: expected v${version}, got ${tag}`)
  }

  if (exe) {
    const result = spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
      '$v = (Get-Item -LiteralPath $env:LITERAW_VERSION_EXE -ErrorAction Stop).VersionInfo; "{0}.{1}.{2}.{3}" -f $v.FileMajorPart,$v.FileMinorPart,$v.FileBuildPart,$v.FilePrivatePart',
    ], { encoding: 'utf8', env: { ...process.env, LITERAW_VERSION_EXE: exe } })
    if (result.error) throw result.error
    if (result.status !== 0) throw new Error(result.stderr.trim() || 'Could not read executable version')
    const actual = result.stdout.trim()
    if (actual !== `${core}.${build}`) {
      throw new Error(`${exe}: expected Windows file version ${core}.${build}, got ${actual}`)
    }
    console.log(`Windows file version OK: ${actual}`)
  }
  console.log(`Version OK: ${version}${tag ? ` (tag ${tag})` : ''}`)
}

if (!process.env.NODE_TEST_CONTEXT) {
  try {
    const [mode, ...args] = process.argv.slice(2)
    if (mode === '--check') checkVersion(args)
    else if (mode === '--resource-config' && args.length === 0) {
      const { core, build, prerelease } = versionParts(workspaceVersion())
      const config = JSON.parse(process.env.TAURI_CONFIG ?? '{}')
      config.version = `${core}${prerelease ? `-${prerelease}` : ''}+${build}`
      console.log(JSON.stringify(config))
    } else throw new Error('Usage: node scripts/sync-version.mjs --check [--tag vVERSION] [--exe PATH]')
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
