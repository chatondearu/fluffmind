// node --test scripts/android-signing.test.mjs
// Throwaway keys in temp folders, a fake `gh` and a fake `java`. The tests that make keys need
// keytool, jarsigner, sops and age: FLUFFMIND_REQUIRE_SIGNING_TOOLS=1 (CI) turns their skip
// into a failure. FLUFFMIND_TEST_AAB signs that unsigned bundle instead of a made-up one.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import { test } from 'node:test'

const SCRIPT = join(import.meta.dirname, 'android-signing.mjs')
const VERSION = readFileSync(join(import.meta.dirname, '../crates/fluffmind-server/Cargo.toml'), 'utf8')
  .match(/^version = "(.+)"$/m)[1]
const PQ_SHAPED = `age1pq1${'q'.repeat(1952)}`

const has = (command, args) => spawnSync(command, args).status === 0
const needs = (...tools) => {
  const missing = tools.filter(([command, args]) => !has(command, args)).map(([command]) => command)
  return missing.length > 0 && !process.env.FLUFFMIND_REQUIRE_SIGNING_TOOLS && `${missing.join(', ')} missing`
}
const JDK = [['keytool', ['-help']], ['jarsigner', ['-help']], ['jar', ['--version']]]
const AGE = [['sops', ['--version']], ['age-keygen', ['--version']]]

/** A folder holding the signing root, a release-keys checkout, fake tools and the temp dir. */
function sandbox(callback) {
  const dir = mkdtempSync(join(tmpdir(), 'fluffmind-signing-test-'))
  const paths = Object.fromEntries(['root', 'keys', 'bin', 'tmp', 'gh'].map(name => [name, join(dir, name)]))
  for (const path of Object.values(paths)) mkdirSync(path)
  mkdirSync(join(paths.keys, '.git'))
  const env = {
    ...process.env,
    FLUFFMIND_SIGNING_ROOT: paths.root,
    // Where the script puts clear keys: it must be empty afterwards.
    XDG_RUNTIME_DIR: paths.tmp,
    PATH: `${paths.bin}${delimiter}${process.env.PATH}`,
    FAKE_GH: paths.gh,
  }
  const signing = (args, extra = {}) => {
    const result = spawnSync(process.execPath, [SCRIPT, ...args], { encoding: 'utf8', env: { ...env, ...extra } })
    assert.deepEqual(readdirSync(paths.tmp), [], 'a clear file stayed behind')
    return { ...result, output: `${result.stdout}${result.stderr}` }
  }
  try {
    callback({ dir, ...paths, signing })
  }
  finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

function fake(bin, name, source) {
  const file = join(bin, name)
  writeFileSync(file, `#!${process.execPath}\nconst fs = require('node:fs')\nconst argv = process.argv.slice(2)\n${source}`)
  chmodSync(file, 0o755)
}

// `gh api`, `secret list|set|delete`: secrets are files of FAKE_GH.
const FAKE_GH = `
const file = name => process.env.FAKE_GH + '/' + name
if (argv[0] === 'api' && argv[1].endsWith('/deployment-branch-policies')) {
  console.log(JSON.stringify({ branch_policies: [{ name: 'v*', type: process.env.FAKE_BRANCH_RULE ? 'branch' : 'tag' }] }))
}
else if (argv[0] === 'api') {
  console.log(JSON.stringify({
    protection_rules: process.env.FAKE_UNPROTECTED ? [] : [{ type: 'required_reviewers' }],
    deployment_branch_policy: process.env.FAKE_ANY_REF ? null : { custom_branch_policies: true },
  }))
}
else if (argv[1] === 'list') console.log(JSON.stringify(fs.readdirSync(process.env.FAKE_GH).map(name => ({ name }))))
else if (argv[1] === 'set') {
  if (argv[2] === process.env.FAKE_FAIL) process.exit(1)
  fs.writeFileSync(file(argv[2]), fs.readFileSync(0))
}
else fs.rmSync(file(argv[2]))
`

const fingerprint = (root, name) => join(root, `android/signing/${name}.sha256`)

function commitFingerprint(root, name, digest) {
  mkdirSync(join(root, 'android/signing'), { recursive: true })
  writeFileSync(fingerprint(root, name), `${digest}\n`)
}

test('app-key takes two post-quantum recipients and a checkout outside this repository', () => sandbox(({ dir, keys, signing }) => {
  const classic = `age1${'q'.repeat(58)}`
  assert.match(signing(['app-key', keys, PQ_SHAPED, classic, 'Org']).stderr, /usage/)
  assert.match(signing(['app-key', keys, PQ_SHAPED, PQ_SHAPED, 'Org, C=FR']).stderr, /organisation name/)
  assert.match(signing(['app-key', dir, PQ_SHAPED, PQ_SHAPED, 'Org']).stderr, /not a git checkout/)
  const here = join(import.meta.dirname, '..')
  assert.match(signing(['app-key', here, PQ_SHAPED, PQ_SHAPED, 'Org']).stderr, /inside this repository/)
}))

test('app-key never overwrites a key or a fingerprint', () => sandbox(({ root, keys, signing }) => {
  const args = ['app-key', keys, PQ_SHAPED, PQ_SHAPED, 'Org']
  commitFingerprint(root, 'app-signing', 'a'.repeat(64))
  assert.match(signing(args).stderr, /not overwriting/)
  rmSync(fingerprint(root, 'app-signing'))
  mkdirSync(join(keys, 'fluffmind'))
  writeFileSync(join(keys, 'fluffmind/app-signing.sops.yaml'), 'kept')
  assert.match(signing(args).stderr, /not overwriting/)
  assert.equal(readFileSync(join(keys, 'fluffmind/app-signing.sops.yaml'), 'utf8'), 'kept')
}))

test('upload-key refuses an unprotected environment, existing secrets and an existing fingerprint', () => sandbox(({ root, bin, gh, signing }) => {
  fake(bin, 'gh', FAKE_GH)
  assert.match(signing(['upload-key', 'Org'], { FAKE_UNPROTECTED: '1' }).stderr, /no required reviewer/)
  for (const rule of ['FAKE_ANY_REF', 'FAKE_BRANCH_RULE']) {
    assert.match(signing(['upload-key', 'Org'], { [rule]: '1' }).stderr, /the tags v\* only/)
  }
  writeFileSync(join(gh, 'ANDROID_UPLOAD_KEYSTORE_PASSWORD'), 'kept')
  assert.match(signing(['upload-key', 'Org']).stderr, /not overwriting/)
  assert.equal(readFileSync(join(gh, 'ANDROID_UPLOAD_KEYSTORE_PASSWORD'), 'utf8'), 'kept')
  rmSync(join(gh, 'ANDROID_UPLOAD_KEYSTORE_PASSWORD'))
  commitFingerprint(root, 'upload', 'a'.repeat(64))
  assert.match(signing(['upload-key', 'Org']).stderr, /not overwriting/)
  assert.deepEqual(readdirSync(gh), [])
}))

test('check-tag accepts only the tag of the version', () => sandbox(({ signing }) => {
  // A label without a version code (Q5) fails here too.
  const accepted = /^\d+\.\d+\.\d+(-rc\.\d+)?$/.test(VERSION)
  assert.equal(signing(['check-tag'], { GITHUB_REF: `refs/tags/v${VERSION}` }).status, accepted ? 0 : 1)
  for (const ref of [`refs/heads/v${VERSION}`, `refs/tags/v${VERSION}-rc.9`, '']) {
    const result = signing(['check-tag'], { GITHUB_REF: ref })
    assert.equal(result.status, 1)
    assert.match(result.stderr, /is not the tag/)
  }
}))

test('apk and check-apk stop without a committed fingerprint', () => sandbox(({ keys, signing }) => {
  assert.match(signing(['check-apk', 'some.apk']).stderr, /app-signing\.sha256 is missing/)
  assert.match(signing(['apk', 'v0.0.0-rc.1', keys]).stderr, /git failed/)
  assert.match(signing(['apk', 'v2.1.0-beta.1', keys]).stderr, /bash failed/)
}))

/** Two new post-quantum identities and an `app-key` run with them. */
function makeAppKey({ dir, keys, signing }) {
  const identity = (name) => {
    const file = join(dir, name)
    assert.equal(spawnSync('age-keygen', ['-pq', '-o', file]).status, 0)
    return { file, recipient: spawnSync('age-keygen', ['-y', file], { encoding: 'utf8' }).stdout.trim() }
  }
  const daily = identity('daily.txt')
  const backup = identity('backup.txt')
  const args = ['app-key', keys, daily.recipient, backup.recipient, 'Throwaway']
  const result = signing(args, { SOPS_AGE_KEY_FILE: daily.file })
  assert.equal(result.status, 0, result.output)
  return { daily, backup, args, result }
}

test('app-key writes an encrypted key that the daily and the backup identity open', { skip: needs(...JDK, ...AGE) }, () => sandbox((box) => {
  const { daily, backup, args } = makeAppKey(box)
  const secrets = join(box.keys, 'fluffmind/app-signing.sops.yaml')
  assert.match(readFileSync(secrets, 'utf8'), /keystore_base64: ENC\[/)
  assert.match(readFileSync(secrets, 'utf8'), /password: ENC\[/)
  assert.doesNotMatch(readFileSync(secrets, 'utf8'), /BEGIN CERTIFICATE/)
  assert.match(readFileSync(fingerprint(box.root, 'app-signing'), 'utf8'), /^[0-9a-f]{64}\n$/)
  for (const { file } of [daily, backup]) {
    // XDG_CONFIG_HOME hides the default keys.txt, which sops reads as well.
    const opened = spawnSync('sops', ['decrypt', secrets], {
      env: { ...process.env, SOPS_AGE_KEY_FILE: file, XDG_CONFIG_HOME: box.root },
    })
    assert.equal(opened.status, 0, String(opened.stderr))
  }
  const before = readFileSync(secrets, 'utf8')
  assert.match(box.signing(args, { SOPS_AGE_KEY_FILE: daily.file }).stderr, /not overwriting/)
  assert.equal(readFileSync(secrets, 'utf8'), before)
}))

// Stands for `java -jar pepk.jar`: records its arguments and stdin, then writes the output.
const FAKE_JAVA = `
const value = name => argv.find(a => a.startsWith(name + '=')).slice(name.length + 1)
const stdin = fs.readFileSync(0, 'utf8')
fs.writeFileSync(process.env.FAKE_LOG, JSON.stringify({ argv, stdin, keystore: fs.existsSync(value('--keystore')) }))
console.log('echo ' + stdin)
fs.writeFileSync(value('--output'), 'zip')
process.exit(Number(process.env.FAKE_STATUS || 0))
`

test('play-export feeds PEPK on stdin and removes the clear key', { skip: needs(...JDK, ...AGE) }, () => sandbox((box) => {
  const { daily } = makeAppKey(box)
  fake(box.bin, 'java', FAKE_JAVA)
  const input = join(box.dir, 'input')
  writeFileSync(input, '')
  const log = join(box.dir, 'log.json')
  const out = join(box.dir, 'out.zip')
  for (const status of ['1', '0']) {
    const result = box.signing(['play-export', box.keys, input, input, out], {
      SOPS_AGE_KEY_FILE: daily.file, FAKE_LOG: log, FAKE_STATUS: status,
    })
    assert.equal(result.status, Number(status), result.output)
    const { argv, stdin, keystore } = JSON.parse(readFileSync(log, 'utf8'))
    const password = stdin.trim()
    assert.ok(password.length > 20 && keystore)
    assert.ok(!`${argv.join(' ')}${result.output}`.includes(password))
    assert.ok(argv.includes('--alias=app-signing'))
    assert.equal(existsSync(out), status === '0')
  }
  const again = box.signing(['play-export', box.keys, input, input, out], { SOPS_AGE_KEY_FILE: daily.file })
  assert.match(again.stderr, /not overwriting/)
}))

/** `upload-key` against the fake GitHub; returns the two secrets it set. */
function makeUploadKey({ bin, gh, signing }) {
  fake(bin, 'gh', FAKE_GH)
  const result = signing(['upload-key', 'Throwaway'])
  assert.equal(result.status, 0, result.output)
  const secret = name => readFileSync(join(gh, name), 'utf8')
  const secrets = {
    ANDROID_UPLOAD_KEYSTORE_BASE64: secret('ANDROID_UPLOAD_KEYSTORE_BASE64'),
    ANDROID_UPLOAD_KEYSTORE_PASSWORD: secret('ANDROID_UPLOAD_KEYSTORE_PASSWORD'),
  }
  assert.ok(!result.output.includes(secrets.ANDROID_UPLOAD_KEYSTORE_PASSWORD))
  return secrets
}

test('upload-key leaves no secret behind when the second one is refused', { skip: needs(...JDK) }, () => sandbox(({ root, bin, gh, signing }) => {
  fake(bin, 'gh', FAKE_GH)
  assert.equal(signing(['upload-key', 'Org'], { FAKE_FAIL: 'ANDROID_UPLOAD_KEYSTORE_PASSWORD' }).status, 1)
  assert.deepEqual(readdirSync(gh), [])
  assert.ok(!existsSync(fingerprint(root, 'upload')))
}))

test('ci-sign signs the bundle with the upload key; a wrong certificate fails', {
  skip: needs(...JDK) || (!/^\d+\.\d+\.\d+(-rc\.\d+)?$/.test(VERSION) && 'the version has no Android version code'),
}, () => sandbox((box) => {
  const secrets = makeUploadKey(box)
  let input = process.env.FLUFFMIND_TEST_AAB
  if (!input) {
    input = join(box.dir, 'unsigned.aab')
    writeFileSync(join(box.dir, 'entry'), 'x')
    assert.equal(spawnSync('jar', ['--create', '--file', input, '-C', box.dir, 'entry']).status, 0)
  }
  const output = join(box.dir, 'signed.aab')
  const env = { ...secrets, GITHUB_REF: `refs/tags/v${VERSION}` }

  const signed = box.signing(['ci-sign', input, output], env)
  assert.equal(signed.status, 0, signed.output)
  assert.ok(existsSync(output))
  assert.ok(!signed.output.includes(secrets.ANDROID_UPLOAD_KEYSTORE_PASSWORD))
  rmSync(output)

  commitFingerprint(box.root, 'upload', '0'.repeat(64))
  const wrong = box.signing(['ci-sign', input, output], env)
  assert.equal(wrong.status, 1)
  assert.match(wrong.stderr, /expected 0{64}/)
  assert.ok(!existsSync(output))
}))
