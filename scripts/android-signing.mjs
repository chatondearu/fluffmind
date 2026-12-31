// Android release signing (ADR-038). RELEASING.md § Android has the steps.
// The maintainer, on their machine:
//   app-key <release-keys> <daily age1pq1…> <backup age1pq1…> <organisation>
//   play-export <release-keys> <encryption_public_key.pem> <pepk.jar> <out.zip>
//   upload-key <organisation>
//   apk <tag> <release-keys> [out folder]
//   check-apk <apk>
// CI (the Play bundle, upload key only): check-tag, ci-sign <unsigned.aab> <signed.aab>.
// No password is printed or passed in argv; a clear key only lives in a private temp folder.
import { spawnSync } from 'node:child_process'
import { randomBytes, X509Certificate } from 'node:crypto'
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { dirname, join, relative, resolve, sep } from 'node:path'

const REPO = realpathSync(join(import.meta.dirname, '..'))
// Where the committed fingerprints are. The tests use a throwaway folder.
const ROOT = realpathSync(process.env.FLUFFMIND_SIGNING_ROOT || REPO)
const SECRETS = 'fluffmind/app-signing.sops.yaml'
const APP_ALIAS = 'app-signing'
const UPLOAD_ALIAS = 'upload'
const ENVIRONMENT = 'play-signing'
const UPLOAD_KEYSTORE = 'ANDROID_UPLOAD_KEYSTORE_BASE64'
const UPLOAD_PASSWORD = 'ANDROID_UPLOAD_KEYSTORE_PASSWORD'
// The variable keytool and apksigner read the password from.
const STORE_PASSWORD = 'FLUFFMIND_STORE_PASSWORD'
// Post-quantum only: age refuses to mix these with X25519 recipients.
const PQ_RECIPIENT = /^age1pq1[02-9ac-hj-np-z]{1952}$/

const keyFile = process.env.SOPS_AGE_KEY_FILE || join(homedir(), '.config/sops/age/keys.txt')
// sops looks elsewhere by default on macOS: give it the same file everywhere.
if (existsSync(keyFile)) process.env.SOPS_AGE_KEY_FILE = keyFile

/** Runs a tool; returns its stdout unless `stdio` sends it to the terminal. */
function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: REPO,
    encoding: 'utf8',
    stdio: [options.input === undefined ? 'ignore' : 'pipe', 'pipe', 'inherit'],
    ...options,
  })
  if (result.error?.code === 'ENOENT') throw new Error(`${command} not found (RELEASING.md § Android: tools)`)
  if (result.error) throw result.error
  if (result.status !== 0) throw new Error(`${command} failed (${result.signal ?? `exit ${result.status}`})`)
  return result.stdout
}

let held = false
/** With a handler, Ctrl-C stops the child and lets `catch` / `finally` clean up. */
function holdSignals() {
  if (held) return
  held = true
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => {})
}

function withPrivateDir(callback) {
  holdSignals()
  const dir = mkdtempSync(join(process.env.XDG_RUNTIME_DIR || tmpdir(), 'fluffmind-signing-'))
  try {
    return callback(dir)
  }
  finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

const taken = path => Boolean(lstatSync(path, { throwIfNoEntry: false }))

function refuseExisting(path) {
  if (taken(path)) throw new Error(`${path} already exists, not overwriting it`)
}

function inside(folder, path) {
  const from = relative(folder, path)
  return from !== '..' && !from.startsWith(`..${sep}`)
}

/** The checkout of the private repository of the release keys, never a folder of this one. */
function releaseKeys(path) {
  if (!existsSync(join(path, '.git'))) throw new Error(`${resolve(path)} is not a git checkout`)
  const dir = realpathSync(path)
  if (inside(REPO, dir) || inside(ROOT, dir)) throw new Error(`${dir} is inside this repository, which is public`)
  return dir
}

const fingerprintFile = name => join(ROOT, 'android/signing', `${name}.sha256`)

function readFingerprint(name) {
  const file = fingerprintFile(name)
  if (!existsSync(file)) throw new Error(`${file} is missing: make the key and commit its fingerprint first`)
  const digest = readFileSync(file, 'utf8').trim()
  if (!/^[0-9a-f]{64}$/.test(digest)) throw new Error(`${file} holds no SHA-256 fingerprint`)
  return digest
}

function writeFingerprint(name, digest) {
  mkdirSync(dirname(fingerprintFile(name)), { recursive: true })
  writeFileSync(fingerprintFile(name), `${digest}\n`, { flag: 'wx' })
}

function checkOrganisation(organisation) {
  // These would change the certificate's distinguished name.
  if (!organisation?.trim() || /[,+="\\<>;#\r\n]/.test(organisation)) {
    throw new Error('the organisation name must not be empty or hold , + = " \\ < > ; #')
  }
}

/** A new RSA 4096 key in a PKCS12 keystore (one password for the store and the key). */
function newKey(dir, alias, organisation) {
  const keystore = join(dir, `${alias}.p12`)
  const password = randomBytes(32).toString('base64url')
  const env = { ...process.env, [STORE_PASSWORD]: password }
  const store = ['-keystore', keystore, '-alias', alias, '-storepass:env', STORE_PASSWORD]
  run('keytool', [
    '-genkeypair', ...store, '-storetype', 'PKCS12', '-keyalg', 'RSA', '-keysize', '4096',
    '-validity', '10950', '-dname', `CN=FluffMind, O=${organisation}`,
  ], { env })
  const certificate = run('keytool', ['-exportcert', '-rfc', ...store], { env })
  const fingerprint = new X509Certificate(certificate).fingerprint256.replaceAll(':', '').toLowerCase()
  return { keystore: readFileSync(keystore).toString('base64'), password, certificate, fingerprint }
}

const decrypt = file => JSON.parse(run('sops', ['decrypt', '--output-type', 'json', file]))

function appKey(...args) {
  const [folder, daily, backup, organisation] = args
  if (args.length !== 4 || !PQ_RECIPIENT.test(daily) || !PQ_RECIPIENT.test(backup)) {
    throw new Error('usage: app-key <release-keys checkout> <daily age1pq1…> <backup age1pq1…> <organisation>')
  }
  checkOrganisation(organisation)
  const secrets = join(releaseKeys(folder), SECRETS)
  refuseExisting(secrets)
  refuseExisting(fingerprintFile(APP_ALIAS))
  if (!existsSync(keyFile)) throw new Error(`no age identity at ${keyFile}: set SOPS_AGE_KEY_FILE`)
  const own = run('age-keygen', ['-y', keyFile]).trim().split('\n')
  if (!own.includes(daily)) throw new Error(`the first recipient must be an identity of ${keyFile}`)
  if (own.includes(backup)) throw new Error(`the backup identity must be offline, not in ${keyFile}`)

  const fingerprint = withPrivateDir((dir) => {
    const key = newKey(dir, APP_ALIAS, organisation)
    const config = join(dir, '.sops.yaml')
    writeFileSync(config, `creation_rules:\n  - age: ${daily},${backup}\n`)
    const plain = join(dir, 'plain.yaml')
    const entries = {
      keystore_base64: key.keystore,
      password: key.password,
      alias: APP_ALIAS,
      certificate: key.certificate,
    }
    writeFileSync(plain, Object.entries(entries)
      .map(([name, value]) => `${name}: ${JSON.stringify(value)}\n`).join(''), { mode: 0o600 })
    const encrypted = run('sops', [
      '--config', config, 'encrypt', '--filename-override', SECRETS,
      '--input-type', 'yaml', '--output-type', 'yaml', plain,
    ])
    mkdirSync(dirname(secrets), { recursive: true })
    writeFileSync(secrets, encrypted, { flag: 'wx' })
    try {
      // A file this machine cannot read back is worthless: fail now, not at release time.
      if (decrypt(secrets).keystore_base64 !== key.keystore) throw new Error(`${secrets} does not decrypt to the key`)
      writeFingerprint(APP_ALIAS, key.fingerprint)
    }
    catch (error) {
      rmSync(secrets, { force: true })
      throw error
    }
    return key.fingerprint
  })

  console.log(`Wrote ${secrets}`)
  console.log(`Wrote ${fingerprintFile(APP_ALIAS)}: ${fingerprint}`)
  console.log('Try the backup identity, then commit both files (nothing was committed or pushed).')
}

/** The app signing key, clear only in a private folder for the time of `callback`. */
function withAppKey(folder, callback) {
  const secrets = join(releaseKeys(folder), SECRETS)
  if (!existsSync(secrets)) throw new Error(`${secrets} is missing: run app-key first`)
  withPrivateDir((dir) => {
    const data = decrypt(secrets)
    const keystore = join(dir, 'app-signing.p12')
    writeFileSync(keystore, Buffer.from(data.keystore_base64, 'base64'), { mode: 0o600 })
    callback({ dir, keystore, password: data.password })
  })
}

// PEPK prompts through `System.console()`, which is null without a terminal, and argv is
// public. This reads the password from stdin and adds it to PEPK's arguments inside the JVM.
const PEPK_LAUNCHER = `public class PepkLauncher {
  public static void main(String[] args) throws Exception {
    var in = new java.io.BufferedReader(new java.io.InputStreamReader(System.in, "UTF-8"));
    var password = in.readLine();
    var all = new java.util.ArrayList<>(java.util.List.of(args));
    all.add("--keystore-pass=" + password);
    all.add("--key-pass=" + password);
    Class.forName("com.google.wireless.android.vending.developer.signing.tools.extern.export.ExportEncryptedPrivateKeyTool")
        .getMethod("main", String[].class)
        .invoke(null, (Object) all.toArray(new String[0]));
  }
}
`

/** Exports the app signing key, encrypted for Play App Signing, with Google's PEPK tool. */
function playExport(...args) {
  if (args.length !== 4) {
    throw new Error('usage: play-export <release-keys checkout> <encryption_public_key.pem> <pepk.jar> <out.zip>')
  }
  const [folder, publicKey, jar, out] = [args[0], ...args.slice(1).map(path => resolve(path))]
  for (const file of [publicKey, jar]) {
    if (!existsSync(file)) throw new Error(`no file at ${file}`)
  }
  refuseExisting(out)
  const parent = realpathSync(dirname(out))
  if (inside(REPO, parent) || inside(releaseKeys(folder), parent)) throw new Error(`${out} is inside a repository`)

  withAppKey(folder, ({ dir, keystore, password }) => {
    const launcher = join(dir, 'PepkLauncher.java')
    writeFileSync(launcher, PEPK_LAUNCHER)
    const result = spawnSync('java', [
      '-cp', jar, launcher, `--keystore=${keystore}`, `--alias=${APP_ALIAS}`, `--output=${out}`,
      '--include-cert', '--rsa-aes-encryption', `--encryption-key-path=${publicKey}`,
    ], { cwd: dir, encoding: 'utf8', input: `${password}\n` })
    process.stderr.write(`${result.stdout ?? ''}${result.stderr ?? ''}`.replaceAll(password, '***'))
    if (result.status !== 0 || !existsSync(out)) {
      rmSync(out, { force: true })
      throw new Error(`PEPK failed (${result.error?.code ?? result.signal ?? `exit ${result.status}`})`)
    }
  })

  console.log(`Wrote ${out}`)
  console.log('Give it to Play App Signing in the Console, then delete it.')
}

const gh = (args, options) => run('gh', args, options)

/** Makes the upload key and puts it in the secrets of the protected environment. No copy stays. */
function uploadKey(...args) {
  const [organisation] = args
  if (args.length !== 1) throw new Error('usage: upload-key <organisation>')
  checkOrganisation(organisation)
  refuseExisting(fingerprintFile(UPLOAD_ALIAS))
  // GitHub makes a missing environment by itself, with no protection: never write to one.
  const environment = JSON.parse(gh(['api', `repos/{owner}/{repo}/environments/${ENVIRONMENT}`]))
  if (!environment.protection_rules?.some(rule => rule.type === 'required_reviewers')) {
    throw new Error(`the environment ${ENVIRONMENT} has no required reviewer`)
  }
  const policies = environment.deployment_branch_policy?.custom_branch_policies
    ? JSON.parse(gh(['api', `repos/{owner}/{repo}/environments/${ENVIRONMENT}/deployment-branch-policies`])).branch_policies
    : []
  if (!policies.length || !policies.every(policy => policy.type === 'tag' && policy.name === 'v*')) {
    throw new Error(`the environment ${ENVIRONMENT} must accept the tags v* only`)
  }
  const names = JSON.parse(gh(['secret', 'list', '--env', ENVIRONMENT, '--json', 'name'])).map(secret => secret.name)
  const present = [UPLOAD_KEYSTORE, UPLOAD_PASSWORD].filter(name => names.includes(name))
  if (present.length) throw new Error(`${ENVIRONMENT} already has ${present.join(', ')}, not overwriting it`)

  const fingerprint = withPrivateDir((dir) => {
    const key = newKey(dir, UPLOAD_ALIAS, organisation)
    const set = []
    try {
      for (const [name, value] of [[UPLOAD_KEYSTORE, key.keystore], [UPLOAD_PASSWORD, key.password]]) {
        // On stdin: gh encrypts it for GitHub, argv never holds it.
        gh(['secret', 'set', name, '--env', ENVIRONMENT], { input: value })
        set.push(name)
      }
      writeFingerprint(UPLOAD_ALIAS, key.fingerprint)
    }
    catch (error) {
      for (const name of set) {
        try {
          gh(['secret', 'delete', name, '--env', ENVIRONMENT])
        }
        catch {
          console.error(`[android-signing] ${name} is still in ${ENVIRONMENT}: delete it by hand`)
        }
      }
      throw error
    }
    return key.fingerprint
  })

  console.log(`Set ${UPLOAD_KEYSTORE} and ${UPLOAD_PASSWORD} in the environment ${ENVIRONMENT}`)
  console.log(`Wrote ${fingerprintFile(UPLOAD_ALIAS)}: ${fingerprint}`)
  console.log('Commit that file.')
}

const serverVersion = root => readFileSync(join(root, 'crates/fluffmind-server/Cargo.toml'), 'utf8')
  .match(/^version = "(.+)"$/m)[1]

/** Refuses a version that has no Android version code. */
const checkVersion = version => run('bash', [join(REPO, 'android/version-code.sh'), version])

/** CI: the pushed tag must be `v<the server's version>`. */
function checkTag() {
  const version = serverVersion(REPO)
  if (process.env.GITHUB_REF !== `refs/tags/v${version}`) {
    throw new Error(`${process.env.GITHUB_REF || 'no ref'} is not the tag v${version} of this version`)
  }
  checkVersion(version)
}

function sameCertificate(found, expected) {
  if (!found.length || found.some(digest => digest !== expected)) {
    throw new Error(`signing certificate SHA-256 is ${found.join(', ') || 'missing'}, expected ${expected}`)
  }
}

/** SHA-256 of the certificates that signed a bundle. */
function bundleCertificates(aab) {
  // apksigner does not read bundles; keytool reads the JAR signature. English for the label.
  const report = run('keytool', ['-J-Duser.language=en', '-printcert', '-jarfile', aab])
  return [...report.matchAll(/SHA256: ((?:[0-9A-F]{2}:){31}[0-9A-F]{2})/g)]
    .map(match => match[1].replaceAll(':', '').toLowerCase())
}

/** CI (android-release.yml): signs the unsigned bundle with the environment's upload key. */
function ciSign(...args) {
  if (args.length !== 2) throw new Error('usage: ci-sign <unsigned.aab> <signed.aab>')
  const [input, output] = args.map(path => resolve(path))
  checkTag()
  const expected = readFingerprint(UPLOAD_ALIAS)
  for (const name of [UPLOAD_KEYSTORE, UPLOAD_PASSWORD]) {
    if (!process.env[name]) throw new Error(`${name} is not set`)
  }
  if (!existsSync(input)) throw new Error(`no file at ${input}`)
  refuseExisting(output)

  withPrivateDir((dir) => {
    const keystore = join(dir, 'upload.p12')
    writeFileSync(keystore, Buffer.from(process.env[UPLOAD_KEYSTORE], 'base64'), { mode: 0o600 })
    try {
      run('jarsigner', [
        '-keystore', keystore, '-storepass:env', UPLOAD_PASSWORD, '-keypass:env', UPLOAD_PASSWORD,
        '-sigalg', 'SHA256withRSA', '-digestalg', 'SHA-256',
        '-signedjar', output, input, UPLOAD_ALIAS,
      ])
      sameCertificate(bundleCertificates(output), expected)
    }
    catch (error) {
      rmSync(output, { force: true })
      throw error
    }
  })

  console.log(`Signed ${output}, upload certificate SHA-256 ${expected}`)
}

function apksigner() {
  const sdk = process.env.ANDROID_HOME
  const tools = sdk && join(sdk, 'build-tools')
  const version = tools && existsSync(tools)
    && readdirSync(tools).sort((a, b) => a.localeCompare(b, 'en', { numeric: true })).at(-1)
  if (!version) throw new Error('Android build-tools not found: set ANDROID_HOME')
  return join(tools, version, 'apksigner')
}

/** Fails unless the app signing key, and no other, signed the APK. */
function checkApk(...args) {
  if (args.length !== 1) throw new Error('usage: check-apk <apk>')
  const expected = readFingerprint(APP_ALIAS)
  const report = run(apksigner(), ['verify', '--print-certs', resolve(args[0])])
  sameCertificate([...report.matchAll(/certificate SHA-256 digest: ([0-9a-f]{64})/g)].map(match => match[1]), expected)
  console.log(`${args[0]}: app signing certificate SHA-256 ${expected}`)
}

/** Builds the APK of `tag` in its own checkout, then signs it with the app signing key. */
function apk(...args) {
  const [tag, folder, outFolder = '.'] = args
  if (args.length < 2 || args.length > 3 || !tag.startsWith('v')) {
    throw new Error('usage: apk <tag v…> <release-keys checkout> [out folder]')
  }
  const version = tag.slice(1)
  checkVersion(version)
  const commit = run('git', ['rev-parse', '--verify', `refs/tags/${tag}^{commit}`]).trim()
  const out = resolve(outFolder, `fluffmind-android-${version}.apk`)
  refuseExisting(out)
  // Everything that can be missing, before a long build.
  if (!existsSync(dirname(out))) throw new Error(`no folder ${dirname(out)}`)
  readFingerprint(APP_ALIAS)
  const signer = apksigner()
  if (!existsSync(join(releaseKeys(folder), SECRETS))) throw new Error(`no ${SECRETS} in ${folder}: run app-key first`)
  if (!process.env.ANDROID_NDK_HOME) throw new Error('set ANDROID_NDK_HOME (android/gradle.properties pins the NDK)')
  for (const tool of ['sops', 'gradle', 'pnpm', 'cargo']) run(tool, ['--version'])

  holdSignals()
  // Its own checkout: nothing uncommitted or left from another build goes into the APK.
  mkdirSync(join(REPO, 'target'), { recursive: true })
  const tree = mkdtempSync(join(REPO, 'target/android-release-'))
  try {
    run('git', ['worktree', 'add', '--detach', tree, commit], { stdio: 'inherit' })
    if (serverVersion(tree) !== version) throw new Error(`${tag} holds version ${serverVersion(tree)}`)
    console.log(`Building ${tag} (${commit})`)
    const build = (command, commandArgs, cwd = tree) => run(command, commandArgs, { cwd, stdio: 'inherit' })
    build('pnpm', ['install', '--frozen-lockfile'])
    build('pnpm', ['--filter', '@fluffmind/web', 'run', 'generate'])
    build('bash', ['android/build-rust.sh', 'arm64-v8a', 'x86_64'])
    build('gradle', ['--no-daemon', 'assembleRelease'], join(tree, 'android'))
    const unsigned = join(tree, 'android/app/build/outputs/apk/release/app-release-unsigned.apk')

    // The key is decrypted now only: the build never saw it.
    withAppKey(folder, ({ keystore, password }) => {
      try {
        run(signer, [
          'sign', '--ks', keystore, '--ks-key-alias', APP_ALIAS, '--ks-pass', `env:${STORE_PASSWORD}`,
          '--v4-signing-enabled', 'false', '--out', out, unsigned,
        ], { env: { ...process.env, [STORE_PASSWORD]: password } })
        checkApk(out)
      }
      catch (error) {
        rmSync(out, { force: true })
        throw error
      }
    })
  }
  finally {
    spawnSync('git', ['worktree', 'remove', '--force', tree], { cwd: REPO })
    rmSync(tree, { recursive: true, force: true })
  }
  console.log(`Signed APK: ${out}`)
}

const COMMANDS = {
  'app-key': appKey,
  'play-export': playExport,
  'upload-key': uploadKey,
  'apk': apk,
  'check-apk': checkApk,
  'check-tag': checkTag,
  'ci-sign': ciSign,
}

const [command, ...args] = process.argv.slice(2)
try {
  if (!Object.hasOwn(COMMANDS, command ?? '')) throw new Error(`usage: android-signing.mjs ${Object.keys(COMMANDS).join(' | ')}`)
  COMMANDS[command](...args)
}
catch (error) {
  console.error(`[android-signing] ${error.message}`)
  process.exitCode = 1
}
