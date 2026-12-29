# Connect to a remote server

The app on your computer can show the vaults of FluffMind servers in its vault switcher, next to
its own, read and written live. The browser only talks to your local `fluffmind`, which signs in
to each server and relays the calls.

It works on a solo instance on loopback (`fluffmind`, or `serve` on `127.0.0.1`), not on a team,
network-bound, `FLUFFMIND_ALLOW_OPEN=1` or `[forward_auth]` instance.

## Add a server

**Settings → Servers → Add server**, then the address (`https://notes.example.org`) and your
password or PIN there (plus email on a team server).

The password goes once to the server's `/login` and is **never stored**. The server returns a
**device credential**, a session named "FluffMind app on &lt;your computer&gt;" that ends after 90 days
unused and at most one year after sign-in. A wrong password shows the server's answer (attempts
left, or a countdown).

| Server | Supported |
| ------ | --------- |
| Team | yes, email + password; your grants apply |
| Solo with a password | yes |
| Solo with a PIN | only through an SSH tunnel |
| Open (no lock) | no: set a password first |
| Behind an SSO proxy | no |

A server on another API version shows "needs update".

## HTTPS and certificates

- Use `https://…`. The only `http://` accepted is a literal loopback IP (an SSH tunnel);
  `localhost` is refused.
- Certificates are checked against your system trust store: install a private CA there. There is
  no "accept anyway". Redirects are never followed.

## A PIN server through an SSH tunnel

```sh
ssh -N -L 18788:127.0.0.1:8788 you@server.example.org
```

Then add `http://127.0.0.1:18788`. Keep the tunnel open while you use it.

## Offline, signed out, conflicts

- **Offline** vaults are listed (names only, never their notes); others keep working. Create,
  rename, move and delete are refused: nothing changes.
- **An edit in progress never disappears** while the page stays open: the note says "Offline — not
  saved" and saves by itself once the server is back. There is no local copy: reload or close
  drops it (the browser asks first).
- If someone changed the note meanwhile, you get the usual "changed on disk" conflict: nothing is
  overwritten; copy your text and reload. A save that timed out (30 s) may have landed, and the
  retry then conflicts with your own text.
- **Signed out**: the note says so and never retries. **Sign in again** opens Settings → Servers
  in another tab (your web browser, from the desktop window); then **Try again**.

## Sign a laptop out

On the server: **Team:** Settings → Security → Your sessions (admins: Settings → Team signs out a
member; a password change or "Sign out everywhere" also ends it). **Solo:** Settings → Security →
Devices; changing the PIN or password ends all devices.

## The data dir now holds credentials

Your computer's `fluffmind.db` (`0600`) keeps each server's device credential **in plain text**.
A copy or backup of the data dir opens those servers until you sign the device out there: protect
backups like a password, or sign out when one leaves your hands.

## Agents on a server's vault {#agents-on-a-servers-vault}

Local coding agents can use a server's vault through this app, with its sign-in: no second
secret, and signing the laptop out stops them.

1. On the server, the vault's owner turns agent access on (Settings → Agents).
2. Locally, Settings → Agents → **Allow agents on _vault_ (_server_)**; on a desktop this also
   connects the CLI ([Agent access](/guide/agents#settings-agents)).
3. Use the local id `<server>~<vault>`: `fluffmind note read foam/board/x --vault dedibox~docs`.

Only the agent API is relayed, never MCP. Agents act as you, never above your role and never
above `write`. A `read` token created here is enforced by this app only (the server sees your
sign-in). Removing the server revokes these tokens here. Offline or signed out, a change waits in
the [CLI outbox](./agents#_5-when-fluffmind-is-unreachable). Access off on the server is
`403 agent-off`. A server with an older remote API (below 2) is never relayed to.

## Not available on a server's vault

- Vault settings (access, agents, GitHub, snapshots): use "Manage on &lt;server&gt;".
- Local MCP: give the client a token for the server's own `/api/mcp`.
- File uploads and changes on servers older than 2.0.0-beta.7
  ([Images and PDFs](./attachments#remote-servers)).
- Cross-server links: search and graph stay inside one vault.
