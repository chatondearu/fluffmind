# Changelog

All notable changes to Fluffmind are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/). How a release is cut: [RELEASING.md](./RELEASING.md).

## [Unreleased]

### Upgrade notes

- **`docker-compose.coolify-image.yml` has no default image tag**: set `FLUFFMIND_IMAGE_TAG` to an
  exact version before you deploy. It defaulted to `beta`, which is no longer updated.

### Added

- **Android: privacy policy and licences**: Settings → About links the
  [privacy policy](./apps/docs/privacy.md) and lists the licences of the build, and the docs have an
  [Android guide](./apps/docs/guide/android.md).
- **A checksum for the Android APK**: releases also hold `fluffmind-android-<version>.apk.sha256`
  (`sha256sum` format). `2.0.0-rc.4` has none: check its signing certificate
  ([Install](./apps/docs/guide/install.md#android)).

## [2.0.0-rc.4] - 2027-01-01

Fourth release candidate of 2.0.0: vault export and import, a security fix, and the first test
build of the Android app.

### Added

- **Export and import a vault.** Settings → Vault downloads a vault as a zip and imports one
  without overwriting anything: a different file at a taken path is kept as `name (imported)`.
- **Android app (public test build).** The signed APK is attached to the GitHub release; it is
  **not on Google Play yet**. FluffMind runs on the phone (Android 11 or later) and works offline, syncs
  with WebDAV and S3 folders while open, on opening and on leaving, attaches photos and files,
  and exports and imports vaults. Uninstalling it deletes its notes, and Android's backup and
  device transfer do not copy them: export or sync them first. An earlier debug build is a
  separate app, whose notes are not carried over. Guide:
  [FluffMind for Android](./android/README.md).

### Security

- A note can no longer make the app send your session to another program listening on another
  port of the same machine. Web images now load without cookies; in Safari and the macOS and
  Linux app windows, only `https://` web images show.

## [2.0.0-rc.3] - 2026-12-29

Third release candidate of 2.0.0: fixes for the Linux AppImage and the desktop window.

### Fixed

- **Linux AppImage behind a proxy**: it uses GNOME's proxy settings, or on other desktops
  `http_proxy`, `https_proxy` and `no_proxy`, again, so https images load.
- **Linux AppImage**: finds the CA certificates on systems that only have
  `/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem`; when it cannot make its working folder it
  uses the data directory, else opens your browser, never loading files from the folder it was
  started in; folders left by earlier runs are removed.
- **Desktop window**: a close timer that fires early is armed again instead of stalling.

## [2.0.0-rc.2] - 2026-12-28

Second release candidate of 2.0.0: installable Linux packages.

### Added

- **Linux packages.** `fluffmind-linux-x64.deb` and `.rpm` install from the software center, with
  the menu entry, the icon and WebKitGTK. `fluffmind-linux-x64.AppImage` runs without installing
  anything, brings WebKitGTK with it and offers to add itself to the menu. Updates are manual.
  Guide: [Linux](./apps/docs/guide/getting-started.md#linux).

### Fixed

- **Linux: closing the desktop window no longer stalls** until the mouse moves, then quits with
  "The page did not answer the close", possibly dropping unsaved edits.
- **Linux, NVIDIA on Wayland: the desktop window no longer dies at start** with "Error 71
  (Protocol error)". It sets `__NV_DISABLE_EXPLICIT_SYNC=1` there, unless you already set it.
- **Desktop window: a file clicked in the sidebar or in a note opens only in FluffMind**, no
  longer in your browser too.

## [2.0.0-rc.1] - 2026-12-27

First release candidate of 2.0.0: note history and Recently deleted, HTML pages you can edit and
share with a link, and Git snapshots that commit each author's changes apart.

### Upgrade notes

- **Note history is stored in `history.db`** in the data directory, with the earlier versions of
  your notes and the items in Recently deleted. Back it up with the rest of the data directory. A
  vault with Git snapshots or a GitHub repository keeps 30 days by default; any other vault keeps
  everything (Settings → Vault → History).
- **Git snapshots commit differently** (#364). Each author's changes are committed after that
  author pauses for 5 minutes (30 seconds once they have been writing for an hour), with a
  generated message, and snapshot commits are never signed. When the remote moved, your snapshots
  are replayed on top of its new commits; this needs Git 2.40 or later.
- **The agent API is now 3**: upgrade the server before the `fluffmind` command.
- **The `:beta` image tag is no longer updated**: it stays on `2.0.0-beta.9`. A release candidate
  publishes its version tag only, so set `FLUFFMIND_IMAGE_TAG=2.0.0-rc.1` to get this one.
  `:latest` will follow stable releases.
- **The documentation moved** to <https://chatondearu.github.io/fluffmind/docs/>; the old
  addresses redirect. The root address is now the FluffMind website.

### Added

- **Note history** (#369, #370, #371, #372). A version of each note is kept when an author's
  writing session ends. **History** in a note's `⋯` menu (or **Show history** in the palette)
  lists the versions with their author and origin, reads one, compares it with the current note
  and restores it; a restore can itself be undone. A vault owner can delete one version or clear a
  note's history, and sets how long versions are kept. Guide:
  [Note history](./apps/docs/guide/history.md).
- **Commit identity** (#365). Settings → Account sets the name and email on your snapshot
  commits. Without one, the solo owner's commits use the repository's `user.name` / `user.email`,
  else FluffMind makes a stable pseudonym. Your account email is never used.
- **MIT license.** FluffMind is now licensed under the [MIT license](./LICENSE).
- **A website** for FluffMind, and a user guide reorganised for note takers, with new pages.
- **Public links to an HTML page** (#378). A vault owner shares one `.html` file read-only with
  **Share…**: the link expires after 7 days by default (at most 30, or "until revoked" by choice)
  and can be revoked. The page runs sandboxed and never holds the link.
- **Recently deleted** (#373). Notes, folders and files you delete in FluffMind wait in a per-vault
  Recently deleted view (sidebar footer, or the palette) until you restore them or the retention
  time passes. Restore needs no dialog: a toast says where it landed, and a taken name gets
  `(restored)`. Writers can delete one item for good or empty the list; a `read` member only looks.
  A delete the trash cannot keep (over 512 MiB) offers Delete permanently. A remote server older
  than the version store has no Recently deleted, and its delete confirm keeps "cannot be undone".
- Agents can list a note's versions and restore one: `list_versions` / `restore_version` (MCP),
  `/api/agent/versions`, `fluffmind note history` / `note restore`.
- **HTML pages** (#376). A `.html` or `.htm` file of a vault shows in the tree and opens in a
  sandboxed frame: its script runs, but it cannot reach your session or your notes. Its own
  network calls go to `https` addresses only. Files over 25 MB are not shown. Deleting a folder
  deletes the pages in it, like its notes and attachments.
- **Edit an HTML page** (#377). A writer switches a page to Edit, changes its source in a code
  editor (HTML, CSS and JavaScript highlighting) and saves it with Save or Ctrl/Cmd+S. The file is
  written byte for byte: its line endings and byte order mark stay. A page that mixes line endings
  or is not UTF-8 stays viewable but is not edited. A change made elsewhere meanwhile is refused,
  never overwritten. Readers see no editor.
- **Sync now in the sidebar** (#366). With Git snapshots on, the Git status row at the foot of the
  sidebar is a button for writers: it reads "Modified, not synced" right after a save, and a click
  saves a snapshot at once. Snapshot now (here, in the palette and in Settings) can run once every
  10 seconds; a click sooner shows "Try again in N s", not an error.

### Fixed

- A command such as `fluffmind token create`, or an account change, no longer fails with "database
  is locked" when another Fluffmind process writes to the same data dir at that moment: it waits.
- WebDAV sync: notes in sub-folders now sync to Nextcloud, ownCloud and other sabre/dav servers
  (only the vault root did, the others failed "not found"). The next run sends what was missed.
- A wide table in Settings no longer scrolls the whole page sideways.

## [2.0.0-beta.9] - 2026-12-16

Agents read and write your notes through Fluffmind: switch them on per vault in Settings →
Agents, run the `fluffmind` command from any repository, and no change is lost when the app is
closed. Guide: [Agent access](./apps/docs/guide/agents.md).

### Breaking changes and upgrade notes

- **The Node agent CLI is gone** (`packages/cli`, `scripts/install-cli.sh`), and so are the flake
  packages `fluffmind-cli` and `default` (`nix run github:chatondearu/fluffmind` no longer
  works) (#352). Use the `fluffmind` binary from the releases or Homebrew, and delete an old
  `~/.local/bin/fluffmind` wrapper (or let **Install the fluffmind command** replace it, below).
- **One Fluffmind per vault folder** (#350). A second `fluffmind serve` on a folder another one
  has open refuses to start, and `fluffmind mcp --vault …` on a vault the app has open exits
  with "Fluffmind is running on this vault (<folder>): use `<url>/api/mcp`". Point your MCP
  client at that URL while the app runs. `fluffmind mcp --vault <id>` now opens only that vault.
- **Remote servers: upgrade the app and the server together** (#358). The remote API goes to
  version 2; an app on this release shows a server still on 2.0.0-beta.8 as incompatible, and
  an older app shows this server the same way.
- `FLUFFMIND_NO_OPEN` now also marks the instance as a server: Settings → Agents does not
  connect the CLI and offers neither the agent service nor the command install (#353).

### Added

- **Settings → Agents, for the whole app** (#353). One switch per vault you own, all off by
  default. A vault that is on shows its MCP endpoint and its tokens. On a desktop, turning a vault
  on also connects the `fluffmind` command to it (a `cli@<computer>` token stored in your user
  `credentials.toml`); turning it off revokes that token. `fluffmind agent login --desktop --vault
  <id>` does the same from a terminal.
- **Agent service, opt-in** (#354). On a desktop, Settings → Agents → **Agent service** keeps
  Fluffmind running for your agents after you close the window: a LaunchAgent on macOS, a logon
  task on Windows, a systemd user unit on Linux, as your user, no admin rights. The window hands
  its vaults to the service and attaches to it; turning it off hands them back. A Homebrew service
  (`brew services start fluffmind`) shows as "managed by Homebrew" and no second service is
  registered.
- **The `fluffmind` command for agents** (#352, #355). `fluffmind agent login|status|logout`, then
  `fluffmind note read|write|create|patch|query|search|move`, with JSON on stdout and exit codes an
  agent can act on (0 ok, 1 refused, 2 configuration or permission, 3 network, 4 queued). Every
  write carries the hash it read, so it never overwrites a change made meanwhile. A
  `.fluffmind.toml` at the root of a repository (`vault`, `folder`, optional `server`; never a
  token) names the vault, and `docs/x.md` in the repository is note `docs/x`. The command finds
  the server's token, else the local agent service's, and says why when it cannot: no credential,
  service off, or agent access off for that vault. CI can set `FLUFFMIND_URL` and
  `FLUFFMIND_TOKEN`.
- **No agent change lost when Fluffmind does not answer** (#356). A write that meets an outage is
  retried for 15 s, then kept in an outbox (exit 4) and sent by the next `fluffmind note`
  command. `fluffmind outbox list|retry|drop|apply` manages it; `apply --git` commits the change on
  a local branch of its own (never your branch, never pushed), `apply --local` writes it into the
  vault while Fluffmind is stopped. A change that meets an edit made meanwhile is saved as
  `<note>.conflict-agent-<date>`.
- **Install the `fluffmind` command from the app** (#357). On a desktop, Settings → Agents →
  **Install the fluffmind command** links `~/.local/bin/fluffmind` to the app (macOS, Linux) or
  adds its folder to your user `PATH` (Windows), with no admin rights; **Remove** takes it back.
  It never replaces anything but a dangling link left by a moved Fluffmind.
- **Agents on a remote server's vault** (#358). On a desktop signed in to a server (Settings →
  Servers), Settings → Agents lists that server's vaults too; an agent names one as
  `<server>~<vault>` and the desktop relays its calls with the sign-in it already holds. Signing
  the desktop out of the server stops its agents; removing the server revokes their tokens.
- **Agent API 2** (#351), on REST, MCP and the command: content hashes on read and write, create
  a note (from a template too), patch the frontmatter without touching the body, query notes by
  folder and frontmatter, move a note with its links rewritten. Agent writes are marked as such
  in the vault's live updates (#358).
- **One writer per Git branch** (#350). On a GitHub or Git `sync` vault, **Claim writer** (the
  GitHub banner, Settings → Vault) records this instance as the one that pushes the branch;
  another instance keeps its commits local and says who writes it.

### Fixed

- `fluffmind serve` no longer exits, freeing its vaults, when the terminal or pipe reading its
  output closes.

### Development

- Agent access is specified in PRD-052 and ADR-034 (#349). HTML pages and sharing are researched
  and specified in PRD-051 and ADR-033; that code is not in this release (#347).
- CI builds and lints the Windows release build on pull requests (#357).
- The Homebrew formula and the Nix package point at 2.0.0-beta.8 (#348).

## [2.0.0-beta.8] - 2026-12-14

Sync a vault to WebDAV or S3, and a link that names a note by its path now opens that note.

### Upgrade notes

- **Modules are off by default.** Nothing changes until an admin (the solo owner) allows a
  module for the server, then a vault owner switches it on for that vault (#327).
- **A sync target's secrets and the vault encryption key are stored in `fluffmind.db`.**
  Back up the data directory with the vault. Losing the key makes encrypted remote copies
  unreadable (#329, #336).
- **Backlinks and the graph may gain links** that used a partial path (`[[product/vision]]`)
  or a relative path (`[[../product/vision]]`). Those links now count (#343).
- **In team mode, a target URL a non-admin owner sets must be https and not an internal
  address.** An admin may allow an internal origin with `[sync] allowed_origins` in
  `fluffmind.toml`. An admin's save trusts the address only when that admin sets the URL
  (#332, #333, #337).

### Added

- **Built-in modules, off until an admin or the solo owner allows them** (#327, #337, #339).
  Settings → Modules allows a module for the server; a vault owner then switches it on in
  Settings → Vault → Modules. The page is listed even when no module is available, and says
  so. On an open instance (no lock) the switches stay read-only and say to lock the server
  first.
- **Settings → Vault has General and Synchronisation tabs** (#326, #328). Git snapshots and
  the GitHub repository settings are under Synchronisation (`/settings/vault?tab=sync`).
- **Sync to WebDAV and S3** from Settings → Vault → Synchronisation (#329, #330, #331, #332,
  #333, #334, #335, #337, #341). Back up, or sync both ways — one two-way source per vault
  (Git, a GitHub repository, or one sync target). WebDAV covers Nextcloud, ownCloud, a NAS
  and Apache; S3 covers AWS, B2, R2, Wasabi, MinIO, Garage and Hetzner. Test connection
  before a save (a failed test can still be saved with "Add anyway"). Sync now. A first sync
  into a non-empty vault, or a run deleting more than 50 % or more than 500 files, pauses
  until you confirm it. A conflict keeps your file and stores theirs as
  `name.conflict-<target>-<date>.md`, and the target lists those conflicts. Files over 25 MB
  are skipped. Guides: [Sync](./apps/docs/guide/sync.md),
  [Syncthing and rclone](./apps/docs/guide/sync-interop.md).
- **Optional `age` encryption, with a per-vault key shown once — save it** (#336, #340,
  #342). File names stay readable with a `.age` suffix; the contents are encrypted with that
  key. Import the same key on another device. Turning encryption on or off uploads every file
  in the new form after you confirm, then deletes the old copies (one changed on the target
  meanwhile is left and listed). A file that does not open with the key is listed and never
  written into the vault.

### Changed

- **A wikilink with a partial path or a relative path finds its note** (#343).
  `[[product/vision]]` opens the one note whose path ends that way; `[[../product/vision]]`
  and `[[./note]]` are read from the note that holds the link. A link with a path that finds
  nothing says the note was not found ("No note at …") instead of "That did not work", and
  creates nothing. A bare name still creates the note. On a move, a relative link stays
  relative and a suffix that still names one note stays a suffix.

### Fixed

- **A Markdown link to a note opens that note** (#344). `[index](index.md)` and
  `[x](../a/b.md)` open the note, in the rendered view and in the source view, instead of a
  new page named `index.md`. A path that finds nothing says the note was not found and
  creates nothing. Two links written next to each other each open their own note.
- A read-only WebDAV folder stops the target instead of an error for every file (#334).
- Turning a target's encryption back before the next run keeps copies an earlier change left
  on the remote. An old copy already deleted there is no longer listed as changed (#340).

### Development

- Browser tests cover sync end to end against WebDAV and S3, and CI measures a 5 000-note first
  sync against WebDAV (#341).
- Modules and sync are specified in PRD-050 and ADR-031 (#317, #325, #345). Plugin research
  (#316, #322). ADR-032: third-party plugins will be WASM components; that code is not in this
  release (#338).
- Product notes `prd/` and `plans/` now live under `foam/` (#321).
- The Homebrew formula and the Nix package point at 2.0.0-beta.7 (#320).

## [2.0.0-beta.7] - 2026-12-13

The app in its own window on Linux, files that open in the app from a note, and a Markdown mode
that keeps the frontmatter as written.

### Upgrade notes

- **Dates are written and read as plain dates** (#306). A date property FluffMind writes is now
  plain (unquoted): `added: 2026-12-12`, so other YAML tools read it as a date. A date written
  unquoted is now shown, and answered to agents and MCP, as written (`2026-12-12`), no longer as
  an ISO timestamp (`2026-12-12T00:00:00.000Z`).
- **Changing a server's files from your computer needs that server on 2.0.0-beta.7 too** (#300).
  Until it is updated (its `/health` says `attachmentWrites: true`), the upload, rename, move
  and delete controls of its vaults stay hidden and its files stay read-only.

### Added

- **The app opens in its own window on Linux too** (ADR-027 § 5, amended; #294). A new archive,
  `fluffmind-linux-x64-desktop.tar.gz`, holds a build with the native window (WebKitGTK 4.1),
  an app-menu entry and its icon:
  `tar -xzf fluffmind-linux-x64-desktop.tar.gz --no-overwrite-dir -C ~/.local` (`~/.local/bin`
  on `PATH`). It needs WebKitGTK 4.1 at 2.38 or later (`libwebkit2gtk-4.1-0` on Debian and
  Ubuntu, `webkit2gtk4.1` on Fedora) and glibc 2.35 or later, and does not start without them; the static
  `fluffmind-linux-x64` archive, the Homebrew formula and the image keep opening the browser.
  If GTK cannot start, the window falls back to the browser. On NixOS:
  `nix profile install github:chatondearu/fluffmind#fluffmind-desktop`.
- **A click on a file in a note opens it in the app** (#315). A file chip, an embedded image, a
  PDF's **Open** or a link to a file in a sentence opens the file's page in FluffMind;
  `Alt`-click opens it in the right pane, `Ctrl`/`⌘`-click (or a middle-click) opens the file
  itself in a new tab.
- **Open an image or PDF in the right pane next to a note** (#311): `Alt`-click its row in the
  tree, **Open to the right** in its menu, or `Alt`-click it in the note. The pane follows the
  file when it is renamed or moved, and closes when it is deleted.
- **Tags written in a note's body** (`#tag`) now show with its frontmatter tags in the sidebar,
  the command palette, the tag view, the linked-notes rail and the graph (#307).
- **A welcome banner on a new vault** (PRD-044 decision 9; #298). A fresh install's empty vault
  `notes` now says where its notes live (the folder path), with "Rename" (Settings → Vault) and
  "Add vault". Shown to the solo owner and team admins; dismissed for good in that browser.
- **Attachments of a server's vault can be uploaded, renamed, moved and deleted** from your
  computer's app (ADR-026 § 8; #300), as on a local vault: paste, drop, Attach file, `/image`,
  `/media`, the file rows' menu and drag, the media page. The upload is streamed to the server
  (25 MB at most, ended after 30 s without a byte). It needs a server on this version or later
  (see Upgrade notes).
- **Wikilinks open from the Markdown source view**, in notes and boards (#297, #315):
  `⌘`/`Ctrl`-click a `[[link]]` or `![[embed]]` to open it, add `⇧` for a new tab, or
  `Alt`-click for the right pane; `⌘`/`Ctrl`+`Enter` (with the same extra keys) opens the link
  under the caret. A plain click still places the caret. A link to a missing note creates it
  (writers only); a link to a vault file opens the file's page, `⌘`/`Ctrl`+`⇧`-click the file
  itself.
- **The note picker in the Markdown source view** (#308). Typing `[[` opens it, as in the
  Rendered editor: pick a note or a vault file to write its link; `Esc` keeps the `[[`.

### Fixed

- **Creating a note whose file exists but cannot be read no longer opens a "not found" page**
  (PRD-049 D16; #296). A link click, the palette's Create, today's note or the missing-note
  page's Create onto a file whose frontmatter does not parse now shows "`<path>` exists but
  cannot be read: fix its frontmatter" and leaves the file untouched.
- **A changed property keeps how it was written** (#299). Editing a property (or inserting a
  template that changes it) keeps the comment after it (`status: final # review Friday`), keeps
  a list written as `[a, b]` on one line, and keeps a `- item` list at its own indentation.
- **Links to a heading or a block point at their note** (#301). `[[note#Heading]]` and
  `[[note#^block]]` now count as links to `note` in its backlinks, the graph and the note's
  links, and a click opens `note` (at its top) instead of creating a note named `note#Heading`.
- **Markdown mode shows and saves the frontmatter as written**, in notes and boards (PRD-049
  D17; #302, #310). Comments, quotes and list styles appear byte for byte, and what you type
  there is saved as typed. A frontmatter that does not read as properties is not saved: the
  editor says why and keeps your text. With a remote server on an older version, Markdown mode
  saves the properties as before.
- Saving a note (Markdown mode, Rendered, boards, agents) no longer removes a UTF-8 byte order
  mark at the start of the file, and never adds one (#309).
- On a narrow screen (under 768 px), **Open to the right** and `Alt`-click open the note or file
  in place instead of doing nothing (#314).
- A code block's text no longer shifts while you type its 2nd or 10th line; its line numbers
  catch up when you leave it (#292).

### Development

- Timing tests measure CPU time, so a busy machine no longer fails them (#305).
- An end-to-end test that only runs against the binary skips the other targets with
  `test.skip(test.info().project.name !== 'app' || !bin, '…')`, documented in `AGENTS.md`.

## [2.0.0-beta.6] - 2026-12-13

Templates, a Markdown source view with syntax highlighting, and files that live next to their
notes and show in the tree.

### Upgrade notes

- **New uploads go next to the note**, into the `attachments/` folder of the note's folder,
  instead of the vault's root `attachments/` folder. Files added earlier stay where they are:
  nothing is moved for you.

### Added

- **Templates** (PRD-049). Every `.md` file in a vault's templates folder is a template:
  `templates/` by default (inside the first content root when the vault has some); the vault
  owner changes it in Settings → Vault, or with `templates = "…"` in the vault's entry of
  `fluffmind.toml` (#261, #262). Guide: [Templates](./apps/docs/guide/templates.md).
  - **New note from template…** in a folder's menu, and **From template…** under the `+` next
    to "Notes": FluffMind creates `untitled.md` (then `untitled-2.md`, …) with the template's
    text and opens it. Obsidian (`{{title}}`, `{{date}}`, `{{date:FORMAT}}`, `{{time}}`) and
    Foam (`$FOAM_TITLE`, `$FOAM_DATE_*`, tabstops) variables are filled in (#278, #280).
  - **`/template`** in a note (also `/snippet`, `/insert`): the template's text lands under the
    cursor and its properties merge into the note's (new keys added, the template's value wins
    on a clash but the note keeps its `title`, lists united; the note's other properties stay as
    written). The "Template inserted" message has **Undo** (#286). A note without a title takes
    the template's; a note with one skips the template's `# ` title heading (#289).
  - Works on a remote server's vault you can write to. API: `PUT
    /api/vaults/{vault}/templates`, `GET /api/vaults/{vault}/templates/files[/{path}]`, and
    `/api/vaults` gives each vault's `templates` folder.
- **Markdown mode is a source view** (#279, #287). Rendered | Markdown (or `⌘⇧M` /
  `Ctrl+Shift+M`) now shows the whole file in a code editor that fills the pane: highlighted
  Markdown, frontmatter, wikilinks, embeds, tags, callouts and code fences in their language,
  line numbers on a wide screen, long lines wrapped. The frontmatter folds; `⌘F` / `Ctrl+F`
  searches the file. Boards have the same Markdown mode. Guide:
  [Writing notes](./apps/docs/guide/writing.md#markdown-mode).
- **Highlighted code blocks in Rendered mode** (#288). A fenced code block shows with the same
  syntax colours as the source view while the cursor is elsewhere.
- **Files in the tree** (#268). Images and PDFs show in the sidebar with the notes of their
  folder. Their menu (`⋯`, right-click, long press) has **Open**, **Copy link** (the Markdown
  link, never the address), and for writers **Move to…**, **Rename…** (the extension stays) and
  **Delete…**; drag a file onto a folder to move it. Notes that link a moved file are rewritten,
  as for a note move (#251). The `attachments/` folders and the templates folder are hidden
  from the tree; **Show special folders** (Settings → Vault, off by default) shows them. Every
  other folder always shows, even empty.
- **Open a file in the app** (#290). Clicking a file in the tree opens it in place of the note:
  its name, size and folder, its actions, then the image (fit to the page, click for its actual
  size) or the PDF. It has its own address (`/v/<vault>/f/<path>`) for sharing and the Back
  button. Ctrl-click (⌘-click) or a middle-click opens the file itself in a new tab.
- **Drop files like on an email** (#263). A dropped or pasted file goes to the `attachments/`
  folder next to the note. A PDF or any other file that is not an image shows as a **file
  chip**: its icon, name and size, which opens it; `[[spec.pdf]]` alone on a line does too.
- **Embed or link a file** (#285). An image, a PDF or a file chip has a `⋯` and a right-click
  menu: **Edit**, **Show as embed** / **Show as link** (only the line's leading `!` changes),
  **Open**, **Delete file**; `⌘/` lists the same switch as **Embed** / **Link**. A chip's
  **Edit** changes its link text and path. New slash commands: `/image` (upload, images only),
  `/media` (was "Image or file") and `/embed` (pick a file already in the vault, or embed the
  file link on the line). Guide: [Images and PDFs](./apps/docs/guide/attachments.md#embed-or-link).
- **Drag and drop in the file tree** (PRD-047, #236). On a computer, drag a note or folder row
  onto a folder row, the "Notes" header or the "Vault root" zone under the tree: it moves like
  Move to… (links follow). The place that takes it lights up; its own row, its folder and a
  folder inside it do not. Touch and the keyboard keep the row menu. Guide:
  [Organise notes and folders](./apps/docs/guide/organise-notes.md).
- **New note or folder at the vault root** (#266, #267). The `+` next to "Notes" opens a menu:
  **New note**, **New folder**, **From template…**.
- API: `POST /api/attachments` takes `&folder=` to upload into that folder's `attachments/`,
  and `PATCH /api/attachments/{path}` `{ newPath }` moves or renames a file and rewrites the
  links to it (#251).

### Changed

- **Long names in the tree** fade out at the edge instead of pushing the row's `⋯` button out of
  reach; the full name shows on hover (#250).
- An image shows as the image only; its URL and alt text fields appear when you click it or
  reach it with the keyboard (#248).
- Messages with an action (such as **Undo**) stay 10 seconds, pause while hovered or focused,
  and `F8` moves the focus to their action (#286).
- The slash menu no longer offers the empty URL image block: type `![](https://…)` for a web
  image, or use `/image` / `/embed` (#285).

### Fixed

- A file dropped outside a note's text (the sidebar, the top bar) no longer makes the browser
  leave the app to open it (#248).
- Wikilink chips show Markdown in their alias, and work on a callout's first line (#263).
- New note never opens a name the server already holds but the app cannot list; it picks the
  next free one (#289).
- A templates folder the server cannot read is skipped instead of failing the whole list, and a
  braced Foam variable inside a tabstop default is filled in (#280).

### Development

- Running the Playwright browser tests on a NixOS dev host is documented in `AGENTS.md` (#284).
- Local secrets are kept in encrypted dotenvx profiles (#238).

## [2.0.0-beta.5] - 2026-12-09

Reorganise a vault from the tree: move and rename notes and folders, and every link to them
follows.

### Upgrade notes

- **Rolling back to 2.0.0-beta.3 or earlier still needs every app signed out first**
  (Settings → Security, or `DELETE /api/devices/{id}` / `DELETE /api/sessions/{id}`): those
  binaries do not know session kinds and would accept a device credential as a session cookie,
  on every route. Or restore the `/data` backup taken before the upgrade
  ([RELEASING.md](./RELEASING.md#roll-back)). See the 2.0.0-beta.4 notes.
- **A move or rename now edits the notes that link to what moved** (their body and their
  properties). On a Git or GitHub vault the next snapshot commits those edits with the move.
- A move a crash interrupted is finished at the next start of this version. Roll back after a
  clean stop: an earlier binary leaves such a move half done (the item moved, links not yet
  rewritten).

### Added

- **Move and rename from the tree** (PRD-047). Right-click a note or folder row, use its `⋯`
  button or a long press (touch) for **Move to…** (the command palette lists "Vault root", then
  the folders), **Rename…** (the name only), **New note here**, **New folder here** and
  **Delete…** (a folder says how many notes and files go with it). Every action works from the
  keyboard. Open tabs, the split view and the address follow the moved items in every window; a
  clean editor on a rewritten note reloads, one with unsaved edits keeps them and shows the
  conflict on save. A toast says where the item went and how many links were updated, and names
  the notes left as they were. Readers see no writing action. On a vault of a remote server,
  Move to… and Rename… show only while the server is online and runs this version or later.
- **Links follow a move or rename** (ADR-028). Every link to what moved is rewritten,
  vault-wide: wikilinks (with `|alias`, `#heading`, `#^block`, `![[embeds]]`), Markdown links
  and images, reference definitions, and links or relative paths held in note properties
  (patched in place, in the value's own quoting style); the relative links inside a moved note
  follow too. A bare `[[name]]` stays while it still finds a single note, else it becomes a
  path. Only the link targets change, every other byte stays (the link's form, `.md`, `<angle>`
  or percent-encoding, `#fragment`, titles); it is all or nothing and survives a crash. A note it
  cannot rewrite safely (not UTF-8, unreadable properties, a style it cannot patch, changed on
  disk meanwhile, …) is left as it was and named with its reason. API: a move's answer adds
  `links: { notes, links, skipped: [{ id, reason }] }`, `/health` adds `relink: true`,
  `/api/vaults` adds each vault's `roots` (content roots; the first one is Move to…'s "Vault
  root") and a remote vault's `server.relink`.

### Changed

- **Moves and renames are guarded** (ADR-028, card M1a). Moving or renaming a note or folder
  refuses hidden names (`.git/…`, `.foam`), symlinks, a folder into itself, a taken name
  (also a case variant on macOS and Windows, where a case-only rename now works) and a folder
  of more than 5 000 entries, each with a `reason` in the answer. A move never replaces a file,
  not even one another program creates at that moment, nor one whose name differs only in its
  Unicode form (`café` typed two ways on macOS). A save from an editor still open on a moved or
  deleted note is refused (`409 gone`) instead of creating the note again. Deleting a folder
  with its content refuses one holding files FluffMind does not show (`409 unknown-files`);
  `.DS_Store`, `Thumbs.db` and `desktop.ini` go with it. Event streams get a `moved` event.

## [2.0.0-beta.4] - 2026-12-09

The app opens in its own window on macOS and Windows, reaches the vaults of other FluffMind
servers, and puts images and PDFs in notes. Several editor data-loss bugs are fixed: read the
upgrade notes before you roll back.

### Upgrade notes

- **Before rolling back to an earlier binary, sign out every app** (Settings → Security, or
  `DELETE /api/devices/{id}` / `DELETE /api/sessions/{id}`): an older binary does not know
  session kinds, so it would accept a device credential as a session cookie, on every route.
  Or restore the `/data` backup taken before the upgrade ([RELEASING.md](./RELEASING.md#roll-back)).
- Once you add a remote server, a copy or backup of your data dir (`fluffmind.db`) opens it
  until you sign that device out on the server (Settings → Security). Keep such backups as
  private as the server's password.

### Added

- **The app opens in its own window on macOS and Windows** (ADR-027). `fluffmind` with no
  command (a double-click, or the new `Fluffmind.app` in the macOS archives) shows the app in a
  native window on the system WebView (WebKit, WebView2) instead of the browser; closing it
  saves the open notes, then stops Fluffmind; an edit that cannot be saved (a failed save, a
  file changed elsewhere, a board with broken YAML) asks "Close anyway" or "Stay" first. With a
  `fluffmind` already running (a Homebrew service, say) it opens a window on that one and
  closing it leaves the server running. Links to other sites, mail links,
  new windows and downloads open in the default browser; nothing else leaves the app.
  `--browser` keeps the browser. Linux keeps the browser: its binary is static and the image
  builds without the window.
- **Remote servers** (ADR-025). On your computer (a solo `fluffmind` on loopback, not with
  `FLUFFMIND_ALLOW_OPEN=1` or behind an SSO proxy), **Settings → Servers** adds another
  FluffMind server by its address and its own password or PIN (email too for a team server),
  then renames, signs in again to and removes it. Its vaults show in the vault switcher and the
  command palette under the server's name, after "This computer", and you read and write them
  live (notes, boards, pins, search, live updates; images and PDFs open read-only) through your
  computer's `fluffmind`, which signs in once as a device and relays the calls. A server that
  drops shows its vaults "offline"; an edit in progress stays in the editor ("Offline — not
  saved") and saves by itself once the server is back, or meets the usual "changed on disk"
  conflict. HTTPS only, except `http://` to a loopback IP (an SSH tunnel); a certificate your
  OS does not trust, a redirect or a sign-in proxy in front, a server without a lock or with
  another API version are refused with a reason. The password is never stored: the server's
  device credential is, in `fluffmind.db`, in plain (see Upgrade notes). API: `/api/remotes`,
  vault ids `<server>~<vault>`. User guide: Connect to a remote server.
- **Images and PDFs in notes** (attachments, ADR-026). Paste a screenshot, drop files on a
  note, use **Attach file** (top bar; the `⋯` menu on a phone) or `/file`: the file goes to the
  vault's `attachments/` folder (inside the first content root when the vault has some) under a
  safe name that never replaces another file, and the note gets `![](../attachments/photo.png)`,
  relative to the note so it also shows on GitHub. Images show in the page, also Obsidian's
  `![[photo.png]]` from any folder; PDFs show in the browser's viewer (a file card with **Open**
  on a phone); `[[spec.pdf]]` and Markdown links open the file; `[[` suggests files. Writers can
  delete a file (its lines stay, "File not found"). png, jpg, gif, webp, avif, svg and pdf only,
  25 MB per file, checked by content. Files are stored byte for byte: **photos keep their
  metadata, such as the GPS location**. On a Git or GitHub vault the next snapshot commits the
  file as it is (no Git LFS) and a deleted file stays in the history. A vault of a remote server
  shows and opens its files but cannot upload or delete them yet. API: `GET /api/attachments`,
  `GET|HEAD|DELETE /api/attachments/{path}`, `POST /api/attachments?name=` (raw
  `application/octet-stream` body, the only non-JSON write). Files are served only to who can
  read the vault, never through a symlink or from a hidden folder, with headers that keep the
  browser from running one as a page (an SVG opened directly runs no script). User guide:
  Images and PDFs.
- **Editable callouts.** Obsidian callouts (`> [!note] Title`, foldable `+` / `-`) show with
  the icon and colour of their type in blocks mode, and are edited there: title, type, fold
  marker, and everything inside (text, lists, to-dos, code, nested quotes and callouts) like the
  rest of the note. Insert one with `/callout` or by typing `> [!note]` then Enter. A quote with
  a list, code or a nested quote is editable too (it was read-only since the lossless save).
  Saving still rewrites only the lines you changed. A callout holding a list, code or a table
  cannot be turned into another block (that dropped them); a list with a quote or callout in
  one of its items shows as written, read-only (an edit of the list moved the quote out of it).
  User guide: Getting started → Callouts.
- **Start at login with Homebrew:** `brew services start fluffmind` serves Fluffmind on
  http://127.0.0.1:8788 now and at every login (`fluffmind serve`: no browser opens), with your
  usual data dir and vaults; it restarts after a crash, and `brew services stop fluffmind`
  ends it. Logs: `$(brew --prefix)/var/log/fluffmind.log`. `fluffmind` then just opens the
  running one.
- **Device sign-in** (RS1): `POST /login` with a `device` name answers a bearer credential
  (`fm_device_…`) instead of a cookie, through the same limiters and lockouts. It opens only
  the UI vault routes, your pins, `/api/vaults`, `/api/session` and `/logout` (403 everywhere
  else, admins included); it ends after 90 days without use, and 1 year after sign-in at most.
  Every sign-out path ends it and its open live updates. The FluffMind app on another computer
  uses it to reach this server (remote servers, above).
- **Signed-in apps.** Team members see them in Settings → Security → Your sessions ("App on
  …") and sign them out there; a locked solo server lists them in Settings → Security and signs
  one out without changing the lock (`GET|DELETE /api/devices`).

### Changed

- `GET /health` adds `api` (the version of the routes a signed-in app uses, `1`) and `signIn`
  (`pin`, `password`, `email-password` or `none`): another computer's app learns whether and
  how it can sign in.
- **One rule for a note's title**, everywhere it shows (tree, tabs, search, backlinks, graph,
  page header, MCP and the agent CLI): the frontmatter `title` (a non-empty text, number or
  date, as written), else a `# Title` heading on the first non-blank line, else the file name.
  Before, the first heading anywhere in the note named it (a `## Section` halfway down, an
  underlined heading), else its full path (`projects/plan`). Existing vaults switch on the next
  start or file change: titles are not stored. A board follows the same rule (its `##` columns
  never name it). The editor no longer adds a `# …` heading to a note that had none when you
  edit it. See the guide, "How a note's title is chosen".

### Fixed

- **Data loss: saving a note in the editor rewrote parts you never touched.** An HTML comment,
  HTML (`<details>`, `<div>`, `<kbd>`), a link definition (`[r]: https://…`) or a footnote
  became `[unsupported:html]` / `[unsupported:definition]` on any save, which also broke
  reference links (`[text][r]`); and every save rewrote the properties from their JSON
  (YAML comments dropped, `title: 1e3` → `1000`, `2024-01-02` → an ISO timestamp, quotes
  changed). Now a save writes back every block you did not edit as it was in the file (with
  its blank lines and CRLF line endings), shows what the editor does not handle as a read-only
  block, and rewrites only the lines of the properties you changed. Notes saved before this
  fix keep what they lost: restore them from Git or a backup.
- **Data loss: editing a quote dropped the list, code or nested quote inside it.** Such a
  quote is now a read-only block in the editor (edit it in Markdown mode); a quote of plain
  paragraphs stays editable, and inline HTML split over its lines no longer turns into a
  nested quote when you edit it. Comments indented under a property stay when you change it.
- **Data loss: the first save after opening a note overwrote a change made on disk
  meanwhile** (a sync, another window). It now fails like every later save does: the editor
  keeps your text, shows that the file changed, and writes nothing. When the server cannot
  keep a note's properties as written (an anchor or alias, a flow mapping), it says so in its
  log with the note's id.
- **Data loss: a board's first save overwrote a change made on disk meanwhile** (a card
  added from another window or by an agent, then a card dragged here). It now fails with the
  "file changed" message, like a note.
- **Leaving a note or a board with unsaved edits asks first.** After a refused save (the
  file changed on disk, a YAML error) or while an edit is still waiting to be saved, opening
  another note saves what it can (waiting 5 seconds at most) and then asks before dropping the
  rest, and reloading or closing the tab asks the browser. Before, the edit was dropped
  silently.

## [2.0.0-beta.3] - 2026-12-08

Fluffmind on a laptop feels like an app: install it with Homebrew, run `fluffmind` and the
browser opens on it, and install the UI as a window of its own.

### Added

- **Homebrew tap** in this repository: `brew tap chatondearu/fluffmind
  https://github.com/chatondearu/fluffmind && brew install fluffmind` installs the released
  binary on macOS (Apple silicon, Intel) and Linux x86-64. Homebrew downloads with `curl`, so
  macOS Gatekeeper does not block the unsigned binary. `scripts/bump-formula.sh <version>`
  points the formula at a new release (`RELEASING.md` step 5).
- **Desktop light mode.** `fluffmind` with no command (or a double-click) serves on
  `127.0.0.1:8788` with the default vault, prints its address, vaults and "Press Ctrl+C to
  stop", and opens your default browser on it. Run again while it runs, it opens the browser
  on the running one and exits. It never opens a browser off loopback, in a container (the
  image sets `FLUFFMIND_NO_OPEN=1`), without a graphical session, or with `--no-open` /
  `FLUFFMIND_NO_OPEN=1`; `fluffmind serve` is unchanged (`--open` to opt in). Before, a run
  with no command printed the usage and exited with an error.
- **Install as an app.** The UI has a web manifest and icons: Chrome and Edge offer "Install",
  Safari on macOS "Add to Dock", for a window of its own with a Dock or taskbar icon. No
  service worker: nothing is cached offline.

### Changed

- `GET /health` answers `{ "ok": true, "app": "fluffmind" }` (was `{ "ok": true }`), so a
  second run can tell a running fluffmind from another program on the port.

### Security

- A locked instance now serves the web manifest and its three icons without a session, like
  `/health`: a browser fetches them without the session cookie when it installs the app. They
  are static build files with no data; every other file still needs a session.

## [2.0.0-beta.2] - 2026-12-08

A security fix for GitHub vaults, and the first pre-release with downloadable binaries.

### Security

- **GitHub vaults: a tree bomb no longer exhausts memory.** The checkout-size check read the
  whole `git ls-tree` listing before counting it, so a few KB of nested trees pushed to a
  tracked branch (millions of paths) could take gigabytes and crash the server on a clone or
  an update. The listing is now counted as git writes it, and git is stopped at the first entry
  over the 200,000-file or 2 GiB cap (or a path over 4,096 bytes); the vault is left untouched.
  Every other git answer is capped at 64 MiB.
- A new vault id that differs from an existing one only by case (`Notes` / `notes`) is
  refused: on a case-insensitive filesystem both would share one deploy key folder.

### Fixed

- Release workflow with immutable releases: the GitHub Release is created as a draft, gets
  its binaries and `SHA256SUMS`, then is published. **`v2.0.0-beta.1` shipped only the GHCR
  image** (`ghcr.io/chatondearu/fluffmind:2.0.0-beta.1`): it was published before its
  binaries were attached, and an immutable release cannot take them afterwards. Download
  the binaries from this release.

## [2.0.0-beta.1] - 2026-12-08

The first release of Fluffmind 2. Version 1 (never tagged) was a Node app: a Nuxt server,
Postgres, Better Auth and a sync daemon. Version 2 is **one Rust program, `fluffmind`**, with
the web UI embedded: one file on a laptop, one container on a server, no Node, Postgres or Git
needed to run it ([ADR-021](./foam/decisions/ADR-021-rust-core-single-binary.md),
[PRD-043](./foam/prd/PRD-043-rust-core.md), [PLAN-043](./foam/plans/PLAN-043-rust-core.md)). The UI was
redesigned at the same time ([PRD-044](./foam/prd/PRD-044-ui-redesign.md)). This is a beta: try it
on a copy of your notes first, and report issues on GitHub.

### Added

- **One binary** (`fluffmind serve`): vault file API with path guards and atomic writes (R1,
  #165); markdown parser and index with v1's front-matter rules, wikilinks, `content_roots` and
  a file watcher (R2a, #167); backlinks, link graph, search and a server-sent event stream
  (R2b, #170); vaults listed in `<data dir>/fluffmind.toml`, several per instance.
- **Optional Git snapshots** per vault: `git = "commit"` or `"sync"`, debounced, using the
  host's `git`; a save never waits on Git and the binary never runs `git init` by itself
  (R3, #173).
- **Embedded web UI** served by the binary, with the UI's `/api/*` routes (R4a, #175).
- **Solo lock**: `fluffmind set-pin` (6+ digits, loopback only) or `set-password` (8+
  characters), argon2id hashes, sessions in SQLite (`fluffmind.db`), login rate limits and
  lockouts (R4b, #176).
- **Team mode** (`[auth] mode = "users"`): accounts, teams, per-vault `read` / `write` /
  `owner` grants, single-use invitation links, admin vault management without a restart
  (R5a, #178).
- **Forward auth** behind an SSO proxy: `[forward_auth]` trusts an identity header from listed
  proxy addresses only (R5b, #179).
- **Per-user pinned notes** (R5c, #181).
- **MCP and the agent API** in the binary: MCP over HTTP at `/api/mcp` and over stdio
  (`fluffmind mcp --vault …`), the agent REST API at `/api/agent/*` (the 7 v1 tools, same
  names and schemas), per-vault agent tokens (`fm_agent_…`, `read` / `write`) managed with
  `fluffmind token create|list|revoke` or in Settings → Agents (R6, #183).
- **`fluffmind migrate-from-v1`**: reads a v1 `pg_dump` and the v1 note folders, writes vault
  entries, accounts (each with a set-password link), teams and grants; `--dry-run` prints
  the exact plan; never deletes a file (R7, #185).
- **Default vault**: the first `serve` with no vault creates vault `notes`
  (`~/Documents/FluffMind/notes` on a laptop, `/vaults/notes` in the image;
  `FLUFFMIND_DEFAULT_VAULT` picks another folder or turns it off) (#194).
- **Release artifacts**: one archive per OS (`darwin-arm64`, `darwin-x64`, `linux-x64` static
  musl, `win-x64`) with `SHA256SUMS`, and the container image
  `ghcr.io/chatondearu/fluffmind`, each smoke-tested before publishing (#187, this release).
- **Redesigned UI** (UI-0 … UI-9), checked against the clickable prototype by a Playwright
  parity suite (#177, #186):
  - design tokens (Notion-derived), Inter, Lucide icons, English and French strings (UI-1,
    #182) and restyled components: menu, toast, segmented control (UI-2, #184);
  - app shell: vault switcher, file tree, tabs, split view, mobile drawer with primary
    controls at the bottom (UI-3, #188);
  - command palette, quick switcher, `[[` link picker and tag view (UI-4, #189);
  - note page: live preview, properties, Rendered / Markdown switch and side rail (UI-5,
    #190);
  - graph view: filters, colour by, zoom, keyboard list (UI-6, #191);
  - boards: restyled, autosaved, Board / Markdown switch (UI-7, #192);
  - lock page, sign-in and first-vault onboarding (UI-8, #193);
  - settings: vault, agents, security (lock, sessions, password) and team (members,
    invitations) (UI-9, #195).

### Changed

- **Deployment**: one container (`Dockerfile`: SPA build → static musl binary → Alpine with
  `git`, about 39 MB), two volumes: `/data` (`fluffmind.toml`, `fluffmind.db`) and `/vaults`
  (the notes; a vault may not sit inside the data dir) (R8, #187).
- **Laptop**: one file per OS instead of the portable Node bundle and its launcher scripts;
  no sync daemon (#162, #187).
- An instance with no lock listens on loopback only: binding a public address needs a
  password, accounts, forward auth, `FLUFFMIND_CORE_TOKEN`, or `FLUFFMIND_ALLOW_OPEN=1`
  (#162, carried into the binary in R4a).

### Removed

- The Node server (Nuxt/Nitro API, MCP, vault engine), Postgres and its migrations, Better
  Auth and GitHub sign-in, the `packages/db` and `packages/integrations` packages, the
  portable Node launchers, and the sync daemon and iroh relay from the image and the
  releases (`crates/fluffmind-daemon` stays in the repository, frozen) (R8, #187).
- v1 environment variables: `AUTH_DISABLED`, `BETTER_AUTH_*`, `GITHUB_*`, `DATABASE_URL`,
  `WORKSPACES_ROOT`, `VAULT_READONLY`, `SYNC_MODE`, `FLUFFMIND_DAEMON_*` and the rest. The
  whole list of v2 variables is `.env.example`: `FLUFFMIND_ADMIN_PASSWORD`,
  `FLUFFMIND_ADMIN_EMAIL`, `FLUFFMIND_DATA_DIR`, `FLUFFMIND_DEFAULT_VAULT`,
  `FLUFFMIND_CORE_TOKEN`, `FLUFFMIND_ALLOW_OPEN`.
- v1 MCP tokens (`fm_mcp_…`): re-issue them as agent tokens.

### Fixed

- The UI never calls a vault the session cannot see (404s on Coolify) (#196).

### Security

- Front matter is never evaluated as JavaScript: `---js` / `---javascript` front matter
  (gray-matter's `eval` engine) is refused in the board parser, which runs in the browser.
  The Rust parser only reads data YAML (#168).
- No open instance by default (`AUTH_DISABLED=true` no longer starts a public instance) and
  no nested Git repository: Fluffmind never runs `git init` inside another work tree, and a
  failed Git probe skips Git instead of guessing (S0, #162, #164).
- Login limits (per account, per client, global), `HttpOnly; SameSite=Strict` session cookie
  (`Secure` off loopback), JSON-only writes (CSRF), a `0700` data dir and `0600` config and
  database files (#175, #176, #178).

### Breaking changes and upgrade notes

- **There is no in-place upgrade from v1.** Dump the v1 database, deploy v2, then run
  `fluffmind migrate-from-v1` (dry run first): Self-hosting
  [§ From v1](./apps/docs/guide/self-hosting.md#from-v1), and for Coolify
  [§ Coolify from v1](./apps/docs/guide/self-hosting.md#coolify-from-v1), including how to roll back.
- **Compose**: one `fluffmind` service and the volumes `/data` and `/vaults`; no `postgres`
  or `sync` service. A Coolify resource that ran v1 uses `docker-compose.coolify-from-v1.yml`,
  which mounts the v1 note volumes under `/vaults`.
- **Auth**: Better Auth sessions and GitHub sign-in are gone. Migrated accounts get a
  set-password link; the first admin comes from `FLUFFMIND_ADMIN_EMAIL` and
  `FLUFFMIND_ADMIN_PASSWORD`.
- **macOS binaries are not signed** yet: the first run needs
  `xattr -d com.apple.quarantine fluffmind` (README § Laptop).

[Unreleased]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-rc.4...HEAD
[2.0.0-rc.4]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-rc.3...v2.0.0-rc.4
[2.0.0-rc.3]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-rc.2...v2.0.0-rc.3
[2.0.0-rc.2]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-rc.1...v2.0.0-rc.2
[2.0.0-rc.1]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.9...v2.0.0-rc.1
[2.0.0-beta.9]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.8...v2.0.0-beta.9
[2.0.0-beta.8]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.7...v2.0.0-beta.8
[2.0.0-beta.7]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.6...v2.0.0-beta.7
[2.0.0-beta.6]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.5...v2.0.0-beta.6
[2.0.0-beta.5]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.4...v2.0.0-beta.5
[2.0.0-beta.4]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.3...v2.0.0-beta.4
[2.0.0-beta.3]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.2...v2.0.0-beta.3
[2.0.0-beta.2]: https://github.com/chatondearu/fluffmind/compare/v2.0.0-beta.1...v2.0.0-beta.2
[2.0.0-beta.1]: https://github.com/chatondearu/fluffmind/releases/tag/v2.0.0-beta.1
