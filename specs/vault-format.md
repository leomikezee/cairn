# Vault format

A vault is one folder. This document lists the files that Cairn reads and
writes in a vault. Two other documents describe the contents of the files:
[Todo file format](todo-format.md) and [Note format](note-format.md).

This format is version 1, a draft. The format can change until the first
release.

## Layout

```
vault/
  inbox.txt
  todo.txt
  done.txt
  pomodoro.txt
  pomodoro.state
  cairn.toml
  notes/
    templates/
  journal/
  attachments/
```

All text files are UTF-8.

## Todo lists

A vault has three todo lists. Each one is a todo.txt file directly in the
vault root.

| File | List | Contents |
|---|---|---|
| `inbox.txt` | Inbox | Captures that you have not processed |
| `todo.txt` | Todo list | Every task that you have processed |
| `done.txt` | Archive | Completed tasks |

- The three lists always exist. A missing file is an empty list. Cairn
  creates the file on the first write to the list.
- Besides the three lists, `pomodoro.txt`, `pomodoro.state`, and
  `cairn.toml`, Cairn does not read or change any file in the vault root.

Words in a task say what the task belongs to. `+name` is a project and
`@name` is a context.
[Words in the body](todo-format.md#words-in-the-body) specifies each word.

### Projects

A project has no file. A task belongs to the project `name` if the task
contains the word `+name`. A task can belong to more than one project.

A project exists while an open task in `todo.txt` has its word. A task in
`inbox.txt` does not make a project, because you have not processed it
yet.

To record more about a project, write a note. A note belongs to the
project `name` if one of the note's tags is `name`, without regard to
case, or if an open task of the project refers to the note with a note
tag.

### Contexts

A context is the word `@name` in a task. The format gives no meaning to any
context. You choose the names, for example `@phone`, `@home`, `@waiting`,
or `@someday`.

### Hidden tasks

The format gives no meaning to any context, and no tag hides a task on
its own. The [settings file](#settings) of the vault can hide tasks from a
view, such as the next actions or the agenda. For each view, the file has
two settings:

- The contexts that hide a task. A task with one of these contexts is
  hidden.
- The tags that hide a task. If the value of the tag is a date, the tag
  hides the task until that date. On that date and after it, the tag hides
  nothing. If the value is not a date, the tag hides the task always.

The settings are in the vault, so every front end on every device hides
the same tasks. [Settings](#settings) lists them and their defaults.

A defer date is the date in a `t:` tag. The
[todo file format](todo-format.md#tags-that-have-a-meaning-in-cairn)
specifies the tag. A `t:` tag hides a task only if the settings of a view
name it. With the default settings, the next actions hide a task until its
`t:` date.

### Next actions

The next actions are the tasks that you can do now. A task is a next
action if all of these are true:

- The task is in `todo.txt`.
- The task is open.
- The settings for the next actions do not hide the task.

### Order of lines

The order of lines in a todo list belongs to you.

- Cairn does not re-sort a todo list. Sorted and filtered displays do not
  change the file.
- A line changes position only when you move the line.
- A new task goes to the end of its list. On request, Cairn puts the new
  task at the top.
- When you add or remove a word, Cairn changes the line in place.
- A task that moves goes to the end of its new list. On request, Cairn
  puts it at the top.
- `done.txt` holds completed tasks. When you complete a task, or move an
  open task to `done.txt`, Cairn completes the task and moves its line to
  `done.txt`. The next task of a repeating task takes the place of the
  line.
- When you reopen a task of `done.txt`, or move a completed task out of
  `done.txt`, Cairn reopens the task and moves its line out of `done.txt`.
  A reopened task goes to the todo list.
- A move between `inbox.txt` and `todo.txt` does not complete or reopen a
  task.
- A task that a person or another program completed stays on its line.
  When you archive, Cairn moves each completed task of `inbox.txt` and
  `todo.txt` to the end of `done.txt`.

## Pomodoro log

`pomodoro.txt` in the vault root is the log of the pomodoro timer. Each
line is one work session or one break that ran to its end.

```
2026-11-27 10:30 25m Order the tiles +kitchen
2026-11-27 10:55 5m phase:short-break
2026-11-27 11:00 25m
2026-11-27 11:25 15m phase:long-break
```

| Part | Form |
|---|---|
| Start date | `YYYY-MM-DD`, in your time zone |
| Start time | `HH:MM`, in your time zone, from `00:00` to `23:59` |
| Length | A whole number of minutes and the letter `m` |
| Text | For a work session, the text of the task, without the priority and the dates at the start of its line. A work session without a task has no text here. For a break, `phase:short-break` or `phase:long-break`. |

- One space separates the parts. Cairn writes the length without leading
  zeros.
- A line is a break only if its text is exactly one of the two `phase:`
  words. Every other line is a work session. A work session cannot have
  one of these words as its task.
- When Cairn reads a line, it ignores the whitespace around the text, and
  it reads leading zeros in the length, as in `025m`. A line typed by hand
  then still counts.
- Breaks count as working time. A total of the log adds the minutes of the
  work sessions and of the breaks.
- Only work sessions count toward the next long break. The count is the
  number of work sessions that started on the current day, so it starts
  again each day. A long break follows when the count is a multiple of the
  setting for the long break. A session that runs past midnight counts for
  the day it started.
- Cairn adds a session at the end of the file and does not change the
  other lines. The new line gets the line ending of the first line of the
  file, `\n` or `\r\n`.
- Cairn ignores a line in another form and keeps it.
- A work session or a break that you stop before its end is not in the
  log.

## Pomodoro timer

`pomodoro.state` in the vault root holds the pomodoro timer that runs. The
timer belongs to the vault, so every device and every front end that opens
the vault shows the same timer. One timer runs at a time in a vault. The
file exists only while a timer is stored. The file is
[TOML](https://toml.io).

```toml
phase = "work"
started_at = 1795775400
seconds = 1500
started_local = "2026-11-27 10:30"
task = "Order the tiles +kitchen"
```

| Key | Value |
|---|---|
| `phase` | One of the texts `work`, `short-break`, or `long-break` |
| `started_at` | The start, as a whole number of seconds after 1970-01-01 00:00 UTC. Every device computes the end from this value, in any time zone. |
| `seconds` | The length of the phase, as a whole number of seconds, 1 or more |
| `started_local` | The start, as a text in the form `YYYY-MM-DD HH:MM` in your time zone. The line in the log gets this time. The value is a text in quotes, not a TOML date. |
| `task` | Optional. A text. For a work session, the value is the text of the task, as in the log. |

- The file has these keys and no other key. A key that the table does
  not list makes the file not valid.
- Cairn writes the file when a timer starts and removes it when the timer
  stops. The device that ends a timer writes the session to the log, if
  the session ran to its end, and then removes the file.
- If the file does not hold a valid timer, the timer commands report an
  error and do not change the file. Delete the file to clear the timer.
- When two devices change the timer before a sync, your sync tool
  reports a conflict, as it does for any other file.

## Settings

`cairn.toml` in the vault root holds the settings that every device and
every front end shares. The file is [TOML](https://toml.io).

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

| Setting | Meaning | Default |
|---|---|---|
| `ganzhi` in `[calendar]` | A calendar shows the 干支 calendar in place of the Gregorian month and year | `false` |
| `work` in `[pomo]` | The length of a work session in minutes, 1 or more | 25 |
| `short_break` in `[pomo]` | The length of a short break in minutes, 1 or more | 5 |
| `long_break` in `[pomo]` | The length of a long break in minutes, 1 or more | 15 |
| `long_break_every` in `[pomo]` | A long break follows this number of work sessions in one day. With 0, every break is short. | 4 |
| `hide_contexts` in a view | The contexts that hide a task from the view, with or without the `@` | See the example |
| `hide_tags` in a view | The keys of the tags that hide a task from the view, with or without the `:` | See the example |

- `[next]` is the next actions, `[list]` is a plain list of tasks, and
  `[agenda]` is the agenda. [Hidden tasks](#hidden-tasks) has the rules.
- A missing file means the defaults. A setting or a table that the file
  leaves out takes its default. An empty list hides nothing.
- A setting or a table that the table above does not name is an error. A
  front end then reports the error and does not guess.
- The settings of one device, such as the editor or the colors of a
  terminal, are not in this file. Each front end keeps them outside the
  vault.

## Notes

- `notes/` contains notes. `notes/` can contain subfolders.
- `journal/` contains one note for each day, `journal/YYYY-MM-DD.md`.
  Cairn creates the journal note of a day when the day has none.
- `journal/` can contain subfolders. A note in a subfolder is a note, but
  it is not the journal note of a day, even when its name is a date.
- Only a file with a name that ends in `.md` is a note.
- Cairn ignores files and folders with names that start with a dot.

## Templates

- `notes/templates/` contains Markdown note templates. `notes/templates/`
  can contain subfolders.
- Only a file with a name that ends in `.md` is a template.
- Cairn ignores files and folders with names that start with a dot.
- Cairn does not index `notes/templates/` as notes. Templates do not appear
  in note lists, backlinks, or broken-link checks.

[Templates](note-format.md#templates) specifies the template format and
variables.

## Attachments

`attachments/` contains images and other files that notes refer to. Cairn
does not read these files. Cairn does not support attachments yet. The
[roadmap](../designs/roadmap.md) lists attachments in phase 5.

## Temporary files

To write a file, Cairn first writes a temporary file in the same folder.
If the file is a symbolic link, the folder is the folder of the file that
the link points to, which can be outside the vault. The name of the
temporary file is `.cairn-<random>.tmp`. Cairn then renames the temporary
file to the final name. A crash can leave a temporary file behind. You can
delete it.

## State outside the vault

Cairn keeps device state outside the vault, and device state is not part
of this format. Examples are the path of the vault and the editor of one
computer.
[State that belongs to one device](../designs/architecture.md#state-that-belongs-to-one-device)
lists the device state.
