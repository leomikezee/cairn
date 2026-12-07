---
name: cairn
description: "Work in a Cairn vault: plain-text GTD tasks in todo.txt files and Zettelkasten notes in Markdown. Use when the user asks to capture, list, complete, move, or review tasks, to create, find, or link notes, or to read or edit the files of a Cairn vault."
---

# Cairn

A Cairn vault is one folder of plain-text files. Tasks are todo.txt files
and notes are Markdown files. Use the `cairn` command to change the vault.
Read the files directly when a command does not show what you need.

## Rules

- Use `cairn` commands to add, complete, reopen, move, and delete tasks.
  The commands keep the format valid. To complete a task, move it to
  `done`: `cairn task move todo:3:k7q done`. To reopen it, move it out of
  `done`. The move of a repeating task also adds its next task, and typing
  `x` by hand does not.
- To change the words of a task, such as a project, a context, a due date,
  or the text, edit its line in the todo file directly. `cairn task edit`
  opens the user's editor, so do not run it yourself.
- When you edit a todo file, change only the lines that the user asked
  about. Do not re-sort, reformat, or remove blank lines, and keep the line
  endings of the file.
- The order of lines in a todo file belongs to the user. Do not change the
  order unless the user asks.
- One task is one line.
- Copy task references with their code, such as `todo:3:k7q`, exactly as
  a listing prints them. If the line changed after the listing, the
  command refuses and changes nothing. Then list the tasks again and use
  the new reference.
- Do not delete a task or a note unless the user asks.

## Find the vault

Cairn uses the first of these: the `--vault <DIR>` option, the
`CAIRN_VAULT` variable, and the `vault` field of the config file. The
config file is `cairn/config.toml` in the config directory of the platform.
On Linux, the path is `~/.config/cairn/config.toml`. `cairn init [DIR]`
creates the lists, the folders, and the settings file of a vault, keeps the
files that exist, and writes the path of the vault to the config file.

## Files in a vault

| File | List name | Contents |
|---|---|---|
| `inbox.txt` | `inbox` | Captures that the user has not processed |
| `todo.txt` | `todo` | Every task that the user has processed |
| `done.txt` | `done` | Completed tasks. A move to `done` completes a task. |
| `pomodoro.txt` | | The log of pomodoro work sessions and breaks, one line for each |
| `pomodoro.state` | | The pomodoro timer that runs. It exists only while a timer runs. Change it only with `cairn pomo`. |
| `cairn.toml` | | The settings that every device shares: the views, the pomodoro lengths, and the calendar |
| `notes/` | | Notes. Subfolders are allowed. |
| `journal/` | | One note for each day, `journal/YYYY-MM-DD.md`. A note in a subfolder of `journal/` is not the note of a day. |
| `notes/templates/` | | Handlebars Markdown templates for new notes. Subfolders are allowed. Not indexed as notes. |

There are no other todo files. Words in a task say what the task belongs
to.

## Projects and contexts

A project is the word `+name` in a task. The name is one word. No command
creates a project, and a project exists while an open task in `todo.txt`
has its word. A task in `inbox.txt` does not count. A note belongs to a
project if it has a tag with the project's name, or if an open task of the
project refers to it.

A context is the word `@name` in a task. No context has a meaning in
Cairn. The user chooses the names.

## The user's settings

Five tags have a fixed meaning: `due:` (the due date), `rec:` (the interval
of a repeating task), `pri:` (the priority of a completed task), `note:`
(the note of a task), and `t:` (a defer date). A tag with another key, such
as `截止:`, has no meaning. When a repeating task gets its next task, the
`t:` date moves with the due date. `t:` does not hide a task on its own.

No context has a fixed meaning. `cairn.toml` in the vault root names the
contexts and the tags that hide a task from each view. Read the file before
you assume a name. A missing file or setting means the default. The values
below are the defaults.

```toml
[calendar]
ganzhi = false

[pomo]
work = 25
short_break = 5
long_break = 15
long_break_every = 4

[next]
hide_contexts = ["waiting", "someday"]
hide_tags = ["t"]

[list]
hide_contexts = []
hide_tags = []

[agenda]
hide_contexts = ["someday"]
hide_tags = []
```

- `[calendar] ganzhi = true` turns on the 干支 calendar in the Agenda tab
  of the terminal and in the agenda of the web app. It changes only the
  display there. It does not change the todo files or the output of a
  command.
- `[pomo]` holds the lengths of the pomodoro phases in minutes.
- The user's config file, `~/.config/cairn/config.toml` on Linux, holds
  only the settings of one device: the vault folder, the terminal
  interface, the editor, `on_finish` in `[pomo]`, and `cairn serve`.

## Hidden tasks

Each view of the tasks has a table in `cairn.toml` with two settings.

- `[next]` is for `cairn task next`, `[list]` for `cairn task list`, and
  `[agenda]` for `cairn task agenda`. The values above are the defaults.
- A task with a context in `hide_contexts` is hidden from that view.
- A task with a tag in `hide_tags` is hidden until the date in the value of
  the tag. If the value is not a date, the task is hidden always.

With the default settings, use these words:

| Word | Use it when |
|---|---|
| `@waiting` | The user cannot act until another person does. The user says "waiting for", "blocked by", or "asked Ann". Name the person in the text of the task. |
| `@someday` | The user has not committed to the task |
| `t:YYYY-MM-DD` | The user wants to defer the task. The task is not a next action before this date. |

To hide a task, add the word at the end of its line in the todo file. To
show it again, remove the word. For example, line 3 of `todo.txt` changes
like this:

```
Order the tiles +kitchen                              # before
Order the tiles +kitchen @waiting                     # hidden from next
Order the tiles +kitchen due:2026-12-05 t:2026-12-01  # due, and deferred
```

```sh
cairn task list @waiting
cairn task list +kitchen
```

## Task lines

```
(A) 2026-11-27 Call Bob about the tiles +kitchen @phone due:2026-12-01
x 2026-11-28 2026-11-27 Call Bob about the tiles +kitchen @phone pri:A
```

| Part | Meaning |
|---|---|
| `x ` at the start | The task is completed. The completion date usually follows. On a completed task, the creation date comes after the completion date. |
| `(A) ` at the start | The priority, `A` to `Z`. Only an open task has it. |
| `YYYY-MM-DD ` | The creation date |
| `+name` | The task belongs to the project `name` |
| `@name` | The context, such as `@phone` or `@home` |
| `due:YYYY-MM-DD` | The due date |
| `t:YYYY-MM-DD` | The defer date. With the default settings, it hides the task from the next actions. See "Hidden tasks". |
| `rec:2w` | The task repeats 2 weeks after completion. The number is 1 or more, and the units are `d`, `w`, `m`, and `y`. `rec:+2w` counts from the previous due date, or from the defer date if there is no due date, and skips ahead to the first date after the completion. The next task keeps the text and the priority, and its defer date moves with the new date. |
| `pri:A` | The priority that a completed task had. When the task is reopened, it gets this priority again. |
| `note:<id>` | The task refers to the note with this id. A file name, a title, or an alias without spaces also works, but write the id. |

Every context is the user's own. See "Hidden tasks" for the contexts and
the tags that hide a task from a view.

## Task commands

A task is `LIST:LINE:CODE`, such as `todo:3:k7q` or `inbox:1:x2m`. `LIST`
is `inbox`, `todo`, or `done`, and `LINE` starts at 1. `CODE` comes from
the text of the line. Each command that shows tasks prints this reference
at the start of each line. A reference without the code, such as
`todo:3`, also works, but it does not check that the line is the one that
you listed.

| Command | Effect |
|---|---|
| `cairn task add [-l LIST] [--top] TEXT...` | Adds a task. `LIST` is `inbox` or `todo`, and the default is `inbox`. |
| `cairn task list [-l LIST]... [QUERY...]` | Shows the tasks of the inbox and the todo list. `-l done` shows the archive. |
| `cairn task next [QUERY...]` | Shows what the user can do today |
| `cairn task move TASK LIST [--top]` | Moves a task to another list. A move to `done` completes the task, and a repeating task gets its next task on the line that it left. A move out of `done` reopens the task. |
| `cairn task edit TASK` | Opens the file of the list in the user's editor, at the line of the task. For the user to run. |
| `cairn task rm TASK` | Deletes a task |
| `cairn task archive` | Moves the tasks that were completed by hand in `inbox.txt` and `todo.txt` to `done.txt` |
| `cairn task agenda [--days N]` | Shows tasks that are due within `N` days, and overdue tasks |
| `cairn task review` | Shows the counts for a weekly review |
| `cairn task projects` | Shows each project with its open tasks and its next actions |

`QUERY` words narrow the result: `@home` for a context, `+kitchen` for a
project, and any other word for text in the task.

To process the inbox for the user, run `cairn task list -l inbox`. Then,
for each capture, start with the last line so that the earlier line numbers
stay valid:

1. If the capture needs a project, a context, a due date, or other text,
   edit its line in `inbox.txt`, for example by adding `+kitchen @waiting`
   at the end.
2. Run `cairn task move inbox:N todo`, or `cairn task rm inbox:N` if the
   user does not want the capture.

## Notes

A new note is `notes/<id>-<slug>.md`, or `notes/<DIR>/<id>-<slug>.md` with
`--dir <DIR>`. The id is the creation time, `YYYYMMDDHHMM`.

```markdown
---
id: '202611271030'
title: Sync design
type: permanent
tags: [sync, design]
aliases: [Old name]
---

The merge is [[202611271100|three-way]]. See also [[Order matters]].
```

- `type` is `fleeting`, `literature`, `permanent`, or any other word.
- A wikilink target is an id, a file name without `.md`, a title, or an
  alias. `[[target|shown text]]` sets the displayed text. The text
  between `[[` and `]]` cannot contain `[` or `]`, so `[["a"], ["b"]]`
  is not a link.
- A wikilink to a note that does not exist is allowed.

## Note commands

`NOTE` is an id, a file name without `.md`, a title, or an alias.

| Command | Effect |
|---|---|
| `cairn note add [--type TYPE] [-t TAG]... [--dir DIR] [--template NAME] --no-edit TITLE...` | Creates a note and prints its path. `--dir` names a folder below `notes/`. `--template` renders a Handlebars template from `notes/templates/`, without `.md`. Always pass `--no-edit`, then write the body into the file. |
| `cairn note journal [DATE] --no-edit` | Prints the path of the journal note of a day. If `journal/YYYY-MM-DD.md` does not exist, creates it first. The default day is today. Always pass `--no-edit`, then write the body into the file. |
| `cairn note list [-t TAG] [WORD...]` | Shows the id and the title of each note. Words and a tag narrow the list to the notes that contain every word and have the tag. |
| `cairn note show NOTE` | Prints a note |
| `cairn note related NOTE` | Shows the links of a note, the notes that link to it, its projects, and the open tasks that refer to it |
| `cairn note check` | Shows the wikilinks that match no note |
| `cairn note template list` | Lists the Handlebars templates in `notes/templates/` |

Do not run `cairn note edit` or `cairn note template edit`. Each starts an
editor and waits for it. To create, read, or change a template, use the
file `notes/templates/NAME.md` directly. A template is Markdown with
Handlebars variables: `{{id}}`, `{{title}}`, `{{slug}}`, `{{date}}`,
`{{time}}`, `{{type}}`, `{{tags}}`, and `{{folder}}`. In front matter,
write a text with the `yaml` helper, as in `title: {{yaml title}}`, so that
a quote in the title keeps the YAML valid. If the template has no front
matter, Cairn adds the `id` and the `title` above it, and the `type` and
the `tags` when they are given.

To edit a note, edit its file. Keep the front matter and the `id`.

## Pomodoro timer

One timer runs at a time in a vault, and every device that opens the vault
shows it. The timer has no background process, so each command returns at
once, except `cairn pomo wait`.

| Command | Effect |
|---|---|
| `cairn pomo start [TASK] [--minutes N]` | Starts a work session, for a task in the form `LIST:LINE:CODE` |
| `cairn pomo break [--long] [--minutes N]` | Starts a break |
| `cairn pomo status [--short]` | Shows the phase, the time that remains, and the task. `--short` prints only the time. |
| `cairn pomo stop` | Stops the timer. A work session or a break that ran to its end goes to the log. |
| `cairn pomo log [--days N]` | Shows the work sessions and the breaks of the last `N` days, with the total of their minutes |

Do not run `cairn pomo wait`. It blocks until the timer ends.

Do not run `cairn tui`. It opens a full-screen interface for a person.

Do not run `cairn serve`. It serves the web app until a person stops it.

A line of `pomodoro.txt` is the start, the length, and the task:
`2026-11-27 10:30 25m Order the tiles +kitchen`. A break has the word
`phase:short-break` or `phase:long-break` in place of the task. Breaks
count as working time in a total. Read the file to answer questions about
past work. Do not edit it.

## Convert notes from another tool

A user can copy Markdown files from another tool into `notes/`. The copies
keep their file names. If a copied note has no id,
`cairn note list` shows its file name in the id column. Convert the notes
only when the user asks. Do one note at a time.

Before you start, ask the user to commit or copy the vault, because the
conversion renames files.

A note needs conversion if its front matter has no `id` field and its file
name does not start with 8 or more digits. Leave the notes in `journal/`
alone.

For each such note in `notes/`:

1. Choose an id in the form `YYYYMMDDHHMM`. Use the date that the note was
   written if the note or the user states it. If not, use the current time.
   Run `cairn note list` and make sure that no other note has the id. If
   the id is taken, add one minute.
2. Choose the title. Use the `title` field if the note has one. If not, use
   the first `# ` heading. If the note has no heading, use the old file
   name without `.md`.
3. Add the missing fields to the front matter. Create the front matter at
   the top of the file if the note has none. Do not change a field that
   exists, and do not change the body.

    ```markdown
    ---
    id: "202611271030"
    title: A great idea
    aliases: [My Idea]
    ---
    ```

4. If the old file name without `.md` differs from the title, put the old
   file name in `aliases`. Wikilinks to the old name then still work.
5. Rename the file to `<id>-<slug>.md` in the same folder. The slug is the
   title in lowercase, with each run of characters that are not letters or
   digits replaced by one hyphen. Keep at most 60 characters, and do not
   end the slug with a hyphen.

After the last note, run `cairn note check`. The command prints each
wikilink that matches no note. Fix each one that the conversion broke, and
tell the user about the others.
