# Links, tags and graph

## Links

Type `[[` to link to another note. The picker lists notes (and vault files, under
**Attachments**). A **wikilink** names a note in any of these ways:

| Written | Finds |
| ------- | ----- |
| `[[foam/product/vision]]` | the note at that full path |
| `[[product/vision]]` | the one note whose path ends that way |
| `[[./vision]]`, `[[../product/vision]]` | a path from this note's folder (`..` past the vault root finds nothing) |
| `[[vision]]` | a note by its file name or title, any case, when only one has it |
| `[[note\|shown text]]` | the same, with your own text |
| `[[note#Heading]]` | the note named before `#` (the link opens the note) |
| `![[photo.png]]` | an image or PDF shown in the page ([Images and PDFs](./attachments)) |

A link to a note that does not exist yet creates it when you click it, if the link is a plain
file name and you can write in the vault. A link that already names a path and matches nothing
creates nothing: FluffMind says no note is there.

Ordinary Markdown links work too. `[Index](index.md)` or `[Vision](../product/vision.md)` opens
the note: the path is read from the linking note's folder, then from the vault root, and the
`.md` is dropped. A link to a file opens the file, and an `https://…` address opens in a new
tab, as written.

When you move or rename a note in the app, [the links to it
follow](./organise-notes#links-that-follow).

## Backlinks and outline

The **Linked notes** panel on the right of a note (the button with a panel icon in the top bar;
below the note on narrower screens) has three tabs:

- **Backlinks**: the notes that link here, with the line that does.
- **Outgoing**: what this note links to; a note not created yet can be created from there.
- **Outline**: the note's headings; click one to go there.

Below them, a **local graph** shows the note and its direct neighbours.

## Tags

A note's tags are its frontmatter `tags` plus every `#tag` written in its text: letters, numbers,
`_`, `-` and `/`, after a space or at the start of a line. A `#` in code, headings, links or
wikilinks is not a tag.

Click a tag (in a note, in the sidebar's **Tags**, or from search) to see every note carrying it.

## Graph

![The graph view of a small vault](/media/graph.png)

**Graph** (sidebar, or `⌘K` → **Open graph view**) draws your notes as dots and their links as
lines. Click a dot to open the note. You can filter by title or path and by tag, colour the dots by
folder or tag, hide notes with no link, and zoom or fit the view. The same notes are listed under
the drawing for keyboard use.
