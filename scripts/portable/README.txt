Fluffmind — portable solo package
=================================

Run in the background (recommended — no terminal needed):
  ./bin/fluffmind start              # macOS / Linux
  bin\fluffmind.cmd start            # Windows

  ./bin/fluffmind status
  ./bin/fluffmind stop

Foreground (keeps the terminal open):
  ./bin/fluffmind
  ./bin/fluffmind run

Options (work with run/start):
  --vault <path>   Vault folder (default: ./vault next to this package)
  --port <n>       Port (default: 3000)
  --host <addr>    Bind address (default: 127.0.0.1). There is no login, so a
                   non-loopback address is refused unless FLUFFMIND_ALLOW_OPEN=1
  --readonly       Reject vault mutations (sets VAULT_READONLY=true; never starts the daemon)
  --no-open        Do not open a browser
  --daemon         Start the sync daemon (experimental, see below)
  --no-daemon      No sync daemon (default)
  --daemon-port <n>  Sync daemon port on 127.0.0.1 (default: 8787)

Requirements:
  - Git must be installed and available on PATH
  - No Docker or Postgres needed (solo mode)

Point at an existing Foam/Obsidian vault:
  ./bin/fluffmind start --vault /path/to/your/vault

Read-only (browse without writing):
  ./bin/fluffmind start --vault /path/to/your/vault --readonly

Saving a note writes that note's file (editing foo changes foo.md) and commits it to the
vault's Git repo. The default ./vault and any empty folder become a Git repo on first
start. A non-empty folder you point at with --vault is only turned into one with
VAULT_GIT_INIT=1 (or run `git init` in it yourself). If the vault folder already sits
inside a Git repo (e.g. a project's foam/ folder), Fluffmind only writes the files and
leaves commits to you.

Sync daemon (experimental, --daemon): bin/fluffmind-daemon starts on 127.0.0.1 before the
app and stops with it. Notes you save then land under <vault>/writers/device/solo/…, and
nothing publishes them back to the original note yet. No Git commit per save.
Its key and mesh state live in ./data/daemon, its log in ./data/fluffmind-daemon.log.
A crashed launcher can leave it running: the next start/stop reaps it.

Background PID/log live in ./data/fluffmind.pid and ./data/fluffmind.log (Windows: errors in fluffmind.log.err).
Data / lock files live in ./data (not inside your vault git tree).
