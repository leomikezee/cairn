# Vault format

A vault is one folder. This document lists the files that Cairn reads and
writes in a vault. Two other documents describe the contents of the files:
[Todo file format](todo-format.md) and [Note format](note-format.md).

This is version 1, a draft. The format can change until the first release.

## Layout

```
vault/
  inbox.txt
  todo.txt
  done.txt
  notes/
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
- Cairn does not read or change any other file in the vault root.

Words in a task say what the task belongs to. The
[Todo file format](todo-format.md) specifies each word.

| Word | Meaning |
|---|---|
| `+name` | The task belongs to the project `name` |
| `@name` | The task has the context `name` |

### Projects

A project has no file. A task belongs to the project `name` if the task
contains the word `+name`. A task can belong to more than one project.

A project exists while an open task in `todo.txt` has its word. To record
more about a project, write a note.

### Contexts

A context is the word `@name` in a task. The format gives no meaning to any
context. You choose the names, for example `@phone`, `@home`, `@waiting`,
or `@someday`.

### Hidden tasks

The format gives no meaning to any context, and no tag hides a task. A
front end can hide tasks from a view, such as the next actions or the
agenda. For each view, the front end has two settings:

- The contexts that hide a task. A task with one of these contexts is
  hidden.
- The tags that hide a task. If the value of the tag is a date, the tag
  hides the task until that date. On that date and after it, the tag hides
  nothing. If the value is not a date, the tag hides the task always.

These settings belong to the front end and are not part of the vault. The
[command reference](../docs/command-reference.md#hidden-tasks) lists the
settings of the `cairn` command and their defaults.

A defer date is a date in a tag that hides a task from the next actions.
With the default settings of the `cairn` command, the tag is `t:`.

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
- When you complete a task, or add or remove a word, Cairn changes the
  line in place.
- When you archive, Cairn moves each completed task to the end of
  `done.txt`.
- A sync merge keeps the order. The [sync design](../designs/sync.md)
  describes the merge.

## Notes

- `notes/` contains notes. `notes/` can contain subfolders.
- `journal/` contains one note for each day. The file name is
  `YYYY-MM-DD.md`.
- Only a file with a name that ends in `.md` is a note.
- Cairn ignores files and folders with names that start with a dot.

## Attachments

`attachments/` contains images and other files that notes refer to. Cairn
does not read these files. Cairn does not support attachments yet. The
[roadmap](../designs/roadmap.md) lists attachments in phase 8.

## Temporary files

To write a file, Cairn first writes a temporary file in the same folder.
The name of the temporary file is `.cairn-<random>.tmp`. Cairn then renames
the temporary file to the final name. A crash can leave a temporary file
behind. You can delete it.

## State outside the vault

Cairn keeps device state outside the vault. Device state is not part of
this format. Device state includes these items:

- The path of the vault to open.
- A pomodoro timer that is in progress.
- The base copies that the sync engine keeps.
