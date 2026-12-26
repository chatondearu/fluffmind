# Variant B: token proposal for DESIGN.md

`tokens.css` adds these on top of `--fm-*`. They are used by this variant only; `DESIGN.md` is
unchanged. If B is chosen, they would become a "marketing" section there, kept out of the app.

- **Page:** `--b-page`, a canvas with a hint of violet.
- **Clouds:** `--b-cloud-peach`, `--b-cloud-pink`, `--b-cloud-lilac` and `--b-cloud-alpha`: the
  blurred sky behind the hero.
- **Gradients:** `--b-grad-file`, `--b-grad-page`, `--b-grad-links`, `--b-grad-agent` (one per
  panel) and `--b-grad-end` (last panel). Hues start from the app's tag tints.
  `--b-links-mid` is the flat middle of `--b-grad-links`, behind graph labels.
- **Mark:** `--b-mark`, the highlight on lines an assistant just wrote.
- **Type:** `--b-text-hero` (46 to 112 px), `--b-text-chapter` (40 to 88 px), `--b-text-lead`
  (18 to 24 px), `--b-weight` (700).
- **Shape:** `--b-radius` (24 to 40 px) and `--b-shadow`.
- **Motion:** `--b-spring` and `--b-glide`.

Each colour has a light and a dark value.

## Motion rules

- The hero scene and sky play once, under 5 s, and rest. A Replay button runs the scene again.
- Nothing loops, and nothing waits hidden for a scroll.
- Scroll effects are CSS only (`animation-timeline`); a browser without it shows the end state.
- `prefers-reduced-motion` shows every end state, with no Replay button.
- Panels stack only where a whole panel fits on the screen (1024 x 760 px and up).
