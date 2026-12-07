// Fake data for the UI prototype. Nothing here is read from a real vault.
// Notes are plain Markdown with YAML frontmatter, like files on disk.
window.FM_DATA = {
  vaults: [
    { id: 'handbook', name: 'Handbook', role: 'owner', snapshot: 'Snapshot 2 min ago', notes: {
      'index': `---
icon: 🏠
tags: [home]
---
# Handbook

Start here. The team handbook lives in plain Markdown files.

- [[guides/onboarding]] for new people
- [[decisions/adr-001-markdown]] explains why notes are files
- [[roadmap]] for what comes next

#home`,
      'roadmap': `---
icon: 🗺️
tags: [planning]
status: active
---
# Roadmap

## Now
- [x] Rust core front door
- [ ] UI redesign (Notion + Obsidian)

## Next
- [ ] Team invitations by link
- [ ] Daily notes template

See [[guides/onboarding]] and [[decisions/adr-002-rust-core]].`,
      'guides/onboarding': `---
icon: 👋
tags: [people, process]
status: draft
owner: Ada
---
# Onboarding

Welcome to the team. Start with [[roadmap]] and the [[glossary]].

## First week
- [ ] Read the handbook
- [ ] Pair with a teammate
- [ ] Ship one small fix

## Tools
We write notes in Markdown. Links look like \`[[note]]\`; tags look like #process.

> Tip: press ⌘K to jump anywhere.`,
      'guides/release-process': `---
icon: 🚀
tags: [process]
---
# Release process

1. Freeze the branch
2. Run the checks
3. Tag and publish

New people should read [[guides/onboarding]] first. Decisions behind this: [[decisions/adr-002-rust-core]].`,
      'guides/writing-style': `---
tags: [process, docs]
---
# Writing style

Short sentences. One idea per paragraph. Link generously: [[glossary]], [[guides/onboarding]].`,
      'decisions/adr-001-markdown': `---
icon: 📜
tags: [decision]
status: accepted
---
# ADR-001 — Markdown files are the source of truth

Plain Markdown with frontmatter, in folders. No database holds note content.

Related: [[decisions/adr-002-rust-core]], [[index]].`,
      'decisions/adr-002-rust-core': `---
icon: 🦀
tags: [decision, architecture]
status: accepted
---
# ADR-002 — One Rust binary

One binary serves the UI, the vault API, the graph and MCP.

Context: [[roadmap]]. Supersedes the Node server.`,
      'journal/2026-12-06': `---
tags: [journal]
---
# 2026-12-06

- Talked about the [[roadmap]]
- Draft of [[guides/writing-style]]`,
      'people/ada': `---
icon: 🧑‍💻
tags: [people]
role: admin
---
# Ada

Owns [[guides/onboarding]]. Reviews [[decisions/adr-002-rust-core]].`,
      'sprint-board': `---
kanban-plugin: basic
tags: [board]
---
## Todo
- [ ] Token management UI #ui
- [ ] Invitation links #team

## Doing
- [ ] Command palette #ui

## Done
- [x] Lock screen #security`,
    } },
    { id: 'neomind', name: 'neomind', role: 'write', note: 'agents', snapshot: 'Snapshot off', notes: {
      'memory/index': `---
icon: 🧠
tags: [memory]
---
# Agent memory

Facts the agents keep between sessions. Written by agents through MCP.

- [[memory/user-preferences]]
- [[memory/decisions-log]]`,
      'memory/user-preferences': `---
tags: [memory, preference]
source: agent
---
# User preferences

- Replies in French, code comments in English
- Prefers small diffs (see [[memory/decisions-log]])`,
      'memory/decisions-log': `---
tags: [memory, decision]
source: agent
---
# Decisions log

- 2026-12-07: UI redesign follows Notion + Obsidian. Back to [[memory/index]].`,
    } },
    { id: 'archive', name: 'Archive', role: 'read', snapshot: 'Snapshot 3 d ago', notes: {
      'index': `---
tags: [archive]
---
# Archive

Old notes, read-only for you. See [[2025/retro]].`,
      '2025/retro': `---
tags: [archive, retro]
---
# 2025 retro

What went well, what did not. Back to [[index]].`,
    } },
  ],
  users: [
    { name: 'Ada Lovelace', email: 'ada@example.org', teams: ['core'], role: 'Admin', disabled: false },
    { name: 'Linus T.', email: 'linus@example.org', teams: ['core', 'ops'], role: 'Member', disabled: false },
    { name: 'Grace H.', email: 'grace@example.org', teams: ['ops'], role: 'Member', disabled: false },
    { name: 'Bob', email: 'bob@example.org', teams: [], role: 'Member', disabled: true },
  ],
  teams: [
    { name: 'core', members: 2 },
    { name: 'ops', members: 2 },
  ],
  grants: {
    handbook: [{ who: 'core', kind: 'team', role: 'write' }, { who: 'Linus T.', kind: 'user', role: 'owner' }],
    neomind: [{ who: 'Ada Lovelace', kind: 'user', role: 'owner' }],
    archive: [{ who: 'core', kind: 'team', role: 'read' }],
  },
  tokens: [
    { name: 'claude-code (laptop)', scope: 'write', created: '2026-11-30', lastUsed: 'today' },
    { name: 'ci-docs-check', scope: 'read', created: '2026-10-02', lastUsed: '3 d ago' },
  ],
}
