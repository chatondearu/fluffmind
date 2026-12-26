# Connect to a remote server

The app on your computer can show the vaults of one or more FluffMind servers in its vault
switcher, next to its own: "This computer", then one group per server. You read and write them
live, as if they were local. The browser only talks to the `fluffmind` running on your computer;
that binary signs in to each server and relays the calls (ADR-025).

It works on a solo instance bound to loopback (`fluffmind`, or `fluffmind serve` on
`127.0.0.1`), not on a team, network-bound or `FLUFFMIND_ALLOW_OPEN=1` instance, nor behind
`[forward_auth]`: there, **Settings → Servers** does not show.

## Add a server

1. **Settings → Servers → Add server**.
2. The server's address (`https://notes.example.org`) and your password or PIN there. A team
   server asks for your email too.
3. **Add**. Its vaults appear in the switcher under the server's name, with its status.

The password goes once from your browser to your computer's binary, and from there once to the
server's `/login`. It is never stored. The server answers a **device credential**: a session
named "FluffMind app on &lt;your computer&gt;", which ends after 90 days without use and at most
one year after the sign-in. A wrong password shows the server's answer in the form (attempts
left, or a countdown after too many).

## Which servers

| Server | Supported | Sign-in |
| ------ | --------- | ------- |
| Team (`[auth] mode = "users"`) | yes | email and password; your grants on that server apply (a `read` vault opens read-only) |
| Solo with a password | yes | the password |
| Solo with a PIN | through an SSH tunnel only | the PIN (a PIN server listens on loopback only) |
| Open (no lock) | no | set a password on it first |
| Behind an SSO proxy (`[forward_auth]`) | no | the proxy answers with its own sign-in page: the app says so |

The server must run a release with device sign-in (API version 1). Another version shows the
server as "needs update".

## HTTPS and certificates

- The address is `https://…`. The only `http://` address accepted is a literal loopback IP
  (`http://127.0.0.1:<port>`, `http://[::1]:<port>`): an SSH tunnel. `localhost` is refused.
- Certificates are checked against your operating system's trust store. A self-signed or
  private CA certificate works once you install it there; the app has no "accept anyway" switch.
- Redirects are never followed. A server that redirects (an SSO proxy, a wrong path) is refused
  with the name of the host it pointed to.

## A PIN server through an SSH tunnel

A server locked with a PIN listens on its own loopback only. Forward a local port to it, then
add the tunnel's address:

```sh
ssh -N -L 18788:127.0.0.1:8788 you@server.example.org
```

Add `http://127.0.0.1:18788` in Settings → Servers. Keep the tunnel open while you use its
vaults; without it they show "offline".

## Offline, signed out, conflicts

- **Offline.** A server that does not answer shows its vaults as "offline" (the switcher still
  lists them: the app remembers their names, never their notes). Your other vaults keep working.
- **An edit in progress never disappears.** If a save fails because the server dropped, the note
  (or board) keeps your text and says "Offline — not saved". It saves by itself once the server
  is back: the app checks when you come back to the window, every 30 seconds, and when live
  updates reconnect. There is no local copy: reloading or closing the page drops an unsaved edit,
  and the browser asks first.
- **Changed meanwhile.** The save names the version of the note you started from. If someone
  changed the note on the server in the meantime, you get the usual "changed on disk" conflict:
  nothing is overwritten. Copy your text, then reload the note.
- **Too slow to answer.** A save the server did not answer within 30 seconds counts as offline,
  but the server may have written it after all. The retry then answers that same conflict, against
  your own text: nothing is lost, the editor keeps it; reload the note to see what the server has.
- **Signed out.** If the server ended this device's session, the note says "Signed out of
  &lt;server&gt; — not saved" and never retries by itself. **Sign in again** opens Settings →
  Servers in another tab; after signing in, come back to the note (or press **Try again**). In the
  desktop app's own window, that tab opens in your web browser instead, which asks for this app's
  PIN or password first when it is locked.
- **Create, rename, move, delete** on an unreachable server are refused with that message:
  nothing changes, here or there.
- **Live updates** (another browser, an agent, another laptop) reconnect by themselves once the
  server is back.

## Sign a laptop out

On the server:

- **Team server**: Settings → Security → Your sessions, the row "App on FluffMind app on
  &lt;computer&gt;" → **Sign out**. An admin can sign every session of a member out from
  Settings → Team. A password change or "Sign out everywhere" ends it too.
- **Solo server**: Settings → Security → Devices → **Sign out**. Changing the password or PIN
  ends every device.

The laptop's next call to that server shows "signed out", open live updates included.

## The data dir now holds credentials

Your computer's `fluffmind.db` (in the data dir, `0600`) keeps each server's device credential
**in plain text**, because the binary must present it. Unlike the rest of that file (sessions
and tokens are stored hashed), a copy or backup of the data dir opens those servers until you
sign the device out there. Treat such backups like a password, or sign the device out when a
backup leaves your hands.

## Agents on a server's vault {#agents-on-a-servers-vault}

Coding agents on your computer can read and write a server's vault through this app, with the
sign-in it already holds: no second secret, and signing the laptop out of the server stops them.

1. On the server, its owner turns agent access on for the vault (its Settings → Agents).
2. On your computer, Settings → Agents lists the server's vaults under yours: turn **Allow agents
   on _vault_ (_server_)** on. On a desktop this also connects the `fluffmind` command line, as
   for a local vault ([Agent access](/guide/agents#settings-agents)).
3. Agents name the vault by its id here, `<server>~<vault>` (the id in its URL, `/v/<id>`):
   `fluffmind note read foam/board/x --vault dedibox~docs`.

The app relays their calls (the agent API only, never MCP) with its device credential. They act
as you on the server, never above your role there and never above `write`: a reader's agents can
read, not change. A `read` token you create here for such a vault is enforced by this app only:
the server sees this computer's sign-in and your role, not the token. The server tags their writes
as agent writes. Removing the server from Settings → Servers revokes its vaults' agent tokens here. When the server is offline or
the laptop is signed out of it, a change answers `502` (`offline`, `signed-out`): the command line
keeps it in its outbox and sends it later. Agent access off on the server is a `403 agent-off`. A
server older than this app's remote API version (2) shows as incompatible and is never relayed to:
update it.

## Not available on a server's vault

- Vault settings (access, agents, GitHub, snapshots): the vault's settings link to the server
  ("Manage on &lt;server&gt;").
- MCP on your computer sees its own vaults only. Give an MCP client a token of the server's own
  `/api/mcp` instead.
- Attachments of a server older than 2.0.0-beta.7 are read-only: its images and PDFs list and
  open, but uploading, renaming, moving or deleting one needs a server that says so (its
  `/health` gives `attachmentWrites: true`; the binary answers 405 otherwise). Update the server,
  or do it on its own web app. On a newer server they work as on a local vault (an upload is at
  most 25 MB and ends after 30 s without progress).
- Links, search and the graph stay inside one vault: no cross-server links.
