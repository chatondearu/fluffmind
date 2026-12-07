---
title: "feat(core): opt-in forward-auth header from trusted proxies"
status: in-review
priority: P2
updated: 2026-12-07
blocked_by: [rust-core-r4b-solo-lock]
---

Slice R5b of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **S**). Epic: [[epic-rust-core]].

## Goal

Behind Coolify, Authelia or Tailscale, FluffMind trusts a configured identity header from configured proxy addresses only (owner D3).

## Acceptance

- [x] Config: header name, trusted CIDRs, auto-create users on/off; works with `users` (maps to a user) and the solo lock (maps to the owner).
- [x] Test: header from a trusted address → logged in; same header from another address → stripped, 401.
- [x] Test: auto-create off + unknown user → 403 with a clear message.

## Config

```toml
[forward_auth]
header = "Remote-Email"              # the proxy's identity header (Authelia: Remote-Email)
trusted_proxies = ["172.16.0.0/12"]  # exact IPs or CIDRs of the proxy; /0 is refused
auto_create = false                  # team mode: an unknown email gets an account
```

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/179
- `forward.rs`; the gate calls `ForwardAuth::take_identity` first on every request: the header is removed whatever the peer (no handler and no legacy request ever sees a spoofed one) and believed only when the TCP peer (`ConnectInfo`) is in `trusted_proxies` and it holds exactly one non-empty value. No peer address = untrusted (fail closed). `X-Forwarded-For` never makes a peer trusted. Header names the server itself needs (`Cookie`, `Authorization`, `Host`, `Content-Type`, `X-Forwarded-For`) are refused at start.
- Team mode: the identity is matched with an account email (case-insensitive). Unknown → 403 "Your proxy sign-in matches no FluffMind account: ask an admin to invite this email"; with `auto_create`, an account with that email, no password and no grant (an identity that is no email → 403). Disabled → 403. Roles apply as for a session. The header wins over a session cookie (the proxy guards every request). No session row: event streams re-check the account itself (`Store::current`), so disabling it ends them.
- Solo lock (PIN or password): any identity from a trusted proxy opens it as the owner (one owner; the proxy's policy decides who passes).
- An open instance (`[auth]` mode `none`) refuses to start with `[forward_auth]`: there is no one to sign in.
- R5a lockout DoS, revisited: with `[forward_auth]`, password logins key the per-client limit on the client the proxy names (`client_ip`: `X-Forwarded-For` read from the right, skipping trusted hops, from a trusted peer only), so one guesser behind the proxy no longer locks out everyone behind it (test). The per-account lock stays (it is what stops a guesser rotating addresses), but it never blocks a proxy sign-in: an account locked by strangers still gets in through the SSO proxy. Without a proxy listed, the R5a behaviour is unchanged.
- R5a review follow-up: `config.rs` docs now say a vault path must sit outside the data dir (a relative path resolves against the data dir, so only `../…` passes); a vault inside the data dir fails with a hint to move the folder out and set an absolute `path`.
- Known limit: listing a loopback address trusts every program on that host (and, for a password or team instance with no Host guard, a browser page on that host through DNS rebinding). Only list the proxy's own address; on Docker, its network address. A PIN instance keeps its loopback `Host` guard, so the proxy must forward a loopback `Host`.
- Deferred: a page (not JSON) for the forward-auth 403 in a browser — [[ui-redesign-8-lock-onboarding]] owns the sign-in screens.
