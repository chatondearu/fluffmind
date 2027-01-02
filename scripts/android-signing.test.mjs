// node --test scripts/android-signing.test.mjs
// Throwaway keys in temp folders, a fake `gh` and a fake `java`. The tests that make keys need
// keytool, jarsigner, sops and age: FLUFFMIND_REQUIRE_SIGNING_TOOLS=1 (CI) turns their skip
// into a failure. FLUFFMIND_TEST_AAB signs that unsigned bundle instead of a made-up one.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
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
  rmSync(fingerprint(root, 'upload'))
  writeFileSync(join(root, 'android/signing/upload.pem'), 'kept')
  assert.match(signing(['upload-key', 'Org']).stderr, /not overwriting/)
  assert.deepEqual(readdirSync(gh), [])
}))

// Stand-ins for keytool, age-keygen and sops, so that these run without them. The
// certificate is a public one of Node's own list.
const FAKE_KEYTOOL = `
if (argv[0] === '-exportcert') process.stdout.write(require('node:tls').rootCertificates[0])
else {
  fs.writeFileSync(argv[argv.indexOf('-keystore') + 1], 'keystore')
  if (process.env.FAKE_INTERRUPT) process.kill(process.ppid, 'SIGINT')
}
`
const FAKE_AGE_KEYGEN = 'process.stdout.write(fs.readFileSync(argv[1]))'
// Like sops, `SOPS_AGE_RECIPIENTS` wins over the configuration.
const FAKE_SOPS = `
if (argv.includes('decrypt')) {
  const entries = fs.readFileSync(process.env.FAKE_PLAIN, 'utf8').trim().split('\\n')
    .map(line => [line.slice(0, line.indexOf(':')), JSON.parse(line.slice(line.indexOf(':') + 2))])
  console.log(JSON.stringify(Object.fromEntries(entries)))
}
else {
  fs.copyFileSync(argv.at(-1), process.env.FAKE_PLAIN)
  const configured = fs.readFileSync(argv[argv.indexOf('--config') + 1], 'utf8').match(/age: (.+)/)[1]
  const recipients = (process.env.SOPS_AGE_RECIPIENTS || configured).split(',')
  if (process.env.FAKE_EXTRA) recipients.push(process.env.FAKE_EXTRA)
  console.log(['keystore_base64: ENC[x]', 'sops:',
    ...(process.env.FAKE_KMS ? ['    kms:', '        - arn: other'] : ['    kms: []']),
    '    age:',
    ...recipients.flatMap(r => ['        - recipient: ' + r, '          enc: |', '            armored']),
    '    mac: ENC[x]', '    version: 3.13.3'].join('\\n'))
}
`
const OWN = `age1pq1${'p'.repeat(1952)}`

/** `app-key` with the three fakes; `OWN` is the daily identity, `PQ_SHAPED` the backup one. */
function fakeAppKey({ dir, bin, keys, signing }, extra = {}) {
  fake(bin, 'keytool', FAKE_KEYTOOL)
  fake(bin, 'age-keygen', FAKE_AGE_KEYGEN)
  fake(bin, 'sops', FAKE_SOPS)
  const identities = join(dir, 'keys.txt')
  writeFileSync(identities, `${OWN}\n`)
  return signing(['app-key', keys, OWN, PQ_SHAPED, 'Org'], {
    SOPS_AGE_KEY_FILE: identities, FAKE_PLAIN: join(dir, 'plain'), ...extra,
  })
}

test('app-key ignores the recipients of SOPS_ variables', () => sandbox((box) => {
  const result = fakeAppKey(box, { SOPS_AGE_RECIPIENTS: `age1pq1${'r'.repeat(1952)}` })
  assert.equal(result.status, 0, result.output)
  const secrets = readFileSync(join(box.keys, 'fluffmind/app-signing.sops.yaml'), 'utf8')
  assert.ok(secrets.includes(OWN) && secrets.includes(PQ_SHAPED) && !secrets.includes('r'.repeat(1952)))
}))

test('app-key writes nothing that another key could open', () => {
  for (const extra of [{ FAKE_EXTRA: `age1pq1${'r'.repeat(1952)}` }, { FAKE_KMS: '1' }]) {
    sandbox((box) => {
      const result = fakeAppKey(box, extra)
      assert.equal(result.status, 1)
      assert.match(result.stderr, /it is not written/)
      assert.ok(!existsSync(join(box.keys, 'fluffmind')))
      assert.ok(!existsSync(fingerprint(box.root, 'app-signing')))
    })
  }
})

test('Ctrl-C between two tools stops the script and leaves nothing', () => sandbox((box) => {
  const result = fakeAppKey(box, { FAKE_INTERRUPT: '1' })
  assert.equal(result.status, 1, result.output)
  assert.match(result.stderr, /stopped by SIGINT/)
  assert.ok(!existsSync(join(box.keys, 'fluffmind')))
}))

test('upload-key writes the public certificate next to its fingerprint', () => sandbox(({ root, bin, gh, signing }) => {
  fake(bin, 'gh', FAKE_GH)
  fake(bin, 'keytool', FAKE_KEYTOOL)
  const result = signing(['upload-key', 'Org'])
  assert.equal(result.status, 0, result.output)
  assert.match(readFileSync(join(root, 'android/signing/upload.pem'), 'utf8'), /^-----BEGIN CERTIFICATE-----\n/)
  assert.deepEqual(readdirSync(gh).sort(), ['ANDROID_UPLOAD_KEYSTORE_BASE64', 'ANDROID_UPLOAD_KEYSTORE_PASSWORD'])
}))

test('apk refuses a local tag that is not the one of origin', () => sandbox(({ bin, keys, signing }) => {
  fake(bin, 'git', `console.log(argv[0] === 'rev-parse' ? 'aaa' : process.env.FAKE_ORIGIN)`)
  for (const origin of ['bbb\trefs/tags/v1.0.0', 'aaa\trefs/tags/v1.0.0\nbbb\trefs/tags/v1.0.0^{}', '']) {
    assert.match(signing(['apk', 'v1.0.0', keys], { FAKE_ORIGIN: origin }).stderr, /is not origin's/)
  }
  // Annotated or not, the same commit passes this check.
  for (const origin of ['aaa\trefs/tags/v1.0.0', 'ccc\trefs/tags/v1.0.0\naaa\trefs/tags/v1.0.0^{}']) {
    assert.match(signing(['apk', 'v1.0.0', keys], { FAKE_ORIGIN: origin }).stderr, /app-signing\.sha256 is missing/)
  }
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
  // No such local tag.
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
  // A recipient of the maintainer's environment must not get into the file.
  const stranger = identity('stranger.txt')
  const result = signing(args, { SOPS_AGE_KEY_FILE: daily.file, SOPS_AGE_RECIPIENTS: stranger.recipient })
  assert.equal(result.status, 0, result.output)
  return { daily, backup, stranger, args }
}

test('app-key writes an encrypted key that the daily and the backup identity open', { skip: needs(...JDK, ...AGE) }, () => sandbox((box) => {
  const { daily, backup, stranger, args } = makeAppKey(box)
  const secrets = join(box.keys, 'fluffmind/app-signing.sops.yaml')
  assert.ok(!readFileSync(secrets, 'utf8').includes(stranger.recipient))
  assert.equal(readFileSync(secrets, 'utf8').match(/recipient: /g).length, 2)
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

// Stand-ins for the tools of `release`: git and the build do nothing but leave the files the
// script reads; `gh` keeps the release in files of FAKE_GH and logs what changes it.
const FAKE_GIT = `
const commit = 'c'.repeat(40)
// A marker file: the tag was moved, here and on origin.
const now = fs.existsSync(process.env.FAKE_GH + '/moved') ? 'd'.repeat(40) : commit
if (argv[0] === 'rev-parse') console.log(now)
else if (argv[0] === 'ls-remote') console.log(now + '\\t' + argv[2])
else if (argv[0] === 'merge-base') process.exit(process.env.FAKE_OFF_MAIN ? 1 : 0)
else if (argv[1] === 'add') {
  const tree = argv[3]
  for (const path of ['crates/fluffmind-server', 'android/app/build/outputs/apk/release'])
    fs.mkdirSync(tree + '/' + path, { recursive: true })
  fs.writeFileSync(tree + '/crates/fluffmind-server/Cargo.toml', 'version = "' + process.env.FAKE_VERSION + '"\\n')
  fs.writeFileSync(tree + '/android/build-rust.sh', 'true\\n')
}
`
const FAKE_GRADLE = `
if (argv[0] !== '--version') {
  fs.writeFileSync('app/build/outputs/apk/release/app-release-unsigned.apk', 'apk')
  const secrets = Object.keys(process.env).filter(name => /^SOPS_AGE_KEY|^(GH|GITHUB)_TOKEN$/.test(name))
  fs.writeFileSync(process.env.FAKE_GH + '/build-env', secrets.join())
  if (process.env.FAKE_MOVE === 'build') fs.writeFileSync(process.env.FAKE_GH + '/moved', '')
}
`
const FAKE_APKSIGNER = `
if (argv[0] === 'sign') fs.copyFileSync(argv.at(-1), argv[argv.indexOf('--out') + 1])
else console.log('Signer #1 certificate SHA-256 digest: ' + 'a'.repeat(64))
`
const FAKE_RELEASE_GH = `
const dir = process.env.FAKE_GH + '/'
const read = name => fs.existsSync(dir + name)
const log = line => fs.appendFileSync(dir + 'log', line + '\\n')
if (argv[0] === 'run') {
  const runs = read('rerun') ? '[["in_progress",""]]' : process.env.FAKE_RUNS || '[["completed","success"]]'
  console.log(JSON.stringify(JSON.parse(runs).map(([status, conclusion]) => ({ headSha: 'c'.repeat(40), status, conclusion }))))
}
else if (argv[1] === 'view') {
  if (process.env.FAKE_NO_RELEASE) process.exit(1)
  const uploaded = read('assets') ? fs.readdirSync(dir + 'assets') : []
  const names = JSON.parse(process.env.FAKE_ASSETS).filter(name => name !== process.env.FAKE_LOST || !uploaded.length)
    .concat(uploaded)
  const assets = names.map(name => ({ name, state: 'uploaded' }))
  console.log(JSON.stringify({ isDraft: !read('published'), assets }))
}
else if (argv[1] === 'upload') {
  log('upload')
  fs.mkdirSync(dir + 'assets', { recursive: true })
  for (const file of argv.slice(3).filter(arg => arg !== '--clobber')) {
    const name = file.split('/').pop()
    fs.copyFileSync(file, dir + 'assets/' + name)
    if (process.env.FAKE_CORRUPT && name.endsWith(process.env.FAKE_CORRUPT)) fs.appendFileSync(dir + 'assets/' + name, 'x')
  }
  if (process.env.FAKE_FAIL === 'upload') process.exit(1)
}
else if (argv[1] === 'download') {
  const out = argv[argv.indexOf('--dir') + 1]
  fs.mkdirSync(out, { recursive: true })
  const name = argv[argv.indexOf('--pattern') + 1]
  fs.copyFileSync(dir + 'assets/' + name, out + '/' + name)
  // What can happen while the upload is checked.
  const then = process.env.FAKE_THEN
  if (then === 'moved' || then === 'rerun') fs.writeFileSync(dir + then, '')
  // Once both assets were read back.
  if (then === 'recreated' && name.endsWith('.sha256')) fs.rmSync(dir + 'assets/' + name)
  if (then === 'published') fs.writeFileSync(dir + 'published', '')
}
else {
  if (process.env.FAKE_FAIL === 'edit') process.exit(1)
  log('publish')
  fs.writeFileSync(dir + 'published', '')
}
`

const CI_ASSETS = readFileSync(join(import.meta.dirname, '../.github/workflows/release-portable.yml'), 'utf8')
  .match(/for asset in (.+); do/)[1].split(' ').map(name => `fluffmind-${name}`).concat('SHA256SUMS')

/** `release` of this version with every tool faked. */
function fakeRelease(callback) {
  sandbox((box) => {
    const { dir, root, keys, bin, gh, signing } = box
    for (const [name, source] of Object.entries({
      git: FAKE_GIT, gh: FAKE_RELEASE_GH, gradle: FAKE_GRADLE, pnpm: '', cargo: '',
      sops: 'if (argv[0] !== \'--version\') console.log(JSON.stringify({ keystore_base64: \'\', password: \'p\' }))',
    })) fake(bin, name, source)
    const tools = join(dir, 'sdk/build-tools/35.0.0')
    mkdirSync(tools, { recursive: true })
    fake(tools, 'apksigner', FAKE_APKSIGNER)
    commitFingerprint(root, 'app-signing', 'a'.repeat(64))
    mkdirSync(join(keys, 'fluffmind'))
    writeFileSync(join(keys, 'fluffmind/app-signing.sops.yaml'), 'x')
    const env = {
      ANDROID_HOME: join(dir, 'sdk'), ANDROID_NDK_HOME: dir, FAKE_VERSION: VERSION, FAKE_ASSETS: JSON.stringify(CI_ASSETS),
    }
    callback({
      ...box,
      env,
      release: (extra = {}) => signing(['release', `v${VERSION}`, keys], { ...env, ...extra }),
      log: () => existsSync(join(gh, 'log')) ? readFileSync(join(gh, 'log'), 'utf8').trim().split('\n') : [],
    })
  })
}

/** A published release holding these assets, as an earlier run left it. */
function published(gh, assets) {
  mkdirSync(join(gh, 'assets'))
  for (const [name, content] of Object.entries(assets)) writeFileSync(join(gh, 'assets', name), content)
  writeFileSync(join(gh, 'published'), '')
}

const noVersionCode = !/^\d+\.\d+\.\d+(-rc\.\d+)?$/.test(VERSION) && 'the version has no Android version code'

test('release uploads the signed APK and its checksum, publishes, and only checks when run again', { skip: noVersionCode }, () => fakeRelease(({ release, log, gh }) => {
  const apk = `fluffmind-android-${VERSION}.apk`
  const first = release()
  assert.equal(first.status, 0, first.output)
  assert.match(first.stdout, /bump-formula\.sh/)
  assert.deepEqual(log(), ['upload', 'publish'])
  assert.deepEqual(readdirSync(join(gh, 'assets')).sort(), [apk, `${apk}.sha256`])
  // The fake signer copies the unsigned `apk`; this is the line `sha256sum` writes for it.
  assert.equal(readFileSync(join(gh, 'assets', `${apk}.sha256`), 'utf8'),
    `${createHash('sha256').update('apk').digest('hex')}  ${apk}\n`)

  const again = release()
  assert.equal(again.status, 0, again.output)
  assert.match(again.stdout, /already published/)
  assert.deepEqual(log(), ['upload', 'publish'])

  writeFileSync(join(gh, 'assets', `${apk}.sha256`), `${'0'.repeat(64)}  ${apk}\n`)
  assert.match(release().stderr, /does not match/)
  rmSync(join(gh, 'assets', apk))
  assert.match(release().stderr, /published without/)
}))

test('a published rc.4 has no checksum and passes; any later release needs one', () => {
  for (const [version, status] of [['2.0.0-rc.4', 0], ['2.0.0-rc.5', 1]]) {
    fakeRelease(({ keys, signing, gh, env, log }) => {
      published(gh, { [`fluffmind-android-${version}.apk`]: 'apk' })
      const result = signing(['release', `v${version}`, keys], { ...env, FAKE_VERSION: version })
      assert.equal(result.status, status, result.output)
      assert.match(result.output, status ? /published without \S+\.apk\.sha256/ : /already published .*no checksum asset/)
      assert.deepEqual(log(), [])
    })
  }
})

test('release refuses a missing release and a run that is not green', { skip: noVersionCode }, () => fakeRelease(({ release, log }) => {
  assert.match(release({ FAKE_NO_RELEASE: '1' }).stderr, /cannot read the GitHub Release/)
  for (const runs of [[], [['in_progress', '']], [['completed', 'failure'], ['completed', 'success']]]) {
    const result = release({ FAKE_RUNS: JSON.stringify(runs) })
    assert.equal(result.status, 1, result.output)
    assert.match(result.stderr, /is not green/)
  }
  assert.deepEqual(log(), [])
}))

test('release can be run again after a failed upload or publication, and never publishes another file', { skip: noVersionCode }, () => fakeRelease(({ release, log }) => {
  assert.equal(release({ FAKE_FAIL: 'upload' }).status, 1)
  for (const suffix of ['.apk', '.apk.sha256']) {
    assert.match(release({ FAKE_CORRUPT: suffix }).stderr, /not publishing/)
  }
  assert.equal(release({ FAKE_FAIL: 'edit' }).status, 1)
  assert.ok(!log().includes('publish'))
  const last = release()
  assert.equal(last.status, 0, last.output)
  assert.equal(log().at(-1), 'publish')
}))

test('release does not publish a tag that moved, during the build or after the upload', { skip: noVersionCode }, () => {
  for (const [extra, calls] of [[{ FAKE_MOVE: 'build' }, []], [{ FAKE_THEN: 'moved' }, ['upload']]]) {
    fakeRelease(({ release, log }) => {
      const result = release(extra)
      assert.equal(result.status, 1, result.output)
      assert.match(result.stderr, /moved from c{40} to d{40}/)
      assert.deepEqual(log(), calls)
    })
  }
})

test('release checks the draft and its run again right before publishing', { skip: noVersionCode }, () => {
  for (const [extra, refusal] of [
    [{ FAKE_THEN: 'rerun' }, /is not green/],
    [{ FAKE_THEN: 'recreated' }, /does not hold exactly/],
    [{ FAKE_THEN: 'published' }, /no longer a draft/],
    [{ FAKE_LOST: 'SHA256SUMS' }, /does not hold exactly/],
  ]) {
    fakeRelease(({ release, log }) => {
      const result = release(extra)
      assert.equal(result.status, 1, result.output)
      assert.match(result.stderr, refusal)
      assert.deepEqual(log(), ['upload'])
    })
  }
})

test('release takes a tag of main only, and the build gets no secret variable', { skip: noVersionCode }, () => fakeRelease(({ release, log, gh }) => {
  assert.match(release({ FAKE_OFF_MAIN: '1' }).stderr, /not on origin's main/)
  assert.deepEqual(log(), [])
  const result = release({ SOPS_AGE_KEY: 'x', SOPS_AGE_KEY_CMD: 'x', GH_TOKEN: 'x', GITHUB_TOKEN: 'x' })
  assert.equal(result.status, 0, result.output)
  assert.equal(readFileSync(join(gh, 'build-env'), 'utf8'), '')
}))
