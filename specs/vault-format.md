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
  someday.txt
  done.txt
  <project>.todo.txt
  notes/
  journal/
  attachments/
```

All text files are UTF-8.

## Todo lists

A todo list is a todo.txt file directly in the vault root.

| File | List | Contents |
|---|---|---|
| `inbox.txt` | Inbox | Captures that you have not processed |
| `todo.txt` | Next actions | Actions that belong to no project |
| `<project>.todo.txt` | Project list | The actions of one project |
| `someday.txt` | Someday list | Things that you have not committed to |
| `done.txt` | Archive | Completed tasks |

- The inbox, the next actions, the someday list, and the archive always
  exist. A missing file is an empty list. Cairn creates the file on the
  first write to the list.
- Any other file in the vault root with a name that ends in `.todo.txt` is
  a project list. The project name is the file name without `.todo.txt`.
  For example, `kitchen-renovation.todo.txt` is the list of the project
  `kitchen-renovation`.
- A project name is not empty and does not start with a dot. A project name
  contains no whitespace, no control characters, no `/`, and no `\`.
- A file with a name that breaks these rules is not a project list.
- Cairn does not read or change any file in the vault root that is not a
  todo list.

### Project membership

A task belongs to a project in either of these cases:

- The task is in the project list of that project.
- The task contains the word `+<project>`.

A task in a project list does not need the word `+<project>`.

Cairn adds `+<project>` to a task that leaves its project list. A task
leaves its project list in these cases:

- You archive the completed task to `done.txt`.
- You move the task to another list.

### Order of lines

The order of lines in a todo list belongs to you.

- Cairn does not re-sort a todo list. Sorted and filtered displays do not
  change the file.
- A line changes position only when you move the line.
- A new task goes to the end of its list. On request, Cairn puts the new
  task at the top.
- When you complete a task, Cairn changes the line in place.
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
