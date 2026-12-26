# Coming from Obsidian, Notion or Foam

## From Obsidian or Foam

There is nothing to import. A vault is a folder of Markdown files, so point FluffMind at it:

```sh
fluffmind --vault ~/path/to/your/vault
```

or add it as a vault from the vault menu (**Add vault… → Existing folder**). Keep a backup the
first time, as with any new tool.

**What works as before**

- `[[wikilinks]]`, aliases (`[[note|text]]`), and links with `#Heading` (they open the note).
- Frontmatter properties and `#tags`.
- Obsidian callouts, including fold markers ([Callouts](./writing#callouts)).
- Images and PDFs, including `![[photo.png]]` and `![[photo.png|300]]` ([Images and
  PDFs](./attachments)).
- Boards made with the Obsidian Kanban plugin ([Kanban boards](./boards)).
- Foam's daily-note template ([Today's note](./finding#today-s-note)) and template variables,
  Obsidian's too ([Templates](./templates#variables)).

**What is different**

- **No community plugins.** Obsidian plugins do not run, and there is no plugin store. Text they
  rely on (Dataview queries and the like) stays in your files as written.
- **Canvas** files (`.canvas`) are not shown.
- `![[other note]]` does not show the other note's content inside the page.
- Hidden files and folders are never attachments and never sync to WebDAV or S3, but **notes in
  a hidden folder such as `.trash/` do appear** in the app: empty Obsidian's trash folder before you start if that
  matters.
- Editing is block by block: the line you are on shows its Markdown. **Markdown mode** shows the
  whole file.

You can keep using Obsidian on the same folder: FluffMind watches it and picks up changes. Avoid
two programs writing the same note at the same moment, and see [the one sync
rule](./sync-interop#the-one-rule) if you sync the folder.

## From Notion

There is **no Notion importer**. FluffMind reads Markdown files:

1. In Notion, export your pages in the **Markdown & CSV** format and unzip the result.
2. Put the folders in a vault, or point FluffMind at them.

Notion databases are exported as CSV files, which FluffMind does not show as tables, and the
export is not something FluffMind has been tested against: check a few pages and links after
importing. For a to-do board, see [Kanban boards](./boards).

What you will recognise: the `/` menu, blocks you can drag, callouts, tables, templates, images
and files in the page. What works differently: your pages are files in folders, there is no
hosted workspace or real-time co-editing cursor, and sharing is by [accounts on your own
server](./accounts-and-security) or [a public link to an HTML page](./public-links).
