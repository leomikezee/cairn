# Note format

A note is a Markdown file in `notes/` or `journal/`. Cairn writes a note
file only when you create that note. Your editor writes every later
change. You can use the same files in any Markdown editor, including
Obsidian.

## File names

Cairn names a new note `<id>-<slug>.md`. The id is the creation time in the
form `YYYYMMDDHHMM`.

```
notes/202611271030-sync-design.md
```

Cairn creates a note in `notes/`, or in a folder below `notes/` that you
name:

```
notes/projects/kitchen/202611271030-tile-choices.md
```

- Cairn creates the folder if it does not exist.
- A folder name does not start with a dot, because Cairn does not read
  such a folder.
- The folder is not `templates` or a folder below it, because
  `notes/templates/` holds templates and not notes.
- The id of a note is unique in the whole vault, and not only in its
  folder. A wikilink finds a note by its id in every folder.
- The id of a new note has only letters, digits, `-`, and `_`. A note that
  you write yourself can have any id.

- To make the slug, Cairn changes the title to lowercase and keeps the
  letters and the digits. Cairn replaces each run of other characters with
  one hyphen and keeps at most 60 characters.
- If the title has no letters and no digits, the file name is `<id>.md`.
- If another note has the id, Cairn uses the next free minute of the same
  day. Two notes that you create in the same minute get different ids.
- A new note starts with front matter that contains the `id` and the
  `title`. The front matter also contains the `type` and the `tags` if you
  give them.

A note with a different file name is valid. The file name of a note in
`journal/` is `YYYY-MM-DD.md`. The note can be in a subfolder of
`journal/`, such as `journal/2026/2026-11-27.md`.

When Cairn creates the journal note of a day, the file has one line, a
heading with the date:

```
# 2026-11-27
```

The title of the note is therefore the date. Cairn creates the file in
`journal/` only if the day has no journal note in `journal/` or in a
subfolder of it. A journal note that exists stays as it is.

## Front matter

A note can start with YAML front matter. The first line is `---`, and the
front matter ends at the next line that is `---` or `...`, as in YAML.
Every field is optional.

```markdown
---
id: '202611271030'
title: Sync design
type: permanent
tags: [sync, design]
---
```

| Field | Contents |
|---|---|
| `id` | The id of the note. Cairn writes it in quotes, because YAML would read `202611271030` without quotes as a number. Cairn reads it with or without quotes. |
| `title` | The title of the note |
| `aliases` | Other names of the note. A list, or one string that is a single alias. |
| `type` | The type of the note: `fleeting`, `literature`, `permanent`, or any other word |
| `tags` | A list, or one string with commas or spaces between the tags. Cairn removes a `#` at the start of a tag. |

- Cairn ignores other fields and does not change them.
- If the front matter is not valid YAML, Cairn ignores all of the front
  matter. Cairn still indexes the note.

### Source of the id

The id is the first of these that exists:

1. The `id` field.
2. The digits at the start of the file name, if there are 8 or more.
3. The file name without `.md`.

### Source of the title

The title is the first of these that exists:

1. The `title` field.
2. The first level-one heading: `# ...`, or a line underlined with `===`.
3. The file name without `.md`.

### Order of notes

Cairn reads the notes in this order. When two notes match the same
wikilink, or hold the journal note of the same day, the first note in
this order wins.

1. `notes/` comes before `journal/`.
2. In each folder, the files come first, sorted by name. The subfolders
   follow, sorted by name, each with all of its notes.

## Wikilinks

A wikilink in a note links to another note.

| Text | Target |
|---|---|
| `[[202611271030]]` | The note with that id |
| `[[202611271030-sync-design]]` | The note with that file name |
| `[[Sync design]]` | The note with that title |
| `[[target\|shown text]]` | `target`. The note displays "shown text". |
| `[[target#heading]]` | `target`. Cairn ignores the heading. |

To find the target, Cairn compares the text with these values, in this
order:

1. The ids of all notes.
2. The file names of all notes, without `.md`.
3. The titles of all notes, without regard to case.
4. The aliases of all notes, without regard to case.

The first match is the target. If two notes have the same match, such as
the same title, the first note in the [order of notes](#order-of-notes) is
the target. A wikilink with no match is a broken link. A broken link is
valid.

A title can contain a `#`, as in "Part #1". Cairn therefore compares the
whole text first. If the whole text matches no note, Cairn takes the
longest text before a `#` that matches a note, and ignores the rest as a
heading.

A wikilink in a code span or in a code block is not a link. An embed,
`![[target]]`, is not a link either.

The text between `[[` and `]]` cannot contain `[` or `]`. Text such as a
list of lists, `[["a"], ["b"]]`, is therefore not a link. A note with a
bracket in its title can be linked by its id or its file name.

A task refers to a note with the tag `note:<id>`.
[Todo file format](todo-format.md) lists the tags. Cairn finds the note of
the tag as it finds the target of a wikilink, so the value can also be the
file name, the title, or an alias, if it has no whitespace.

## Backlinks

The backlinks of a note are the notes that link to it. Cairn computes
backlinks from the wikilinks and does not store them. A link from a note
to itself is not a backlink.

## Templates

A template is a Markdown file in `notes/templates/`. Its name is its path
below `notes/templates/` without `.md`, for example `meeting` for
`notes/templates/meeting.md` or `work/standup` for
`notes/templates/work/standup.md`.

Cairn renders a template with
[Handlebars](https://handlebarsjs.com/) (which also supports Mustache
syntax) without HTML escaping. These variables are available:

| Variable | Value |
|---|---|
| `id` | The id of the new note, `YYYYMMDDHHMM` |
| `title` | The title of the new note |
| `slug` | The file name slug of the title |
| `date` | The creation date, `YYYY-MM-DD` |
| `time` | The creation time, `HH:MM` |
| `type` | The note type, if given |
| `tags` | The list of tags, without `#` |
| `folder` | The folder below `notes/`, or empty for `notes/` |

- The helper `{{yaml VALUE}}` writes a text as one YAML value, with the
  quotes that YAML needs. Use it for a text in front matter, as in
  `title: {{yaml title}}`, so that a title with a quote or a backslash
  still gives valid YAML.
- If the rendered template starts with YAML front matter, Cairn writes the rendered text as the note file. If that front
  matter is not valid YAML, Cairn writes no note and reports an error.
- Otherwise, Cairn puts the standard front matter (`id`, `title`, and
  optional `type` and `tags`) above the rendered text.
- When Cairn creates a new template, the file starts with front matter
  for `id` and `title: {{yaml title}}`, and a `# {{title}}` heading.
