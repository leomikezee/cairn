# Command reference

The `cairn` command has three groups. `cairn task` has the task commands,
`cairn note` has the note commands, and `cairn pomo` has the pomodoro
commands.

To print the same information in a terminal, run `cairn --help`,
`cairn task --help`, `cairn note --help`, or `cairn pomo --help`.

## Settings

Cairn has two settings files.

- The settings file of the vault, `cairn.toml` in the vault root, holds
  the settings that every device shares: the views, the pomodoro lengths,
  and the calendar. It syncs with the vault, so the terminal and the web
  app on every device show the same views.
- The config file of a device holds the settings of that device: the vault
  folder, the full-screen interface, the editor, the command at the end of
  a timer, and `cairn serve`.

`cairn init` writes both files with every setting. If a file exists,
`cairn init` adds the settings that the file does not have. Your values,
your comments, and the order of the file stay. Without a settings file in
the vault, Cairn uses the defaults.

A setting or a table that Cairn does not know is an error. A misspelled
name, for example `[pomodoro]`, therefore stops every command that opens a
vault with a message, and Cairn does not ignore it. A setting of the vault
in the config file is an error too. The message for a setting that the
config file does not have also says that the settings that every device
shares are in `cairn.toml` in the vault folder.

### The settings file of the vault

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

[Hidden tasks](#hidden-tasks), [Pomodoro settings](#pomodoro-settings),
and [The 干支 calendar](#the-干支-calendar) describe the settings.

### The config file of a device

The config file is `cairn/config.toml` in the config directory of the
platform. On Linux, the path is `~/.config/cairn/config.toml`.

```toml
vault = "/home/you/vault"

[tui]
mouse = true
color = true
preview_command = ""

[tui.theme]
# preset = "catppuccin-mocha"

[pomo]
on_finish = ""

[editor]
line_arg = "+{line}"

[serve]
listen = "127.0.0.1:4127"
token = ""
theme = "cairn"
mode = "auto"
```

## Vault selection

Cairn uses the first vault folder that it finds in this order:

1. The `--vault <DIR>` option.
2. The `CAIRN_VAULT` environment variable.
3. The `vault` field of the config file.

## Hidden tasks

Contexts have no meaning in the format. The settings of the views give
some of them a meaning. The keys of the five tags that have a meaning are
fixed.
[Tags that have a meaning in Cairn](../specs/todo-format.md#tags-that-have-a-meaning-in-cairn)
lists them.

Each view has a table in the settings file of the vault, with the same two
settings.

| Setting | A task is hidden from the view when |
|---|---|
| `hide_contexts` | The task has one of these contexts. Write a name with or without the `@`. |
| `hide_tags` | The task has one of these tags. Write a key with or without the `:`. The value of the tag decides how long the tag hides the task. |

[Hidden tasks](../specs/vault-format.md#hidden-tasks) in the vault format
has the rule for a value that is a date and for a value that is not a date.

| Table | View | Default `hide_contexts` | Default `hide_tags` |
|---|---|---|---|
| `[next]` | `cairn task next` | `waiting`, `someday` | `t` |
| `[list]` | `cairn task list` | None | None |
| `[agenda]` | `cairn task agenda` | `someday` | None |

- A setting that the file leaves out takes its default. An empty list
  hides nothing.
- `cairn task review` and `cairn task projects` use the `[next]` table.
- These settings change only what a view shows. They never change what
  Cairn writes to a task.
- Each setting is a list, so you can add contexts in your own language,
  for example `hide_contexts = ["waiting", "等待"]`.

With the defaults, `t:2026-12-15` defers a task. The task is not a next
action before December 15, because `t` is in `hide_tags` of `[next]`. When
the task repeats, the `t:` date moves with the due date. Another tag in
`hide_tags`, for example `start:`, hides a task too, but its date does not
move. The
[todo file format](../specs/todo-format.md#repeating-tasks) has the rules
for the dates of a repeating task.

## Pomodoro settings

The `[pomo]` table sets the timer. The lengths are in the settings file of
the vault, so every device uses the same cycle. The command at the end of
a timer is in the config file of a device, because each device has its own
programs.

| Setting | File | Meaning | Default |
|---|---|---|---|
| `work` | `cairn.toml` | The length of a work session in minutes | 25 |
| `short_break` | `cairn.toml` | The length of a short break in minutes | 5 |
| `long_break` | `cairn.toml` | The length of a long break in minutes | 15 |
| `long_break_every` | `cairn.toml` | A long break follows this number of work sessions in one day. With 0, every break is short. | 4 |
| `on_finish` | `config.toml` | The command that `cairn pomo wait` runs at the end of a timer. The message is the last argument of the command. An empty text runs no command. | Empty |

A length is 1 minute or more. Cairn refuses a settings file or a
`--minutes` option with a length of 0.

For example, this setting in the config file shows a desktop notification
on Linux:

```toml
[pomo]
on_finish = "notify-send Cairn"
```

## Editor settings

Cairn opens a file in the editor of `$VISUAL`, or of `$EDITOR` if
`$VISUAL` is not set. The `[editor]` table says how `cairn task edit`
gives the editor the line of the task.

| Setting | Meaning | Default |
|---|---|---|
| `line_arg` | The arguments that open a file at a line. `{line}` is the line number and `{file}` is the path of the file. Without `{file}`, the path follows the arguments. An empty text opens the file at its start. | `+{line}` |

The default works with vi, vim, neovim, nano, emacs, micro, and kakoune.
Other editors need another value:

| Editor | `line_arg` |
|---|---|
| Helix | `"{file}:{line}"` |
| VS Code, with `EDITOR="code --wait"` | `"-g {file}:{line}"` |
| Sublime Text, with `EDITOR="subl --wait"` | `"{file}:{line}"` |

A placeholder that Cairn does not know, such as `{row}`, is an error of the
config file.

## Web app settings

The `[serve]` table sets `cairn serve`.

| Setting | Meaning | Default |
|---|---|---|
| `listen` | The IP address and the port that the server listens on. A value in another form, such as the host name `localhost`, is an error of the config file, so it stops every command that opens a vault. The `--listen` option overrides the setting. | `127.0.0.1:4127` |
| `token` | The secret that a browser must give. An empty text is no token. The `CAIRN_TOKEN` environment variable overrides it. | Empty |
| `theme` | The look of a browser that has not chosen one: `cairn` or `material`. | `cairn` |
| `mode` | The colors of a browser that has not chosen them: `auto`, which follows the system, `light`, or `dark`. | `auto` |

A theme changes the colors, the fonts, and the shapes of the web app, and
never the layout. Each browser can choose another theme and mode under
**Appearance** on the **Settings** page of the web app. The browser keeps
the choice, and a choice that equals the setting follows the setting again.

`127.0.0.1` and `::1` reach only the computer that runs the server. Any
other address, such as `0.0.0.0` or the address of a VPN, needs a token,
because the server can read and change the whole vault. `cairn serve`
refuses to start without it. With a token, every request must give it:

- A browser gets the login page and enters the token once. The browser
  keeps it in a cookie.
- A script sends the header `Authorization: Bearer <token>`.

Use a long random token, for example the output of `openssl rand -hex 32`.
Do not put the token in a config file that other people can read, such as
one in the Nix store. Set the `CAIRN_TOKEN` environment variable instead.
A value that is not empty wins over `token` of the config file. The
`tokenFile` option of the NixOS module and of the Home Manager module sets
the variable for the service.

The web app reads the vault through a JSON API, and a script can use it
too. Each request reads the files again, so an answer shows the vault as
it is now. A date is `YYYY-MM-DD`, and the date of the server decides what
the views hide.

| Request | Answer |
|---|---|
| `GET /api/status` | The version of Cairn, the name of the vault folder, the `theme` and the `mode` of the `[serve]` table, and `login`, which is true if the server has a token |
| `GET /api/settings` | The date of the server, the 干支 setting, and the pomodoro lengths |
| `GET /api/counts` | The counts of the navigation: `{"inbox", "next", "projects", "contexts"}`, with the contexts of the next actions |
| `GET /api/lists/LIST?show=open\|completed\|all` | The tasks of `inbox`, `todo`, or `done` |
| `GET /api/next` | The next actions |
| `GET /api/tasks?q=QUERY&show=...` | The tasks that a query such as `@home +kitchen tiles` matches |
| `GET /api/projects` | The projects with their counts |
| `GET /api/projects/NAME` | The open tasks and the notes of a project |
| `GET /api/agenda?until=DATE` | The due tasks up to the date, overdue tasks included. The default is one year ahead. |
| `GET /api/days/DATE` | The tasks due and done on a day, its journal note, and its pomodoro sessions |
| `GET /api/week?date=DATE` | The seven days of the week of a date, from Monday, each one as `GET /api/days/DATE` answers it. The default is the week of today. |
| `GET /api/month?date=DATE` | The weeks of a month and the counts of its days |
| `GET /api/year?date=DATE` | The months of a year and the counts of its days |
| `GET /api/review` | The weekly review |
| `GET /api/notes/folder?path=PATH` | The folders and the notes in a folder. The default is `notes`. `new_in` is the folder for `POST /api/notes/new` here, or `null` where a new note cannot go. |
| `GET /api/notes/note?path=PATH` | A note with its text, its links, its backlinks, its projects, and its tasks. `lines` has each line after the front matter as parts: `{"kind": "text" \| "link" \| "broken", "text", "path"}`. |
| `GET /api/notes/search?q=WORDS` | The notes that contain every word |
| `POST /api/notes/preview` | The body is `{"text": "the whole text"}`. Answers `{"lines"}`, the lines of a text that is not saved, as a note has them. Changes nothing. |
| `GET /api/templates` | The names of the templates in `notes/templates/` |
| `GET /api/templates/files` | The templates, each one as `{"name", "path"}` |
| `GET /api/templates/template?name=NAME` | One template: `{"name", "path", "text"}` |
| `GET /api/timer` | The timer of the vault with the seconds that remain, the work sessions of today, and the pomodoro lengths |
| `GET /api/events` | A stream of Server-Sent Events: a `change` event after each change of a file of the vault |

Each task in an answer has `ref`, its reference with the code of its line,
such as `todo:3:k7q`, and `parts`, the parts of its line. `overdue` is
true for an open task after its due date, and `recurrence` says how a task
with `rec:` repeats: `{"interval": "1w", "text": "every 1w, from the due
date"}`. An error is `{"error": "MESSAGE"}` with a status of 400, 404, 409,
or 500. A list, a task, a note, or a template that does not exist is 404.

A change is a `POST` with a JSON body. Each one does what the command in
the last column does, with the same rules.

| Request | Body | Like |
|---|---|---|
| `POST /api/tasks/add` | `{"text": "...", "list": "inbox" \| "todo", "top": false}`. The list is the inbox by default. | `cairn task add` |
| `POST /api/tasks/done` | `{"ref": "todo:3:k7q"}` | `cairn task move REF done` |
| `POST /api/tasks/reopen` | `{"ref": "done:9:m2p"}` | `cairn task move REF todo` |
| `POST /api/tasks/edit` | `{"ref": "...", "text": "the whole new line"}` | Editing the line |
| `POST /api/tasks/move` | `{"ref": "...", "list": "inbox" \| "todo" \| "done", "top": false}` | `cairn task move` |
| `POST /api/tasks/delete` | `{"ref": "..."}` | `cairn task rm` |
| `POST /api/tasks/archive` | `{}` | `cairn task archive` |
| `POST /api/tasks/reorder` | `{"ref": "...", "to": "..."}`. The task takes the line of `to`, in the same list. | `J` and `K` in `cairn tui` |
| `POST /api/notes/new` | `{"title": "...", "folder": "projects", "template": "meeting"}`. The folder and the template are optional. | `cairn note add` |
| `POST /api/notes/folders/new` | `{"folder": "projects/kitchen"}`, a folder below `notes/`. A folder without notes shows in `GET /api/notes/folder` too. | `mkdir -p` |
| `POST /api/templates/new` | `{"name": "work/standup"}`. Creates the template with the starter text and answers `{"name", "path", "text"}`. | `cairn note template edit` |
| `POST /api/templates/save` | `{"name": "...", "base": "the text read", "text": "the whole new text"}` | Editing the template |
| `POST /api/templates/delete` | `{"name": "...", "base": "the text read"}` | Removing the file |
| `POST /api/notes/save` | `{"path": "notes/...md", "base": "the text read", "text": "the whole new text"}` | Editing the note |
| `POST /api/notes/delete` | `{"path": "notes/...md", "base": "the text read"}` | Removing the file |
| `POST /api/notes/journal` | `{"date": "2026-11-27"}`. The date is today by default. | `cairn note journal` |
| `POST /api/timer/start` | `{"ref": "todo:3:k7q", "minutes": 25}`. Both are optional. | `cairn pomo start` |
| `POST /api/timer/break` | `{"long": false, "minutes": 5}`. Both are optional. | `cairn pomo break` |
| `POST /api/timer/stop` | `{}` | `cairn pomo stop` |

A change of a task answers `{"message": "...", "task": TASK, "next": TASK}`,
with the task in its list after the change, and the next task of a
repeating task. If the line of `ref` changed after the browser read it, the
server changes nothing and answers 409. In the same way, a save or a
delete of a note or of a template answers 409 when the file no longer has
the text `base`. The server makes one change at a time.

A request of the timer answers the timer as `GET /api/timer` does, with
`messages`, the lines that `cairn pomo` prints. A start while a timer runs
answers 409. The timer is `pomodoro.state` in the vault, so the web app,
`cairn pomo`, and `cairn tui` show one timer.

The web app follows `/api/events`. After a change from another program or
another device, it reads its view again. While you read the details of
something or type, it reads only the counts and the timer, so the page
does not change while you read or type. The mark beside the timer says
`Live` while the stream works and `Reconnecting…` when the connection to
`cairn serve` is lost.

The server serves HTTP, not HTTPS. To install the app on a phone, reach the
server through a VPN or a reverse proxy that adds HTTPS, because a browser
installs a PWA only from HTTPS or from `localhost`.

### Install the web app

The web app is a PWA. A computer or a phone can install it, and it then
opens in its own window from the home screen, the dock, or the menu of
apps.

- In Chrome, Edge, and other browsers that offer it, open **Settings** in
  the web app and press **Install app**, or use the install button of the
  address bar.
- In Safari on iOS, press **Share**, then **Add to Home Screen**.

The installed app keeps a copy of its own files, so it opens without a
connection. It keeps no copy of the vault. Without a connection to
`cairn serve`, it says so, and it shows the vault again when the connection
is back.

**Settings** in the web app also asks for the permission to show a
notification at the end of each pomodoro phase, and shows the version and
the vault of the server. With a token, it has **Log out of this browser**,
which removes the cookie of the token.

The manifest, the icons, and the service worker need no token, because a
browser fetches them without its cookie. They hold no data of the vault.

## Commands without a group

| Command | Effect |
|---|---|
| `cairn init [DIR]` | Creates the vault in the folder, writes the settings file of the vault, and writes the path of the folder to the config file. Without `DIR`, the folder is the folder of `--vault` or `CAIRN_VAULT`. Without those too, the folder is the current folder. |
| `cairn skill` | Prints the skill that teaches an LLM the vault format and the commands. Does not need a vault. |
| `cairn tui` | Opens the full-screen interface. See [`cairn tui`](#cairn-tui). |
| `cairn serve [--listen ADDR]` | Serves the web app until you press Ctrl+C or the process gets SIGTERM. It prints the address to open. See [Web app settings](#web-app-settings). The web app shows the views of the full-screen interface: the inbox, the next actions, the agenda, the projects, the notes, and the review. The keys 1 to 6 open them, j and k move the selection, and a opens the capture. The web app captures tasks, marks them done, reopens, edits, moves, and deletes them, and archives. The checkbox of an open task in the inbox moves the task to the end of the todo list; the Mark done button of its details still completes it. It creates, edits, and deletes notes and templates, and creates folders and journal notes. It runs the pomodoro timer of the vault, and shows a change from another device at once. |

`cairn init` creates `inbox.txt`, `todo.txt`, `done.txt`, `cairn.toml`,
`notes/`, `notes/templates/`, and `journal/`. It keeps every file and
folder that already exists, so you can run it on a vault that has data.

## The skill

The text of the skill is part of the command, so `cairn skill` prints the
skill for the version of Cairn that you run. To install the skill for an
LLM tool, write the output to the file that the tool reads. For example,
for Claude Code:

```sh
mkdir -p ~/.claude/skills/cairn
cairn skill > ~/.claude/skills/cairn/SKILL.md
```

## List names

A command takes a list by name.

| Name | List | File |
|---|---|---|
| `inbox` | Inbox | `inbox.txt` |
| `todo` | Todo list | `todo.txt` |
| `done` | Archive | `done.txt` |

A project is not a list. A task belongs to a project through the word
`+name` in its text.

## Task references

A command takes a task as `LIST:LINE`, for example `todo:3`. The line
number starts at 1 and counts blank lines.

Every command that shows tasks prints the reference of each task with a
code of three characters at the end, for example `todo:3:k7q`. The code
comes from the text of the line. A command that gets a reference with a
code acts only if the line still has that text. If another program changed
or moved the line after the listing, the command changes nothing and says
so. List the tasks again to get the new reference.

```sh
$ cairn task list
todo:3:k7q  Order tiles +kitchen
$ cairn task move todo:3:k7q done
```

A reference without a code, such as `todo:3`, acts on the line that is on
line 3 now. A line number changes when a line above it moves, so type the
code when another program, such as a sync tool, can change the file.

Before a command writes a todo file, the command reads the file again. If
another program changed the file after the command read it, the command
writes nothing and reports the name of the file. Run the command again.

## `cairn task`

| Command | Effect |
|---|---|
| `add [-l LIST] [--top] TEXT...` | Adds a task with the current date as its creation date. `LIST` is `inbox` or `todo`, and the default is `inbox`. |
| `list [-l LIST]... [QUERY...]` | Shows the tasks of the inbox and the todo list, open and completed. `-l` names the lists to show in their place. `-l done` shows the archive. Leaves out the tasks that the `[list]` table hides. |
| `next [QUERY...]` | Shows the next actions. The next actions are the open tasks in the todo list that the `[next]` table does not hide. |
| `move TASK LIST [--top]` | Moves the task to the end of another list, or to the top with `--top`. A move to `done` completes the task. The move adds the completion mark and the date, and moves the priority into the `pri:` tag. For a repeating task, the next task takes the line of the task and the command prints it. A move out of `done` reopens the task. A move between `inbox` and `todo` keeps the mark. |
| `edit TASK` | Opens the file of the list in the editor, with the cursor on the line of the task. Waits for the editor to exit. Cairn reads the file first to check the line, and does not write it. [Editor settings](#editor-settings) says how the editor gets the line. |
| `rm TASK` | Deletes the task. |
| `archive` | Moves the completed tasks of `inbox.txt` and `todo.txt` to the end of `done.txt`. These are tasks that you or another program completed on their lines. |
| `agenda [--days N]` | Shows the open tasks that are due within `N` days, with the earliest first. The default is 7. Marks each overdue task. Leaves out the tasks that the `[agenda]` table hides. |
| `review` | Shows the groups that a weekly review needs, each with its count and its tasks, in the order of a GTD review. First to get clear: the open tasks of the inbox, and the completed tasks that are not archived yet (`cairn task archive` moves them). Then to get current: the overdue tasks, the tasks due in the next 7 days (today and the 6 days after it), the open tasks that each context and each tag of the `[next]` table hides, and the projects with no next action. Last, to look back: the tasks completed in the last 7 days (today and the 6 days before it), the latest first, also from `done.txt`. |
| `projects` | Shows each project with its number of open tasks and its number of next actions. A project comes from the open tasks of `todo.txt`. A task in the inbox does not make a project and does not count. |

To bring tasks from another todo.txt file, add its lines to the end of a
list, for example with `cat old-todo.txt >> vault/inbox.txt`. Cairn reads
any todo.txt line.

### Projects

To put a task in a project, write the word `+name` in the task. No command
creates a project.

```sh
cairn task add -l todo Order the tiles +kitchen
cairn task list +kitchen
cairn task projects
```

### Words on a task

To change the words of a task, or the order of the lines, edit the todo
file. `cairn task edit todo:3` opens `todo.txt` with the cursor on line 3.
Add or remove a word such as `+kitchen`, `@waiting`, or `due:2026-12-05`
at the end of the line.

Complete a task with `cairn task move TASK done`, not with an `x` that you
type. For a repeating task, the move adds the next task, and it moves the
priority into the `pri:` tag.

```sh
cairn task move todo:3 done          # complete the task
cairn task move done:12 todo         # reopen it
```

With the default config, a task with `@waiting`, `@someday`, or a `t:` date
in the future is not in `cairn task next`, and `cairn task review` shows
it. [Hidden tasks](#hidden-tasks) has the settings.

### Queries

`QUERY` is a list of words. A task matches when it meets every word.

| Word | A task matches when |
|---|---|
| `@name` | The task has the context `name` |
| `+name` | The task belongs to the project `name` |
| Any other word | The body of the task contains the word. Case does not matter. |

For example, `cairn task list @waiting +kitchen` shows the tasks that
have both words.

## `cairn note`

`NOTE` is the id, the file name without `.md`, the title, or an alias of a
note.

| Command | Effect |
|---|---|
| `add [--type TYPE] [-t TAG]... [--dir DIR] [--template NAME] [--no-edit] TITLE...` | Adds a note in `notes/`, prints its path, and opens the note in the editor. `--dir` names a folder below `notes/` for the note, such as `projects/kitchen`. Cairn creates the folder if it does not exist. `--template` renders a Handlebars template from `notes/templates/`, without `.md`. |
| `journal [DATE] [--no-edit]` | Opens the journal note of a day in the editor. The note is `journal/YYYY-MM-DD.md`. If the day has none, creates it first, with the date as its heading. `DATE` is `YYYY-MM-DD`, and the default is today. Prints the path of the note. |
| `list [-t TAG] [WORD...]` | Shows the id and the title of each note. With words, shows only the notes that contain every word in the title or in the text. Case does not matter. With a tag, shows only the notes that have the tag. A journal note with the date as its title shows the first line of its text in place of the title. |
| `show NOTE` | Prints the note. |
| `edit NOTE` | Opens the note in the editor. |
| `related NOTE` | Shows what belongs to the note in four groups: the notes that it links to, the notes that link to it, its projects, and the open tasks that refer to it with a `note:` tag. Each group starts with its name and its count. |
| `check` | Shows each wikilink that matches no note. |
| `template list` | Lists the Markdown note templates in `notes/templates/`. |
| `template edit NAME` | Opens the template `notes/templates/NAME.md` in the editor and prints its path. If the template does not exist, creates it first with a starter Handlebars text. `NAME` can have folders, such as `work/standup`. |

A template is a plain file, so `cat` prints one and `rm` deletes one.

To bring notes from another tool, copy their Markdown files into `notes/`,
for example with `cp -rn old-notes/. vault/notes/`. A copied note keeps its
file name, and its id is the file name unless the note already has an id.
To give ids to these notes, use the [Cairn skill](../skills/cairn/SKILL.md)
with an LLM, or edit the notes by hand.

The editor is the value of `$VISUAL`. If `$VISUAL` is not set, the editor
is the value of `$EDITOR`. If neither is set, a command that opens the
editor prints `Set $EDITOR to open files from cairn.` and exits with status
0. A command that creates a note, a journal note, or a template still
creates it first.

## `cairn pomo`

The pomodoro timer has three phases: work, a short break, and a long break.
One timer runs at a time in a vault, and every device that opens the vault
shows the same timer.

| Command | Effect |
|---|---|
| `start [TASK] [--minutes N]` | Starts a work session. `TASK` is the task that you work on, in the form `LIST:LINE` or `LIST:LINE:CODE`. |
| `break [--long] [--minutes N]` | Starts a break. With the default settings, Cairn starts a long break after every fourth work session of the day, and a short break at other times. `--long` starts a long break. |
| `status [--short]` | Shows the phase, the time that remains, and the task. `--short` prints only the time. After the end of the timer, it prints that the phase is over, for example `work is over`. If no timer is stored, it prints `no timer runs`, or nothing with `--short`. |
| `stop` | Stops the timer. A work session or a break that ran to its end goes to `pomodoro.txt`. |
| `wait` | Waits until the timer ends. Then rings the bell of the terminal and runs the `on_finish` command. It reads the clock and the timer every few seconds, so the bell rings on time after the computer sleeps. If another command or another device stops the timer, `wait` ends without the bell. If another command or another device starts a new timer, `wait` waits for the new one. A failed `on_finish` command is an error. If no timer runs, `wait` prints an error and exits with status 1. |
| `log [--days N]` | Shows the work sessions and the breaks of the last `N` days, their counts, and the total of their minutes. The default is 1, which is today. |

- A work session or a break that runs to its end goes to `pomodoro.txt` in
  the vault. It goes to the log when you run `stop`, or when you start the
  next phase.
- `start` and `break` fail while a timer runs. Run `stop` first.
- [Pomodoro log](../specs/vault-format.md#pomodoro-log) has the form of the
  log and the rules for what the log counts.

Cairn runs no background process for the timer. `start` stores the timer in
`pomodoro.state` in the vault root, and `stop` removes the file. Every other
command reads that file. The file syncs with the rest of the vault, so a
timer that you start on one device shows on the others after the sync.
[Pomodoro timer](../specs/vault-format.md#pomodoro-timer) has the form of
the file. If the file does not hold a valid timer, the commands report an
error. Delete the file to clear the timer.

To show the timer in a shell prompt or a status bar, call
`cairn pomo status --short`.

To get a notification at the end of a session, set `on_finish` and run
`wait` after `start`:

```sh
cairn pomo start todo:3 && cairn pomo wait &
```

## `cairn tui`

`cairn tui` opens the full-screen interface. The interface opens on the
Next tab.

| Part of the screen | Contents |
|---|---|
| Top row | The tabs: Inbox, Next, Agenda, Projects, Notes, and Review |
| Left | The list of the tab |
| Right | The details of the selected row. A terminal with fewer than 80 columns shows only the list, and the keys and the clicks that go to another pane do nothing there. |
| Bottom rows | The first row has the pomodoro timer, the filter, and a message about the last action. The message goes away after 3 seconds. An error starts with `!`, is bold, has the color of an overdue task, and stays until the next message. The rows below it have the keys that work now, except the keys that show only on the help screen. See [the keys in the bottom rows](#the-keys-in-the-bottom-rows). |

Each pane has a border with a title. The title of the list has the name of
the tab and the number of its tasks, notes, or projects. The number does
not count the titles in a list, such as the name of a day.

The interface needs a terminal of at least 40 columns and 10 rows. A
smaller terminal shows only a message with the size it needs. Until you
make the terminal larger, only `q` and Ctrl+C work, and the mouse does
nothing, so that no key acts on rows that you cannot see.

### The details pane

The details pane shows the selected row of the list. You can give it the
focus and work in it. The border of the pane that has the focus is bold.

| The list shows | The details pane has these rows to select |
|---|---|
| A task | Each project of the task, and the note of the task |
| A project | Each open task of the project, and each note of the project |
| A note | Each note that the note links to, each note that links to it, each project of the note, and each open task that refers to the note. Each of them shows once, also when the note links to it in more than one way. |
| A folder | Each folder and each note in the folder |
| A day of a grid | Each task that is due or was completed on the day, and the journal note |

| Key | Action |
|---|---|
| `o` | Gives the focus to the next pane of the tab. The round is the list, the preview of a note, the details pane, and the first column of the Notes tab. A pane that does not show, or that has nothing to select, is not in the round. |
| `l`, Right | In a list, gives the focus to the pane at the right: the preview of a note, or else the details pane. On a note in the folders of the Notes tab, it does the same, because a note has no folder to open. A folder, a grid of days, and the day view and the week view use the key for their own action. |
| `h`, Left | In the preview or the details pane, gives the focus back to the list |
| `O` | Gives the focus to the pane before. From a pane next to the list, `o` or `O` gives the focus back to the list. |
| Enter | From the list and from the preview, gives the focus to the next pane. In a grid of days and on a folder, Enter opens the day or the folder. |
| `j`, `k` | Move the selection in the pane that has the focus. In the details pane, the selection steps over the lines that are not tasks, notes, folders, or projects. The preview of a note has no selection, so `j` and `k` scroll it. |
| `e`, `x`, `X`, `d`, `p`, `m`, `M` | Work on the selected task of the details pane, as in a list. `J` and `K` work only in the list, because they follow the order of the file. |
| Enter | In the details pane, goes to the selected note or folder in the Notes tab, or to the selected project in the Projects tab |

With the mouse, a click on a row of the details pane selects it, and a
second click on it does the action of Enter. A click on the border of a
pane, or on a place of the pane without a row, only gives the pane the
focus. The line where two panes meet is for the drag that moves the line,
so a click there does not change the focus.

The details pane does not wrap a long line. It cuts the line at the border.

### The preview of a note

While the list shows a note, the place of the details pane has two panes,
one above the other.

| Pane | Contents |
|---|---|
| Preview | The built-in preview shows the title, the type, the tags, and the text of the note as it is in the file. A long line goes on in the next row. A program of your choice can print the preview instead. |
| Related | The things that belong to the note. This pane is the details pane, so you can give it the focus and work in it. |

Both panes can have the focus. `o` goes from the list to the preview, and
then to the Related pane. A click on a pane gives it the focus.

In the preview, `j` and `k` scroll by one line. The mouse wheel scrolls
the preview too, also while another pane has the focus. The preview starts
at the top again when you select another note.

A preview with more rows than its pane has a scrollbar on its right
border. A preview that fits in its pane has no scrollbar, and it does not
scroll.

The Related pane shows these things that belong to a note:

- The notes that the note links to, and the notes that link to it.
- The open tasks that refer to the note with a `note:` tag.
- The projects of those tasks, and each project whose name is a tag of
  the note.

#### A program for the preview

The `preview_command` setting of the `[tui]` table names a program that
prints the preview. The interface runs the program on the file of the
selected note and shows what the program prints, with its colors.

```toml
[tui]
preview_command = "bat --color=always --style=plain --paging=never"
```

- The program must print the note and stop. A program that waits for keys
  does not work in a pane. Use the mode of the program that only prints.
  The interface stops a program that runs longer than 3 seconds, and shows
  a message and the text of the note.
- Most programs print no colors when their output is not a terminal. Add
  the option that forces the colors, such as `--color=always`.
- Spaces separate the words of the command. To put a space in one word,
  put the word in quotes, as in `--title "My note"`. Cairn runs the program
  directly and not in a shell, so a pipe or a variable has no meaning. For
  those, name a script. The `on_finish` setting and the editor in `$VISUAL`
  or `$EDITOR` follow the same rules.
- The path of the note is the last argument. To put the path at another
  place, write `{path}` there.
- `{width}` is the number of columns of the preview. The `COLUMNS`
  environment variable has the same number, for a program that wraps its
  lines to it.
- The program runs when you select a note, and again when the note or the
  width of the pane changes. It runs beside the interface, so a slow
  program does not slow the keys. Until it ends, the pane shows the
  built-in preview, or, after a change of the width, the last preview of
  the same note. The interface keeps the previews of the last notes, up to
  64 previews and 8 MiB. When you go back to one of those notes, its
  preview shows at once.
- If the program cannot run or fails, the preview shows the reason and
  then the text of the note.

### The keys in the bottom rows

The bottom rows are the one place for the keys. Two keys that undo each
other share one entry. For example, `x/X done` completes a task and
reopens it, and `o/O pane` goes to the next pane and to the pane before.
The timer shows `p start timer` while no timer runs, and `P stop timer`
and `b break` while one does. In the Agenda tab, `[/]` goes one step
earlier and later, and the word after it is the size of the step:
`[/] day`, `[/] week`, `[/] month`, or `[/] year`.

The bottom rows show only the keys that can do something now. For example,
the keys for a task show only while a task is selected, and the key that
opens a folder shows only on a folder. The keys change with the tab, the
view of the Agenda tab, the pane that has the focus, the selected row, and
an open question. The keys take at most 4 rows.

To save room, some keys work but show only on the help screen (`?`):

- the tab keys (Tab, `1` to `6`), `r` reload, `,` config, and `;` vault settings
- `o/O` where `h` and `l` already show a pane to go to
- Enter where it only goes to the next pane
- Esc where `h` already goes to the folder above
- `M` on a task of the inbox, where `m` shows
- `A` outside the Inbox, Next, and Review tabs
- `n`, `N`, `t`, and `T` outside the Notes tab
- Ctrl+N outside the Agenda tab
- `p` while a timer runs, and `P` and `b` while no timer runs

### Tabs and keys

The inbox, the next actions, and the review together show every open task.
The review shows the tasks that the next actions hide.

| Tab | Rows |
|---|---|
| Inbox | The tasks in the inbox |
| Next | The next actions, as `cairn task next` shows them |
| Agenda | The tasks by their due dates, in five views: a schedule, a day, a week, a month, and a year. See [the views of the Agenda tab](#the-views-of-the-agenda-tab). |
| Projects | Each project with its number of open tasks and next actions. The details pane shows the open tasks of the project and its notes. A note belongs to a project if it has a tag with the name of the project, or if an open task of the project refers to it with a `note:` tag. |
| Notes | The folders and the notes of one folder. A folder without notes shows too, with the count 0. With a filter, the id and the title of each note that matches, from every folder. |
| Review | The lists of `cairn task review`: a title with a count for each group, and the tasks or the projects of the group below it. The keys for a task work on a task row. |

| Key | Action |
|---|---|
| `j`, Down | Selects the next row |
| `k`, Up | Selects the previous row |
| `1` to `6` | Opens the tab with that number |
| Tab | Opens the tab at the right |
| Shift+Tab | Opens the tab at the left |
| `a` | Asks for the text of a new task and adds it to the inbox |
| `e` | Asks for the new line of the selected task, filled in with the line as it is in the file. In the interface, `e` is the one way to change the text, priority, projects, contexts, and tags of a task, such as `due:`. On a note, opens the note in the editor that `$VISUAL` or `$EDITOR` names. The interface leaves the screen to the editor, and comes back and reads the vault again when the editor ends. |
| `x` | Completes the selected task and moves it to the end of `done.txt`. The next task of a repeating task takes its line. |
| `X` | Reopens the selected completed task. A task of `done.txt` goes to the end of the todo list. The views of the Agenda tab show the tasks that were completed on a day. |
| `d` | Deletes the selected task after you press `y`. The question shows the text of the task. |
| `J`, `K` | Moves the selected task in its file to the place of the row below it or above it. Works in the Inbox tab and the Next tab. The other tabs are not in the order of the file. To move a task that the next actions hide, use `cairn task edit`. |
| `m` | Moves the selected task from the inbox to the end of the todo list |
| `M` | Asks for the list that the selected task moves to. Press `i` for the inbox, `t` for the todo list, or `x` for `done.txt`. The task goes to the end of that list. A move to `done.txt` completes the task, and a move out of it reopens the task. The key of the list that the task is in has no action there, so it cancels like any other key. |
| `A` | Moves every completed task of the inbox and of the todo list to the end of `done.txt`, as `cairn task archive` does. Works in every tab. The bottom rows show it in the Inbox, Next, and Review tabs. |
| `n` | Asks for the title of a new note, creates the note, and opens it in the editor. In the Notes tab, the note goes in the shown folder. In the other tabs, it goes in `notes/`. |
| `N` | Asks for the name of a new folder and creates it where `n` puts a note: in the shown folder of the Notes tab, or in `notes/` from the other tabs. The input line names that folder. A name such as `projects/kitchen` creates the folders inside each other. The Notes tab then shows the new folder. |
| `t` | Opens a picker of the Handlebars templates in `notes/templates/`, then asks for the title, creates the note from the template, and opens it in the editor. |
| `T` | Asks for a template name and opens the template `notes/templates/NAME.md` in the editor. If the template does not exist, creates it first with a starter Handlebars text, as `cairn note template edit` does. |
| Ctrl+N | Opens the journal note of the day in the editor, creating it first if the day has none. The day is the day of a dated Agenda view, or today elsewhere. |
| `,` | Opens the config file of this device in the editor and reloads its settings when the editor exits. The interface reads the settings file of the vault by itself when it changes. |
| `;` | Opens `cairn.toml`, the settings file of the vault, in the editor, and reads the settings and the vault again when the editor exits. If the file is not valid, the interface keeps the previous settings and shows the error in the status line. |
| `/` | Asks for a filter. The words work as in `cairn task list`: `@home +kitchen tiles`. The filter stays when you change the tab. |
| `p` | Starts a work session on the selected task |
| `b` | Starts a break |
| `P` | Stops the timer |
| `r` | Reads the vault and its settings file again. The interface also does this by itself. |
| `?` | Opens the help in a panel in the middle of the screen. It lists every key that works now, also the keys that the bottom rows leave out, such as the arrow keys and Shift+Tab. If the keys do not fit on the screen, `j`, `k`, the arrow keys, and the mouse wheel scroll the panel. Esc, Enter, `q`, `?`, or a click closes it. Other keys do nothing while it is open. |
| Esc | Goes back one level: it removes the filter, then gives the focus back to the list, then goes to the folder above in the Notes tab. Esc never quits. With nothing to go back from, the status line says that `q` quits. |
| `q` | Quits |
| Ctrl+C | Quits, also while the input line or a question is open. The other keys of this table work without Ctrl and Alt. For example, Ctrl+X does not complete a task. |
| Ctrl+Z | Stops the interface and gives the terminal back to the shell, in every mode. `fg` brings the interface back. Works only on Unix. |

A paste goes into the input line at the cursor, for example after `a` or
`/`. The input line has one line, so each line break of the pasted text
becomes a space, and a paste of more than 4096 characters is cut. Without
an open input line, a paste does nothing. Its characters never act as
keys.

While the bottom row asks for text, Enter accepts the text and Esc cancels.
The arrow keys, Home, End, Backspace, and Delete edit the text.

### The folders of the Notes tab

Cairn does not prescribe how you file your notes. A note can be in any
folder below `notes/`, and the Notes tab shows the folders as they are.
The tab opens in `notes/`, which is the top folder of the tab.

A wide terminal shows three columns.

| Column | Contents |
|---|---|
| First | The folder above, with the shown folder in bold. Empty in `notes/`, which has no folder above it. |
| Second | The folders and then the notes of the shown folder. A folder shows the number of notes in it and below it. |
| Third | The preview of the selected note, or the contents of the selected folder |

A terminal with fewer than 80 columns shows only the second column. A
folder without notes does not appear.

| Key | Action |
|---|---|
| `l`, Right, Enter | Opens the selected folder |
| `h`, Left, Backspace | Goes to the folder above. Does nothing in `notes/`. |

A click on the selected folder opens it.

The journal notes are in `journal/`, which is beside `notes/` and not
below it. The tab shows `journal/` when you go to a journal note from
another place, for example with Enter on a journal row of the Agenda tab.
From `journal/`, `h` goes to `notes/`. A filter finds the journal notes
too.

The first column can have the focus too. Press `o` or `O` until its
border is bold, or click one of its rows. Then `j` and `k` move the
selection in it, and `l`, Right, or Enter opens the selected row. A folder
becomes the shown folder, and a note becomes the selected note of the
folder above. A second click on the selected row opens it too.

### The views of the Agenda tab

The Agenda tab has five views. A bar below the tabs shows their names, and
the tab opens with the schedule.

| View | Contents |
|---|---|
| Schedule | The list of the open tasks that are due within 30 days, and the overdue tasks, in the order of the dates |
| Day | For the selected day: the tasks that are due, the tasks that were completed on that day, the journal note, and the pomodoro sessions |
| Week | The same for each day of the week of the selected day, from Monday to Sunday |
| Month | A grid of the days of the month of the selected day |
| Year | A grid of the days of each month of the year of the selected day |

The views show only the journal note of a day, `journal/YYYY-MM-DD.md`,
if it exists. They do not show other notes.

A journal note shows as its title. The note that Ctrl+N creates has the date
as its title, and the day is already on the screen. Such a note shows as
the first line of its text below the heading. If the note has no text yet,
it shows as the word `journal`.

A task that was completed on a day shows as its whole line, which starts
with an `x` and the date. The line is dim. A task that Cairn completed is
in the archive, so its reference names `done`. A task that you completed in
an editor stays in its list until `cairn task archive` moves it, so its
reference can name the todo list.

In the schedule, the day view, and the week view, each task is a row, and
the keys for a task work on it: `x`, `X`, `e`, `d`, and `p`. The day view
and the week view open with the first task selected. A journal note is a
row too, and the details pane shows the note.

The month view and the year view are grids of days. They have no task
rows in the grid. To work on the tasks of a day, select the day and press
`o`. The details pane then has the focus, and its tasks are rows. You can
also press Enter until the day view opens.

| Key | Action |
|---|---|
| `v`, `V` | Opens the next view, or the view before |
| `[`, `]` | Goes one step earlier or later. A step is a day in the day view, a week in the week view, a month in the month view, and a year in the year view. |
| `h`, `l`, Left, Right | In the day view and the week view, the same as `[` and `]`. In a grid, selects the day before or the next day. |
| `j`, `k`, Down, Up | In a grid, selects the day one week later or one week before. In the other views, selects the next row or the previous row. |
| `.` | Selects today |
| Ctrl+N | Opens the journal note of the day in the editor, and creates the note first if the day has none. The day is the day of the view. In the schedule and in the other tabs, the day is today. |
| Enter | In a grid, opens the view with more detail: the month from the year, and the day from the month |

| Mouse | Action |
|---|---|
| A click on the name of a view | Opens the view |
| A click on a day of a grid | Selects the day |
| A click on the selected day of a grid | Opens the view with more detail |

A grid takes 65 percent of the width, and the details pane shows the
selected day. In a grid, the selected day is reversed, today is bold and
underlined, and a dot follows each day that has something. The week starts
on Monday, and the names of the weekdays have three letters and their own
color.

The month grid grows with the terminal. When a day can be 12 columns wide
and 2 rows high, the grid draws a border around each day, with the number
of the day in the top border. A day of that size needs a terminal of about
130 columns and 20 rows. Two days that are next to each other share one
line of their borders. The border of the selected day stands out. Inside
the border, the grid shows the contents of the day:

- The first line is the number of tasks that are due, such as `2 tasks`.
  The grid does not show the texts of the tasks. The details pane and the
  day view show them.
- The next line is the number of tasks that were completed on the day,
  such as `2 done`.
- The next lines have the projects of the tasks of both lines, one
  project on each line, such as `+garden` and then `+kitchen`. Each
  project shows once.
- A line that starts with `#` is the journal note.
- The last line is the number of pomodoro work sessions that ran to their
  end, such as `4 pomodoros`. A break does not count.
- If a day has more lines than rows, its last row shows how many lines do
  not fit.

The year grid draws a border around each month, with the name of the month
(its month pillar in the 干支 calendar) in the top border. The border of
the month of the selected day stands out. The grid shows up to 4 months
in a row, and a month is 30 columns wide. If the 12 months do not fit, the
grid scrolls to the month of the selected day.

### The 干支 calendar

Set `ganzhi = true` in the `[calendar]` table of the settings file of the
vault, `cairn.toml`, to show the 干支 calendar in the Agenda tab. The
default is `false`.

```toml
[calendar]
ganzhi = true
```

With the 干支 calendar:

- The month view shows one 干支 month. A 干支 month runs from the day of
  a 节 to the day before the next 节. The 12 节 are 立春, 惊蛰, 清明,
  立夏, 芒种, 小暑, 立秋, 白露, 寒露, 立冬, 大雪, and 小寒. The title
  names the year pillar and the month pillar, such as `丙午年 己亥月`,
  and the Gregorian dates.
- The year view shows the 12 干支 months of one 干支 year. A 干支 year
  starts at 立春 and ends on the day before the next 立春. The border of
  each month names its month pillar, and the frame names the year pillar.
- The day view, the week view, and the schedule show the day pillar. The
  details pane of a day shows all three pillars and the lunar date, such
  as `Friday 27 November 2026 (today) · 丙午年 己亥月 乙巳日 · 农历十月十九`.
- The month grid shows the day pillar after the number of the day, such
  as `27 乙巳`. The year grid keeps the number and the mark, because 12
  month blocks need the width.
- `[` and `]` go one 干支 month in the month view and one 干支 year in
  the year view. The selected day keeps its place in the month. A day that
  the new month does not have becomes its last day.
- The solar terms use China Standard Time, as the 干支 calendar usually
  does. A day changes at midnight.
- The 干支 calendar covers the 干支 years 1583 through 3000. For another
  date, the Agenda tab shows the Gregorian calendar.

The calculation uses the `tyme4rs` crate, which is based on the Shou Xing
astronomical calendar (寿星天文历).

### Changes from other programs

The interface watches the vault folder. When another program changes a
todo file or a note, the interface reads the file again and shows a
message. When the settings file of the vault changes, the interface reads
it and the whole vault again. The selection stays on the same task, also
when the task is on another line after the change. If the operating system
cannot watch the folder, press `r`.

The interface has the same write check as the commands. If another program
changed a todo file that an action writes, the interface does not write. It
shows the new lists and a message, and you do the action again.

### The mouse

A list with more rows than its pane has a scrollbar on its right border.

| Mouse | Action |
|---|---|
| A click on a tab name | Opens the tab |
| A click on a row | Selects the row |
| The wheel over a list | Scrolls the list by 3 rows, if the list has more rows than its pane. The selected row stays as it is, so it can go out of view. A key that moves the selection brings the list back to the selected row. |
| The wheel over the preview of a note | Scrolls the preview by 3 lines, if the preview has more rows than its pane |
| A click or a drag on a scrollbar | Scrolls the list or the preview to that place. The drag goes on while the button is down, also when the mouse leaves the scrollbar. A click on an arrow scrolls one row. The selected row and the focus stay as they are. |
| A drag of the line between two panes | Moves the line, so that one pane gets wider and the other narrower. The line stops before a pane gets narrower than a tenth of the screen. Where the list has a scrollbar, drag the left border of the next pane instead. |
| A drag of a task to another row | Moves the task in its file to the place of that row, when the button goes up. While you drag, the row under the mouse is bold and underlined. The drag works in the Inbox tab and the Next tab, where `J` and `K` work. A task moves only in its own list. |
| A click on a key in the bottom rows | Does what the key does. In an entry with two keys, such as `x/X done`, a click on one of the keys does that key, and a click on the word does the first key. |

The lists, the grids of the Agenda tab, and the columns of the Notes tab
each keep their own places for the lines between the panes. The interface
does not store those places, so each line is at its default place again
when the interface starts.

While the interface reads the mouse, the terminal does not select text
with a drag. To select text, hold Shift and drag. In tmux, the mouse works
only with `set -g mouse on` in the tmux config.

### The settings of the interface

The `[tui]` table of the config file has these settings.

| Setting | Meaning | Default |
|---|---|---|
| `mouse` | The interface reads the mouse | `true` |
| `color` | The interface uses colors | `true` |
| `preview_command` | The command that prints the preview of a note. See [the preview of a note](#the-preview-of-a-note). | Empty, for the built-in preview |

The `[calendar]` table of the settings file of the vault has the `ganzhi`
setting. See [the 干支 calendar](#the-干支-calendar).

### The colors

The interface marks the parts of a task line and the parts of the screen
with colors and with bold, dim, underlined, and reversed text.

Each color has one purpose. The colors that can show on one line of a
task are all different, so each one means one thing there.

Without a preset, the interface uses the 16 colors of the terminal, so it
follows the theme of the terminal, and no two purposes share a color:

| Purpose | Setting | Color without a preset |
|---|---|---|
| A `+project` | `project` | `cyan` |
| An `@context` | `context` | `magenta` |
| A note and a folder | `note` | `blue` |
| The priority `A` | `priority_a` | `red` |
| The priority `B` | `priority_b` | `yellow` |
| The priority `C` | `priority_c` | `green` |
| A due date before today | `overdue` | `lightred` |
| A due date of today | `due_today` | `lightyellow` |
| The border of the pane that has the focus | `border` | `lightblue` |
| A key in the bottom rows | `key` | `lightcyan` |
| The timer in a work session | `timer_work` | `lightmagenta` |
| The timer in a break | `timer_break` | `lightgreen` |
| The name of a weekday in a grid of days | `weekday` | `208`, an orange from the 256 colors |

The `preset` setting of the `[tui.theme]` table sets the colors of a known
theme instead:

```toml
[tui.theme]
preset = "catppuccin-mocha"
```

A preset sets only the colors of the text. The background is the one of
your terminal, so pick the preset of the theme that your terminal uses.
The colors are true colors, so the terminal needs true color.

| Preset | The colors for each purpose |
|---|---|
| `catppuccin-latte`, `catppuccin-frappe`, `catppuccin-macchiato`, `catppuccin-mocha` | Project teal, context mauve, note blue, priorities red, yellow, and green, overdue maroon, due today peach, border lavender, key sapphire, work timer pink, break timer sky, weekday flamingo |
| `solarized-dark`, `solarized-light` | Project cyan, context magenta, note blue, priorities red, yellow, and green, overdue orange, due today violet, border blue, key cyan, work timer magenta, break timer green. The weekdays have the tone for emphasis: base1 on dark, base01 on light. |
| `gruvbox-dark` | The bright colors for a task: project aqua, context purple, note blue, priorities red, yellow, and green, overdue orange. Due today neutral yellow. The neutral colors for the screen: border blue, key aqua, work timer purple, break timer green, weekday orange. |
| `gruvbox-light` | The faded colors for a task: project aqua, context purple, note blue, priorities red, yellow, and green, due today orange. Overdue neutral red. The neutral colors for the screen, as in `gruvbox-dark`. |
| `nord` | Project nord8, context nord9, note nord10, priorities nord11, nord13, and nord14, overdue nord12, due today nord15, border nord8, key nord7, work timer nord15, break timer nord14, weekday nord12 |
| `dracula` | Project cyan, context purple, note purple, priorities red, yellow, and green, overdue pink, due today orange, border purple, key cyan, work timer pink, break timer green, weekday orange |

Solarized, Nord, and Dracula have fewer colors than the interface has
purposes. In those presets, two purposes that never show on the same line
can share a color.

The other things have no color:

| Thing | Style |
|---|---|
| The reference of a task, such as `todo:12` | Dim. The references of a list have one width, so the texts of the tasks start in one column. |
| A priority, a due date before today, and a due date of today | Bold, with their color |
| A priority below `C` | Bold and dim |
| A `key:value` tag that is not a near due date | Dim |
| A completed task | Dim. Its projects and its contexts keep their colors. |
| A pomodoro session below a day | Dim. The projects and the contexts of its task keep their colors. |
| The numbers in a row of the Projects tab | Dim. Only the name of the project has the color. |
| The title of a group, in a list and in a details pane | Bold |
| A line of the details of a task | A dim label, and the styles of a task for the words after it |
| The border of a pane without the focus | Dim |
| The word for the action of a key in the bottom rows | Dim |
| The filter in the bottom rows | Bold |
| Today in a grid of days | Bold and underlined |
| The selected row, the selected day, the open tab, and the open view | Reversed |
| The text of a note in the built-in preview | Plain. The title is bold, and the type and the tags are dim. |
| The preview from another program | The colors and the styles of the program. The `[tui.theme]` table does not change them. Without colors, the text keeps its bold, italic, and underlined parts. |

A task, a project, a context, and a tag look the same in every pane: in
the list of each tab, in each view of the Agenda tab, and in each details
pane.

The `[tui.theme]` table can also set the color of each purpose. A color
that the table sets wins over the color of the preset, so set only the
colors that you want to change. You can give two settings one color.
Then that color has two purposes on your screen.

An older `cairn init` wrote every color into the table. Those colors win
over the preset, so a new preset changes nothing until you delete them.

A color is one of these values:

- The name of one of the 16 colors of the terminal: `black`, `red`,
  `green`, `yellow`, `blue`, `magenta`, `cyan`, `gray`, `darkgray`,
  `lightred`, `lightgreen`, `lightyellow`, `lightblue`, `lightmagenta`,
  `lightcyan`, and `white`. The terminal decides how each name looks, so
  these colors follow the theme of your terminal.
- A number from `0` to `255`, for one of the 256 colors.
- A color as `#rrggbb`, for a terminal with true color.

`cairn` reports an error if a value is not a color.

To turn the colors off, set `color = false`, or set the `NO_COLOR`
environment variable to a value that is not empty. Without colors, the
interface still uses bold, dim, and reversed text.
