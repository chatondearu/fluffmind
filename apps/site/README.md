# Showcase site

The public site, served at <https://chatondearu.github.io/fluffmind/> (the docs are under `docs/`).
Static, no build step. Run `pnpm install` once (the Inter font comes from
`node_modules`), then open `index.html` in a browser.

- `styles.css`, `scene.js`: the page and its hero scene.
- `tokens.css`: the `--b-*` tokens (gradients, large type, shadow, easing), light and dark. They
  belong to the showcase only; the rest uses the `--fm-*` tokens of the root `DESIGN.md`.
- `mock.css`: the app, drawn in HTML/CSS.
- `site.js`: theme and copy button.

To get the page as one self-contained file:

```sh
node apps/site/build-preview.mjs <output file>
```

To build what GitHub Pages serves (site, docs and the redirects from the old docs addresses):

```sh
pnpm run pages:build <empty output folder>
```

## Rules

- The app visuals are drawings, not captures. Labels, icons and order follow `apps/web` and
  `prototypes/ui-redesign`; the notes in them are made up.
- Claims stop at release 2.0.0-beta.9. Update the page when a later release ships more.
- Nothing loads from another site.
- English only; details live in the docs site.

## Motion

- The hero scene and sky play once, under 5 s, and rest. A Replay button runs the scene again.
- Nothing loops, and nothing waits hidden for a scroll.
- Scroll effects are CSS only (`animation-timeline`); a browser without it shows the end state.
- `prefers-reduced-motion` shows every end state, with no Replay button.
- Panels stack only where a whole panel fits on the screen (1024 x 760 px and up).
