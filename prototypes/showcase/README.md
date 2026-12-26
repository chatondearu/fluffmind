# Showcase website prototype

A static, clickable prototype of a public site for FluffMind, separate from the documentation
site. Not deployed. The maintainer validates it before anything else is built.

## Open it

No build step. Open `index.html` in a browser, or serve the **repository root** (so the linked
files below resolve) with any static server and go to `/prototypes/showcase/`.

It links three things from the repository instead of copying them:

- `packages/design-system/src/tokens/fluffmind.css` (the `--fm-*` tokens);
- `apps/web/public/icon-192.png` (the app icon);
- `apps/web/node_modules/@fontsource-variable/inter/files/inter-latin-wght-normal.woff2`
  (after `pnpm install`; otherwise, or over `file://` in some browsers, a system font is used).

Opening it loads nothing from another site; only clicked links leave the page.

## Message

In the age of AI, notes should be simple for a person and readable by an assistant: plain
Markdown files you own. General note-takers first; developers in their own section.

## References compared

- [Immich](https://immich.app): each feature pairs one short claim with one screenshot, and the
  install action sits in the hero. Left out: the funding block right after the features.
- [SilverBullet](https://silverbullet.md): general use first, the plain-files promise, then where
  it runs. Left out: a large menu with many paths.
- [AppFlowy](https://appflowy.com): saying plainly that people and AI agents work from one source.
  Left out: enterprise framing, calculators and social proof.

Plausible and Logseq were tried and could not be read.

## Before publishing

- Replace the two marked screenshot placeholders with captures of the real app on made-up notes.
  The parity baselines in `e2e/parity/__screenshots__/` are prototype renders: do not use them.
- Claims track the 2.0.0-beta.9 release. Features only on `main` (public links, Recently deleted,
  HTML pages, note history for agents) are left out.
- No licence is named: `Cargo.toml` and the formula say MIT, `package.json` says ISC, and there is
  no `LICENSE` file.
