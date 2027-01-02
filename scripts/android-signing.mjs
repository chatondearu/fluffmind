// Android release signing (ADR-038). RELEASING.md § Android has the steps.
// The maintainer, on their machine:
//   app-key <release-keys> <daily age1pq1…> <backup age1pq1…> <organisation>
//   play-export <release-keys> <encryption_public_key.pem> <pepk.jar> <out.zip>
//   upload-key <organisation>
//   apk <tag> <release-keys> [out folder]
//   release <tag> <release-keys>   apk, attached to the tag's draft GitHub Release, published
//   check-apk <apk>
// CI (the Play bundle, upload key only): check-tag, ci-sign <unsigned.aab> <signed.aab>.
// No password is printed or passed in argv; a clear key only lives in a private temp folder.
import { spawn } from 'node:child_process'
import { createHash, randomBytes, X509Certificate } from 'node:crypto'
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
// What the release workflow puts on the draft (a test compares with release-portable.yml).
const CI_ASSETS = [
  'darwin-arm64.tar.gz', 'darwin-x64.tar.gz', 'linux-x64.tar.gz', 'linux-x64-desktop.tar.gz', 'win-x64.zip',
  'linux-x64.deb', 'linux-x64.rpm', 'linux-x64.AppImage',
].map(name => `fluffmind-${name}`).concat('SHA256SUMS')
// The variable keytool and apksigner read the password from.
const STORE_PASSWORD = 'FLUFFMIND_STORE_PASSWORD'
// Post-quantum only: age refuses to mix these with X25519 recipients.
const PQ_RECIPIENT = /^age1pq1[02-9ac-hj-np-z]{1952}$/

const keyFile = process.env.SOPS_AGE_KEY_FILE || join(homedir(), '.config/sops/age/keys.txt')
// sops looks elsewhere by default on macOS: give it the same file everywhere.
if (existsSync(keyFile)) process.env.SOPS_AGE_KEY_FILE = keyFile

let interrupted
let child
let held = false
/** With a handler, Ctrl-C stops the script between two tools and `catch` / `finally` clean up. */
function holdSignals() {
  if (held) return
  held = true
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
    process.on(signal, () => {
      interrupted = signal
      child?.kill(signal)
    })
  }
}

/** Lets a signal that arrived reach its handler, then stops on it. */
async function stopIfInterrupted() {
  await new Promise(done => setTimeout(done, 1))
  if (interrupted) throw new Error(`stopped by ${interrupted}`)
}

/** Runs a tool to its end. `cleanup` ones run even after Ctrl-C, out of its reach. */
async function exec(command, args, { input, cleanup = false, ...options } = {}) {
  if (!cleanup) await stopIfInterrupted()
  const result = await new Promise((done) => {
    const started = spawn(command, args, {
      cwd: REPO,
      stdio: [input === undefined ? 'ignore' : 'pipe', 'pipe', 'inherit'],
      detached: cleanup,
      ...options,
    })
    if (!cleanup) child = started
    const output = { stdout: '', stderr: '' }
    for (const name of ['stdout', 'stderr']) {
      started[name]?.setEncoding('utf8').on('data', (data) => { output[name] += data })
    }
    // A tool that stops before reading its input fails by its exit status.
    started.stdin?.on('error', () => {}).end(input)
    started.on('error', error => done({ error }))
    started.on('close', (status, signal) => done({ status, signal, ...output }))
  })
  child = undefined
  if (!cleanup) await stopIfInterrupted()
  return result
}

/** Runs a tool; returns its stdout unless `stdio` sends it to the terminal. */
async function run(command, args, options) {
  const result = await exec(command, args, options)
  if (result.error?.code === 'ENOENT') throw new Error(`${command} not found (RELEASING.md § Android: tools)`)
  if (result.error) throw result.error
  if (result.status !== 0) throw new Error(`${command} failed (${result.signal ?? `exit ${result.status}`})`)
  return result.stdout
}

async function withPrivateDir(callback) {
  holdSignals()
  const dir = mkdtempSync(join(process.env.XDG_RUNTIME_DIR || tmpdir(), 'fluffmind-signing-'))
  try {
    return await callback(dir)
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

const signingFile = name => join(ROOT, 'android/signing', name)
const fingerprintFile = name => signingFile(`${name}.sha256`)

function readFingerprint(name) {
  const file = fingerprintFile(name)
  if (!existsSync(file)) throw new Error(`${file} is missing: make the key and commit its fingerprint first`)
  const digest = readFileSync(file, 'utf8').trim()
  if (!/^[0-9a-f]{64}$/.test(digest)) throw new Error(`${file} holds no SHA-256 fingerprint`)
  return digest
}

/** Writes a new file of `android/signing/`: public values, committed. */
function writeSigningFile(path, text) {
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, text, { flag: 'wx' })
}

function checkOrganisation(organisation) {
  // These would change the certificate's distinguished name.
  if (!organisation?.trim() || /[,+="\\<>;#\r\n]/.test(organisation)) {
    throw new Error('the organisation name must not be empty or hold , + = " \\ < > ; #')
  }
}

/** A new RSA 4096 key in a PKCS12 keystore (one password for the store and the key). */
async function newKey(dir, alias, organisation) {
  const keystore = join(dir, `${alias}.p12`)
  const password = randomBytes(32).toString('base64url')
  const env = { ...process.env, [STORE_PASSWORD]: password }
  const store = ['-keystore', keystore, '-alias', alias, '-storepass:env', STORE_PASSWORD]
  await run('keytool', [
    '-genkeypair', ...store, '-storetype', 'PKCS12', '-keyalg', 'RSA', '-keysize', '4096',
    '-validity', '10950', '-dname', `CN=FluffMind, O=${organisation}`,
  ], { env })
  const x509 = new X509Certificate(await run('keytool', ['-exportcert', '-rfc', ...store], { env }))
  return {
    keystore: readFileSync(keystore).toString('base64'),
    password,
    certificate: x509.toString(),
    fingerprint: x509.fingerprint256.replaceAll(':', '').toLowerCase(),
  }
}

const decrypt = async (file, options) =>
  JSON.parse(await run('sops', ['decrypt', '--output-type', 'json', file], options))

// sops takes recipients and identities from `SOPS_*` variables, over its configuration.
const withoutSopsVariables = () => Object.fromEntries(Object.entries(process.env)
  .filter(([name]) => !name.startsWith('SOPS_') || name === 'SOPS_AGE_KEY_FILE'))

/** Fails unless these age recipients, and no key of another kind, open the sops YAML. */
function checkRecipients(encrypted, recipients) {
  const lines = encrypted.split('\n')
  // sops writes its metadata last, under `sops:`.
  const start = lines.indexOf('sops:')
  const metadata = start < 0 ? [] : lines.slice(start + 1)
  const indent = metadata[0]?.match(/^ +/)?.[0]
  const refuse = (what) => { throw new Error(`the encrypted file ${what}: it is not written`) }
  if (!indent) refuse('has no sops metadata')
  for (const line of metadata) {
    if (/^\S/.test(line)) refuse('holds something after its metadata')
    const [, name, value] = line.match(new RegExp(`^${indent}([^ -][^:]*):(.*)$`)) ?? []
    if (!name || ['age', 'lastmodified', 'mac', 'version', 'mac_only_encrypted'].includes(name)) continue
    if (/_(suffix|regex)$/.test(name)) continue
    // Older sops versions list the kinds they do not use, empty.
    if (['kms', 'gcp_kms', 'azure_kv', 'hc_vault', 'hckms', 'pgp'].includes(name) && value.trim() === '[]') continue
    refuse(`can be opened through \`${name}\``)
  }
  const found = metadata.flatMap(line => line.match(/^ *(?:- +)?recipient: (\S+)$/)?.[1] ?? [])
  if (found.sort().join() !== [...recipients].sort().join()) {
    refuse('does not have exactly the daily and the backup recipients')
  }
}

async function appKey(...args) {
  const [folder, daily, backup, organisation] = args
  if (args.length !== 4 || !PQ_RECIPIENT.test(daily) || !PQ_RECIPIENT.test(backup)) {
    throw new Error('usage: app-key <release-keys checkout> <daily age1pq1…> <backup age1pq1…> <organisation>')
  }
  checkOrganisation(organisation)
  const secrets = join(releaseKeys(folder), SECRETS)
  refuseExisting(secrets)
  refuseExisting(fingerprintFile(APP_ALIAS))
  if (!existsSync(keyFile)) throw new Error(`no age identity at ${keyFile}: set SOPS_AGE_KEY_FILE`)
  const own = (await run('age-keygen', ['-y', keyFile])).trim().split('\n')
  if (!own.includes(daily)) throw new Error(`the first recipient must be an identity of ${keyFile}`)
  if (own.includes(backup)) throw new Error(`the backup identity must be offline, not in ${keyFile}`)

  const fingerprint = await withPrivateDir(async (dir) => {
    const key = await newKey(dir, APP_ALIAS, organisation)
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
    const env = withoutSopsVariables()
    const encrypted = await run('sops', [
      '--config', config, 'encrypt', '--filename-override', SECRETS,
      '--input-type', 'yaml', '--output-type', 'yaml', plain,
    ], { env })
    checkRecipients(encrypted, [daily, backup])
    mkdirSync(dirname(secrets), { recursive: true })
    writeFileSync(secrets, encrypted, { flag: 'wx' })
    try {
      // A file this machine cannot read back is worthless: fail now, not at release time.
      const read = await decrypt(secrets, { env })
      if (read.keystore_base64 !== key.keystore) throw new Error(`${secrets} does not decrypt to the key`)
      writeSigningFile(fingerprintFile(APP_ALIAS), `${key.fingerprint}\n`)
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
async function withAppKey(folder, callback) {
  const secrets = join(releaseKeys(folder), SECRETS)
  if (!existsSync(secrets)) throw new Error(`${secrets} is missing: run app-key first`)
  await withPrivateDir(async (dir) => {
    const data = await decrypt(secrets)
    const keystore = join(dir, 'app-signing.p12')
    writeFileSync(keystore, Buffer.from(data.keystore_base64, 'base64'), { mode: 0o600 })
    await callback({ dir, keystore, password: data.password })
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
async function playExport(...args) {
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

  await withAppKey(folder, async ({ dir, keystore, password }) => {
    const launcher = join(dir, 'PepkLauncher.java')
    writeFileSync(launcher, PEPK_LAUNCHER)
    try {
      const result = await exec('java', [
        '-cp', jar, launcher, `--keystore=${keystore}`, `--alias=${APP_ALIAS}`, `--output=${out}`,
        '--include-cert', '--rsa-aes-encryption', `--encryption-key-path=${publicKey}`,
      ], { cwd: dir, input: `${password}\n`, stdio: ['pipe', 'pipe', 'pipe'] })
      process.stderr.write(`${result.stdout ?? ''}${result.stderr ?? ''}`.replaceAll(password, '***'))
      if (result.status !== 0 || !existsSync(out)) {
        throw new Error(`PEPK failed (${result.error?.code ?? result.signal ?? `exit ${result.status}`})`)
      }
    }
    catch (error) {
      rmSync(out, { force: true })
      throw error
    }
  })

  console.log(`Wrote ${out}`)
  console.log('Give it to Play App Signing in the Console, then delete it.')
}

const gh = (args, options) => run('gh', args, options)

/** Makes the upload key and puts it in the secrets of the protected environment. No copy stays. */
async function uploadKey(...args) {
  const [organisation] = args
  if (args.length !== 1) throw new Error('usage: upload-key <organisation>')
  checkOrganisation(organisation)
  const certificate = signingFile(`${UPLOAD_ALIAS}.pem`)
  refuseExisting(fingerprintFile(UPLOAD_ALIAS))
  refuseExisting(certificate)
  // GitHub makes a missing environment by itself, with no protection: never write to one.
  const environment = JSON.parse(await gh(['api', `repos/{owner}/{repo}/environments/${ENVIRONMENT}`]))
  if (!environment.protection_rules?.some(rule => rule.type === 'required_reviewers')) {
    throw new Error(`the environment ${ENVIRONMENT} has no required reviewer`)
  }
  const policies = environment.deployment_branch_policy?.custom_branch_policies
    ? JSON.parse(await gh(['api', `repos/{owner}/{repo}/environments/${ENVIRONMENT}/deployment-branch-policies`])).branch_policies
    : []
  if (!policies.length || !policies.every(policy => policy.type === 'tag' && policy.name === 'v*')) {
    throw new Error(`the environment ${ENVIRONMENT} must accept the tags v* only`)
  }
  const names = JSON.parse(await gh(['secret', 'list', '--env', ENVIRONMENT, '--json', 'name']))
    .map(secret => secret.name)
  const present = [UPLOAD_KEYSTORE, UPLOAD_PASSWORD].filter(name => names.includes(name))
  if (present.length) throw new Error(`${ENVIRONMENT} already has ${present.join(', ')}, not overwriting it`)

  const fingerprint = await withPrivateDir(async (dir) => {
    const key = await newKey(dir, UPLOAD_ALIAS, organisation)
    const set = []
    let wrote = false
    try {
      for (const [name, value] of [[UPLOAD_KEYSTORE, key.keystore], [UPLOAD_PASSWORD, key.password]]) {
        // Listed first: a Ctrl-C can land after GitHub has it.
        set.push(name)
        // On stdin: gh encrypts it for GitHub, argv never holds it.
        await gh(['secret', 'set', name, '--env', ENVIRONMENT], { input: value })
      }
      writeSigningFile(certificate, key.certificate)
      wrote = true
      writeSigningFile(fingerprintFile(UPLOAD_ALIAS), `${key.fingerprint}\n`)
    }
    catch (error) {
      if (wrote) rmSync(certificate, { force: true })
      for (const name of set) {
        try {
          await gh(['secret', 'delete', name, '--env', ENVIRONMENT], { cleanup: true })
        }
        catch {
          console.error(`[android-signing] ${name} may be in ${ENVIRONMENT}: check, and delete it by hand`)
        }
      }
      throw error
    }
    return key.fingerprint
  })

  console.log(`Set ${UPLOAD_KEYSTORE} and ${UPLOAD_PASSWORD} in the environment ${ENVIRONMENT}`)
  console.log(`Wrote ${certificate}`)
  console.log(`Wrote ${fingerprintFile(UPLOAD_ALIAS)}: ${fingerprint}`)
  console.log('Commit both files.')
}

const serverVersion = root => readFileSync(join(root, 'crates/fluffmind-server/Cargo.toml'), 'utf8')
  .match(/^version = "(.+)"$/m)[1]

/** Refuses a version that has no Android version code. */
const checkVersion = version => run('bash', [join(REPO, 'android/version-code.sh'), version])

/** CI: the pushed tag must be `v<the server's version>`. */
async function checkTag() {
  const version = serverVersion(REPO)
  if (process.env.GITHUB_REF !== `refs/tags/v${version}`) {
    throw new Error(`${process.env.GITHUB_REF || 'no ref'} is not the tag v${version} of this version`)
  }
  await checkVersion(version)
}

function sameCertificate(found, expected) {
  if (!found.length || found.some(digest => digest !== expected)) {
    throw new Error(`signing certificate SHA-256 is ${found.join(', ') || 'missing'}, expected ${expected}`)
  }
}

/** SHA-256 of the certificates that signed a bundle. */
async function bundleCertificates(aab) {
  // apksigner does not read bundles; keytool reads the JAR signature. English for the label.
  const report = await run('keytool', ['-J-Duser.language=en', '-printcert', '-jarfile', aab])
  return [...report.matchAll(/SHA256: ((?:[0-9A-F]{2}:){31}[0-9A-F]{2})/g)]
    .map(match => match[1].replaceAll(':', '').toLowerCase())
}

/** CI (android-release.yml): signs the unsigned bundle with the environment's upload key. */
async function ciSign(...args) {
  if (args.length !== 2) throw new Error('usage: ci-sign <unsigned.aab> <signed.aab>')
  const [input, output] = args.map(path => resolve(path))
  await checkTag()
  const expected = readFingerprint(UPLOAD_ALIAS)
  for (const name of [UPLOAD_KEYSTORE, UPLOAD_PASSWORD]) {
    if (!process.env[name]) throw new Error(`${name} is not set`)
  }
  if (!existsSync(input)) throw new Error(`no file at ${input}`)
  refuseExisting(output)

  await withPrivateDir(async (dir) => {
    const keystore = join(dir, 'upload.p12')
    writeFileSync(keystore, Buffer.from(process.env[UPLOAD_KEYSTORE], 'base64'), { mode: 0o600 })
    try {
      await run('jarsigner', [
        '-keystore', keystore, '-storepass:env', UPLOAD_PASSWORD, '-keypass:env', UPLOAD_PASSWORD,
        '-sigalg', 'SHA256withRSA', '-digestalg', 'SHA-256',
        '-signedjar', output, input, UPLOAD_ALIAS,
      ])
      sameCertificate(await bundleCertificates(output), expected)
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
async function checkApk(...args) {
  if (args.length !== 1) throw new Error('usage: check-apk <apk>')
  const expected = readFingerprint(APP_ALIAS)
  const report = await run(apksigner(), ['verify', '--print-certs', resolve(args[0])])
  sameCertificate([...report.matchAll(/certificate SHA-256 digest: ([0-9a-f]{64})/g)].map(match => match[1]), expected)
  console.log(`${args[0]}: app signing certificate SHA-256 ${expected}`)
}

/**
 * The commit of the local `tag`, which origin's tag of that name must point at too, and which
 * must still be `expected` when given.
 */
async function publishedCommit(tag, expected) {
  const commit = (await run('git', ['rev-parse', '--verify', `refs/tags/${tag}^{commit}`])).trim()
  const listed = (await run('git', ['ls-remote', 'origin', `refs/tags/${tag}`, `refs/tags/${tag}^{}`]))
    .split('\n').filter(Boolean)
  // An annotated tag lists its commit on the `^{}` line.
  const origin = (listed.find(line => line.endsWith('^{}')) ?? listed[0])?.split('\t')[0]
  if (origin !== commit) {
    throw new Error(`the local tag ${tag} (${commit}) is not origin's (${origin ?? 'no such tag'})`)
  }
  if (expected && commit !== expected) throw new Error(`the tag ${tag} moved from ${expected} to ${commit}`)
  return commit
}

// The tag's build code runs as the maintainer. This only keeps the secrets held in variables
// from it: it can still read their files.
const buildEnvironment = () => Object.fromEntries(Object.entries(process.env)
  .filter(([name]) => !/^(SOPS_AGE_KEY|(GH|GITHUB)_TOKEN$)/.test(name)))

const apkName = version => `fluffmind-android-${version}.apk`
const checksumName = apk => `${apk}.sha256`
// Published (immutable) before the APK had a checksum asset.
const NO_CHECKSUM = ['v2.0.0-rc.4']

/** The checksum asset of the APK at `path`, as `sha256sum` writes and checks it. */
const checksumLine = (path, name) => `${createHash('sha256').update(readFileSync(path)).digest('hex')}  ${name}\n`

/** Builds the APK of `tag` in its own checkout, then signs it with the app signing key. */
async function apk(...args) {
  const [tag, folder, outFolder = '.'] = args
  if (args.length < 2 || args.length > 3 || !tag.startsWith('v')) {
    throw new Error('usage: apk <tag v…> <release-keys checkout> [out folder]')
  }
  await buildApk(tag, folder, outFolder)
}

async function buildApk(tag, folder, outFolder, expected) {
  const version = tag.slice(1)
  await checkVersion(version)
  const commit = await publishedCommit(tag, expected)
  const out = resolve(outFolder, apkName(version))
  refuseExisting(out)
  // Everything that can be missing, before a long build.
  if (!existsSync(dirname(out))) throw new Error(`no folder ${dirname(out)}`)
  readFingerprint(APP_ALIAS)
  const signer = apksigner()
  if (!existsSync(join(releaseKeys(folder), SECRETS))) throw new Error(`no ${SECRETS} in ${folder}: run app-key first`)
  if (!process.env.ANDROID_NDK_HOME) throw new Error('set ANDROID_NDK_HOME (android/gradle.properties pins the NDK)')
  for (const tool of ['sops', 'gradle', 'pnpm', 'cargo']) await run(tool, ['--version'])

  holdSignals()
  // Its own checkout: nothing uncommitted or left from another build goes into the APK.
  mkdirSync(join(REPO, 'target'), { recursive: true })
  const tree = mkdtempSync(join(REPO, 'target/android-release-'))
  try {
    await run('git', ['worktree', 'add', '--detach', tree, commit], { stdio: 'inherit' })
    if (serverVersion(tree) !== version) throw new Error(`${tag} holds version ${serverVersion(tree)}`)
    console.log(`Building ${tag} (${commit})`)
    const build = (command, commandArgs, cwd = tree) => run(command, commandArgs, { cwd, stdio: 'inherit', env: buildEnvironment() })
    await build('pnpm', ['install', '--frozen-lockfile'])
    await build('pnpm', ['--filter', '@fluffmind/web', 'run', 'generate'])
    await build('bash', ['android/build-rust.sh', 'arm64-v8a', 'x86_64'])
    await build('gradle', ['--no-daemon', 'assembleRelease'], join(tree, 'android'))
    const unsigned = join(tree, 'android/app/build/outputs/apk/release/app-release-unsigned.apk')

    // The key is decrypted now only: the build never saw it.
    await withAppKey(folder, async ({ keystore, password }) => {
      try {
        await run(signer, [
          'sign', '--ks', keystore, '--ks-key-alias', APP_ALIAS, '--ks-pass', `env:${STORE_PASSWORD}`,
          '--v4-signing-enabled', 'false', '--out', out, unsigned,
        ], { env: { ...process.env, [STORE_PASSWORD]: password } })
        await checkApk(out)
      }
      catch (error) {
        rmSync(out, { force: true })
        throw error
      }
    })
  }
  finally {
    await exec('git', ['worktree', 'remove', '--force', tree], { cleanup: true, stdio: 'ignore' })
    rmSync(tree, { recursive: true, force: true })
  }
  console.log(`Signed APK: ${out}`)
}

/** The GitHub Release of `tag`, draft or not. */
async function releaseOf(tag) {
  try {
    return JSON.parse(await gh(['release', 'view', tag, '--json', 'isDraft,assets']))
  }
  catch (error) {
    throw new Error(`cannot read the GitHub Release ${tag} (${error.message}): has its Release run finished?`)
  }
}

/** Fails unless the latest Release run of `tag`, at `commit`, succeeded. */
async function checkReleaseRun(tag, commit) {
  const runs = JSON.parse(await gh([
    'run', 'list', '--workflow', 'release-portable.yml', '--event', 'push', '--branch', tag,
    '--json', 'headSha,status,conclusion',
  ]))
  // Newest first.
  const latest = runs.find(found => found.headSha === commit)
  if (latest?.status !== 'completed' || latest.conclusion !== 'success') {
    const state = latest ? latest.conclusion || latest.status : 'missing'
    throw new Error(`the Release run of ${tag} is not green (${state})`)
  }
}

/** Fails unless the release of `tag` is still a draft holding the workflow's assets and `added`. */
async function checkDraft(tag, added) {
  const { isDraft, assets } = await releaseOf(tag)
  if (!isDraft) throw new Error(`${tag} is no longer a draft`)
  const expected = [...CI_ASSETS, ...added].sort()
  const found = assets.filter(asset => asset.state === 'uploaded').map(asset => asset.name).sort()
  if (assets.length !== found.length || found.join() !== expected.join()) {
    throw new Error(`the draft ${tag} does not hold exactly ${expected.join(', ')} (it has ${found.join(', ') || 'nothing'}): not publishing`)
  }
}

/** Downloads the release's asset `name` into the new folder `dir`. */
async function downloadAsset(tag, name, dir) {
  await gh(['release', 'download', tag, '--pattern', name, '--dir', dir])
  return join(dir, name)
}

/**
 * Builds and signs the APK of `tag`, attaches it and its checksum to the tag's draft release and
 * publishes it.
 * A publication cannot be undone (immutable releases). After a failure, run it again.
 */
async function release(...args) {
  const [tag, folder] = args
  if (args.length !== 2 || !tag.startsWith('v')) {
    throw new Error('usage: release <tag v…> <release-keys checkout>')
  }
  const version = tag.slice(1)
  await checkVersion(version)
  const commit = await publishedCommit(tag)
  await run('git', ['fetch', 'origin', 'main'])
  if ((await exec('git', ['merge-base', '--is-ancestor', commit, 'FETCH_HEAD'])).status !== 0) {
    throw new Error(`the tag ${tag} (${commit}) is not on origin's main`)
  }
  const name = apkName(version)
  const found = await releaseOf(tag)

  await withPrivateDir(async (dir) => {
    if (!found.isDraft) {
      if (!found.assets.some(asset => asset.name === name)) {
        throw new Error(`${tag} is published without ${name} and takes no new asset (RELEASING.md § A failed run)`)
      }
      const checksum = checksumName(name)
      const summed = found.assets.some(asset => asset.name === checksum)
      if (!summed && !NO_CHECKSUM.includes(tag)) {
        throw new Error(`${tag} is published without ${checksum} and takes no new asset (RELEASING.md § A failed run)`)
      }
      // An earlier run got that far: only check what users download.
      const published = join(dir, 'published')
      const apkFile = await downloadAsset(tag, name, published)
      if (summed && readFileSync(await downloadAsset(tag, checksum, published), 'utf8') !== checksumLine(apkFile, name)) {
        throw new Error(`the published ${checksum} does not match ${name}`)
      }
      await checkApk(apkFile)
      console.log(`${tag} is already published with ${name}${summed ? ` and ${checksum}` : ' (no checksum asset)'}`)
      return
    }
    await checkReleaseRun(tag, commit)
    await buildApk(tag, folder, dir, commit)
    const file = join(dir, name)
    // The build is long: the tag may have moved, or the Release run started again.
    await publishedCommit(tag, commit)
    await checkReleaseRun(tag, commit)
    const checksum = checksumName(name)
    writeFileSync(join(dir, checksum), checksumLine(file, name))
    const added = [name, checksum]
    // `--clobber`: replaces what an earlier run left on the draft.
    await gh(['release', 'upload', tag, ...added.map(asset => join(dir, asset)), '--clobber'])
    // Publishing locks the assets: check what GitHub holds first.
    for (const asset of added) {
      const uploaded = await downloadAsset(tag, asset, join(dir, 'uploaded'))
      if (!readFileSync(uploaded).equals(readFileSync(join(dir, asset)))) {
        throw new Error(`the ${asset} on the draft is not the one made here: not publishing`)
      }
    }
    // Again, right before what cannot be undone: a Release run started again replaces the draft.
    await publishedCommit(tag, commit)
    await checkReleaseRun(tag, commit)
    await checkDraft(tag, added)
    await gh(['release', 'edit', tag, '--draft=false'])
    console.log(`Published ${tag} with ${added.join(' and ')}`)
  })

  console.log(`Left to do: on a branch, scripts/bump-formula.sh ${version} (RELEASING.md § Cut a release, step 5)`)
}

const COMMANDS = {
  'app-key': appKey,
  'play-export': playExport,
  'upload-key': uploadKey,
  'apk': apk,
  'release': release,
  'check-apk': checkApk,
  'check-tag': checkTag,
  'ci-sign': ciSign,
}

const [command, ...args] = process.argv.slice(2)
try {
  if (!Object.hasOwn(COMMANDS, command ?? '')) throw new Error(`usage: android-signing.mjs ${Object.keys(COMMANDS).join(' | ')}`)
  await COMMANDS[command](...args)
}
catch (error) {
  console.error(`[android-signing] ${error.message}`)
  process.exitCode = 1
}
