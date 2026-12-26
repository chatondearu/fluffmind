# Showcase site: two variants to compare

Static prototypes, no build step. Run `pnpm install` once (the Inter font comes from
`node_modules`), then open a file in a browser:

- `a/index.html`: **sober**. The existing design system only (root `DESIGN.md`, `--fm-*`
  tokens), large type, large app visuals, very little text.
- `b/index.html`: **spectacular**. Gradients, a hero scene that plays once, stacking panels.
  Its extra tokens are local and listed in `b/README.md` as a proposal for `DESIGN.md`.

Shared by both: `shared/mock.css` (the app drawn in HTML/CSS) and `shared/site.js` (theme,
Rendered / Markdown switch, copy button).

To get each variant as one self-contained file:

```sh
node prototypes/showcase/build-preview.mjs <output folder>
```

## Rules both follow

- The app visuals are drawings, not captures. Labels, icons and order follow `apps/web` and
  `prototypes/ui-redesign`; the notes in them are made up.
- Claims stop at release 2.0.0-beta.9. Update the pages when a later release ships more.
- Nothing loads from another site.
- English only; details live in the docs site.
- Headlines go past the 40 px top of the `DESIGN.md` type scale: in A they are multiples of
  its tokens, in B they are proposed tokens.
