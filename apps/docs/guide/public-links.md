# Public links to an HTML page

An owner can publish one HTML file of a vault with a read-only link. Whoever has the link can
read the page without an account. Nothing else of the vault is visible, and nobody can write.

## Create a link

1. Open the `.html` / `.htm` page in the app.
2. **Share…**
3. Choose the expiry: a number of days (7 by default, at most 30), or **Until revoked**.
4. **Create link**, then copy it. The link is shown once: FluffMind keeps only a hash of it.

The dialog lists every public link of the vault. **Revoke** ends one link; other links to the
same page keep working.

## What to know before you share

- **The page's scripts can send what the page contains to any `https` address.** Share pages whose
  script you trust with their own content.
- **The page never holds the link.** The address you send opens a small wrapper, which shows the
  page in an isolated frame under a one-time view id (5 minutes, one use). Reloading the wrapper
  makes a new one.
- A link follows its path: a change made to the file by Git, a sync or another program is what
  visitors see. **Moving, renaming or deleting a folder that holds the page, in the app, revokes
  its links.**
- In team mode, a link stops working while its creator is not an owner of the vault.
- A link lives on the server that created it. A Git or sync copy of the vault has none.

## Where it is not offered

- On an open instance (`FLUFFMIND_ALLOW_OPEN=1`).
- On a vault of a remote server: sign in to that server and share from there.
- To anyone but an owner of the vault. A device credential cannot create links.

## Limits

Each client address may view 30 pages a minute and make 10 failed lookups a minute (an unknown,
expired or revoked link, or a used view id). Past either, the answer is `429` with
`Retry-After`. These limits are separate from the sign-in limits.

Behind a reverse proxy, the client address is read from `X-Forwarded-For` only for a proxy listed
in `[forward_auth] trusted_proxies`. Without it, all visitors share the proxy's address, and so
share these limits: ten bad requests a minute from anyone then answer `429` to every link for that
minute.

Pointing a vault at another folder ends its links.

The server must be reachable by the people you send the link to; over the internet, serve it with
HTTPS.
