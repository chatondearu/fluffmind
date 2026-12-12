// PROTOTYPE — throwaway. The sample note both options edit (resets on reload).
// Classic script (not a module) so index.html opens by double-click (file://).
window.SAMPLE = `---
title: Release checklist
tags: [release, ops]
status: in-progress
owner: "[[People/Camille]]"
due: 2026-12-20
---

# Release checklist

Before tagging \`v1.4.0\`, walk through every step below. See [[Runbooks/Release|the release runbook]] and the **CHANGELOG** for context; ask in #ops if anything is *unclear*.

> [!warning] Freeze
> No merge to \`main\` after Thursday 18:00 unless it fixes a **release blocker**.

## Steps

1. Bump the version in \`crates/fluffmind-server/Cargo.toml\` and \`package.json\`.
2. Run the smoke tests:
   - [x] \`portable-smoke.mjs\` on Linux
   - [ ] same on macOS
   - [ ] image smoke in CI
3. Write the release notes ([template](templates/release-notes.md)).

![[attachments/release-flow.png]]

\`\`\`bash
# Tag and push; CI publishes the binaries and the image.
VERSION=1.4.0
git tag -s "v$VERSION" -m "FluffMind $VERSION"
git push origin "v$VERSION"
\`\`\`

\`\`\`ts
export function semverBump(v: string, part: 'major' | 'minor' | 'patch'): string {
  const [a, b, c] = v.split('.').map(Number)
  return part === 'major' ? \`\${a + 1}.0.0\` : part === 'minor' ? \`\${a}.\${b + 1}.0\` : \`\${a}.\${b}.\${c + 1}\`
}
\`\`\`

## Notes

This is a deliberately long line to show soft wrap: the release used to take a whole afternoon because the macOS notarisation step waited on Apple's queue, so we now start it first thing in the morning, run the Linux and Windows smokes while it waits, and only tag once every artefact is green — see https://example.com/fluffmind/releases for past timings.

---

Related: [[Runbooks/Rollback]], [[2026-12-05]] · #release/1.4
`
