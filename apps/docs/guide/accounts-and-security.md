# Locks, accounts and security

FluffMind has two ways of being used:

- **Solo** (your computer): no account. Optionally a **lock**, a PIN or a password.
- **Team** (a server): each person has an account, and each vault has its own access list.

An instance with no lock only answers your own computer (`127.0.0.1`).

## Lock your own computer

In **Settings → Security** (**Set a PIN** or **Set a password**), or in a terminal:

```sh
fluffmind set-pin        # 6 digits or more
fluffmind set-password   # 8 characters or more
```

After the terminal command, restart FluffMind. A PIN only works when FluffMind listens on your own
computer; a server needs a password. **Lock now** (palette or Settings → Security) locks at once.

**Forgot it?** Run `fluffmind set-password` or `set-pin` again on the machine: it needs no old
secret and ends every open session. Removing a lock is done on the machine too, by deleting the
lock from the `[auth]` table of `fluffmind.toml`.

After 5 wrong attempts you wait 30 seconds, doubling up to an hour.

## Team mode

A first start with `FLUFFMIND_ADMIN_EMAIL` and `FLUFFMIND_ADMIN_PASSWORD` set switches the
instance to accounts and creates the first administrator ([Self-hosting](./self-hosting)).

**Invite people.** An administrator uses **Settings → Team** (or `⌘K` → **Invite people…**) to make an invitation
**link**: single use, valid 24 hours or 7 days, optionally placing the person in a team and giving
access to a vault. FluffMind sends no email: copy the link and send it yourself.

**Access per vault.** Give a person or a team one role:

| Role | Can |
| ---- | --- |
| `read` | browse and search |
| `write` | also create and edit notes and folders |
| `owner` | also manage who has access, agent tokens, sync targets, history retention and the templates folder |

Administrators own every vault. When someone has a role through several teams, the highest wins.
The vault's name, folder, content roots and Git snapshots are changed by administrators.

**Manage people** (administrators, Settings → Team): disable a user, copy a one-time reset
password link, sign someone out everywhere. A lost link can also be printed on the server:

```sh
fluffmind password-link --user sam@example.com --url https://notes.example.com
```

**Your account** (Settings → Security and Account): change your password, see and end your
sessions, and set the name and email used on your Git commits.

## Behind a single sign-on proxy

See [Behind an SSO proxy](./self-hosting#behind-an-sso-proxy).

## Good to know

- Serve anything beyond your own computer over **HTTPS**.
- The data folder (`~/.fluffmind`, `/data` in the container) holds password hashes, sessions and
  token hashes, and, if you added [remote servers](./remote-servers#the-data-dir-now-holds-credentials),
  their sign-in **in plain text**. Protect its backups.
- Agent access is off for every vault until its owner turns it on ([Agents](./agents)).
