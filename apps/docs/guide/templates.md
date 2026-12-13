# Templates

A template is a note you start other notes from: a meeting note, a book review, a bug report.

## Where templates live

Every `.md` file in the vault's **templates folder** is a template. The folder is `templates/` by
default (inside the first content root when the vault has some). The vault owner can change it in
Settings → Vault.

Templates are ordinary files: you can edit them like any note. "Show special folders" (Settings →
Vault) hides the folder from the sidebar.

## New note from a template

- **In a folder**: right-click the folder (or its `…` button, or a long press on touch) → **New
  note from template…**
- **At the vault root**: the `+` next to "Notes" → **From template…**

Pick a template by its file name. FluffMind creates `untitled.md` (then `untitled-2.md`, …) with
the template's text, variables filled, and opens it. The template's frontmatter is copied, its
`title` included; Foam's `foam_template` key is not.

You need write access to the vault.

## Insert a template into a note

In a note, type `/template` (or `/snippet`, `/insert`) and press Enter, then pick a template. Its
text, variables filled, lands under the cursor (in place of the `/template` line), and its
frontmatter is merged into the note's. When the note already has a title, a `# ` heading on the
template's first line (such as `# {{title}}`) is left out, so the title is not repeated.
The merge:

- a property the note does not have is added, after the note's own;
- on a clash the template's value wins, except `title`: a note keeps its own (a note without
  one takes the template's, which then names the note);
- two lists are united: the note's items, then the template's new ones (`tags: [project]` plus
  `tags: [risk]` gives `project, risk`);
- Foam's `foam_template` key is never copied.

The note's other properties stay as written, comments included. A property the template changes
is written anew but keeps its comment and its list style: `tags: [project]` stays on one line,
a `- item` list keeps one item per line.

::: v-pre
`{{title}}` is the note's title.
:::

The "Template inserted" message has an **Undo** button for a few seconds: it removes the inserted
text and puts back the properties the template changed (one you edited since is kept). There is
no other undo for it.

`/template` is offered to people who can write to the vault, also on a remote vault.

## Variables

::: v-pre

Both spellings work, in the text and in the frontmatter. A name FluffMind does not know stays as
written.

### Obsidian

| Variable | Result |
| -------- | ------ |
| `{{title}}` | The new note's title (`Untitled`), or with `/template` the note's title |
| `{{date}}` | `2026-12-08` |
| `{{time}}` | `09:05` |
| `{{date:FORMAT}}`, `{{time:FORMAT}}` | Your format, for example `{{date:dddd D MMMM YYYY}}` |

Format tokens: `YYYY YY MMMM MMM MM M DD D Do dddd ddd HH H hh h mm ss A a WW W X`. Text in
brackets is kept as it is (`{{date:[Week] W}}`). Month and day names follow the app's language.

### Foam

`$FOAM_TITLE`, `$FOAM_SLUG`, `$FOAM_DATE_YEAR`, `$FOAM_DATE_MONTH`, `$FOAM_DATE_DATE` and the
other [Foam date variables](https://foamnotes.com/user/features/note-templates), with or without
braces. Their month and day names are English. `$FOAM_SELECTED_TEXT` is empty.

A Foam tabstop (`$1`, `${1:default}`) becomes its default text, or nothing. This also applies to a
price such as `$5` written in a template.

## Frontmatter

Unquoted variables are fine:

```markdown
---
date: {{date}}
tags: [meeting]
---
# {{title}}
```

:::

## Remote servers

Templates work on a [remote vault](./remote-servers.md) you can write to. An older server shows
"This server is too old for templates": update it.
