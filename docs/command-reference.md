# Command reference

The `cairn` command has three groups. `cairn task` has the task commands,
`cairn note` has the note commands, and `cairn pomo` has the pomodoro
commands.

To print the same information in a terminal, run `cairn --help`,
`cairn task --help`, `cairn note --help`, or `cairn pomo --help`.

## Vault selection

Cairn uses the first vault folder that it finds in this order:

1. The `--vault <DIR>` option.
2. The `CAIRN_VAULT` environment variable.
3. The `vault` field of the config file.

The config file is `cairn/config.toml` in the config directory of the
platform. On Linux, the path is `~/.config/cairn/config.toml`.

```toml
vault = "/home/you/vault"

[tags]
due = ["due"]
rec = ["rec"]
pri = ["pri"]
note = ["note"]

[tui]
mouse = true

[pomo]
work = 25
short_break = 5
long_break = 15
long_break_every = 4
on_finish = ""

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

`vault` is the vault folder. `cairn init` writes the file with every
setting.

No context and no tag has a meaning in the code of Cairn. The config file
is the only place that gives one a meaning.

## Tag keys

The `[tags]` table names the tags that have a meaning. Each setting is a
list of keys, so you can add keys in your own language.

| Setting | Meaning of the tag | Default |
|---|---|---|
| `due` | The due date of a task. `cairn task agenda` uses it. | `due` |
| `rec` | The interval of a repeating task | `rec` |
| `pri` | The priority of a completed task | `pri` |
| `note` | The id of the note that a task refers to | `note` |

- Cairn reads the first key of the list that a task has.
- When Cairn writes a tag, it changes the key that the task already has. If
  the task has none of the keys, Cairn writes the first key of the list.
- Write a key with or without the `:`. A key starts with a letter and
  contains no spaces.
- A setting that the file leaves out takes its default. An empty list turns
  the meaning off. For example, with `pri = []`, a completed task does not
  keep its priority.

For example, with these settings, both `due:2026-12-01` and
`截止:2026-12-01` are due dates, and Cairn writes `截止:` on a task that has
neither:

```toml
[tags]
due = ["截止", "due"]
rec = ["重复", "rec"]
```

The contexts in `hide_contexts` are lists too, so the same works there, for
example `hide_contexts = ["waiting", "等待"]`.

## Hidden tasks

Each view has a table with the same two settings.

| Setting | A task is hidden from the view when |
|---|---|
| `hide_contexts` | The task has one of these contexts. Write a name with or without the `@`. |
| `hide_tags` | The task has one of these tags. Write a key with or without the `:`. If the value of the tag is a date, the tag hides the task only until that date. |

| Table | View | Default `hide_contexts` | Default `hide_tags` |
|---|---|---|---|
| `[next]` | `cairn task next` | `waiting`, `someday` | `t` |
| `[list]` | `cairn task list` | None | None |
| `[agenda]` | `cairn task agenda` | `someday` | None |

- A setting that the file leaves out takes its default. An empty list
  hides nothing.
- `cairn task review` and `cairn task projects` use the `[next]` table.
- When you complete a repeating task, the tags in `hide_tags` of `[next]`
  move with the due date. The [todo file format](../specs/todo-format.md#repeating-tasks)
  has the rules.

With the defaults, `t:2026-12-15` defers a task: the task is not a next
action before December 15. To use another tag, for example `start:`, put
`start` in `hide_tags`.

## Pomodoro settings

The `[pomo]` table sets the timer.

| Setting | Meaning | Default |
|---|---|---|
| `work` | The length of a work session in minutes | 25 |
| `short_break` | The length of a short break in minutes | 5 |
| `long_break` | The length of a long break in minutes | 15 |
| `long_break_every` | A long break follows this number of work sessions in one day. With 0, every break is short. | 4 |
| `on_finish` | The command that `cairn pomo wait` runs at the end of a timer. The message is the last argument of the command. An empty text runs no command. | Empty |

For example, this setting shows a desktop notification on Linux:

```toml
[pomo]
on_finish = "notify-send Cairn"
```

## Commands without a group

| Command | Effect |
|---|---|
| `cairn init [DIR]` | Creates the vault in the folder and writes the path of the folder to the config file. The default folder is the current folder. |
| `cairn skill` | Prints the skill that teaches an LLM the vault format and the commands. Does not need a vault. |
| `cairn tui` | Opens the full-screen interface. See [`cairn tui`](#cairn-tui). |

`cairn init` creates `inbox.txt`, `todo.txt`, `done.txt`, `notes/`, and
`journal/`. It keeps every file and folder that already exists, so you can
run it on a vault that has data.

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
number starts at 1 and counts blank lines. Every command that shows tasks
prints the reference of each task.

A line number changes when a line above it moves. Run a command that shows
the tasks again before you use an old reference.

## `cairn task`

| Command | Effect |
|---|---|
| `add [-l LIST] [--top] TEXT...` | Adds a task with the current date as its creation date. The default list is the inbox. |
| `list [-l LIST]... [--all \| --done] [QUERY...]` | Shows the open tasks. `--all` adds the completed tasks, and `--done` shows only the completed tasks. Leaves out the tasks that the `[list]` table hides. |
| `next [QUERY...]` | Shows the next actions: the open tasks in the todo list that the `[next]` table does not hide. |
| `inbox` | Shows each capture in the inbox and asks for its destination. |
| `done TASK...` | Completes the tasks. For a repeating task, adds the next task on the following line. |
| `reopen TASK` | Reopens a completed task. |
| `move TASK LIST [--top]` | Moves the task to another list. |
| `tag TASK WORD...` | Adds words to the task. A word is a `+project`, an `@context`, or a `key:value` tag. A tag that the task already has gets the new value. |
| `untag TASK WORD...` | Removes words from the task. A word is a `+project`, an `@context`, or a tag key such as `due`. |
| `reorder TASK LINE` | Moves the task to another line of the same list. |
| `edit TASK TEXT...` | Replaces the whole line with the new text. |
| `rm TASK` | Deletes the task. |
| `archive` | Moves all completed tasks to `done.txt`. |
| `agenda [--days N]` | Shows the open tasks that are due within `N` days, with the earliest first. The default is 7. Marks each overdue task. Leaves out the tasks that the `[agenda]` table hides. |
| `review` | Shows the counts and the tasks that a weekly review needs. Shows the open tasks that each context and each tag of the `[next]` table hides. |
| `import FILE [-l LIST]` | Adds the tasks of a todo.txt file to a list. The default list is the inbox. |
| `projects` | Shows each project with its number of open tasks and its number of next actions. |

### Projects

To put a task in a project, write the word `+name` in the task. No command
creates a project.

```sh
cairn task add -l todo Order the tiles +kitchen
cairn task list +kitchen
cairn task projects
```

### Words on a task

`tag` and `untag` change the words of a task. The task keeps its line.

```sh
cairn task tag todo:3 +kitchen            # put the task in a project
cairn task tag todo:3 @waiting            # blocked until another person acts
cairn task tag todo:3 due:2026-12-05      # set or change the due date
cairn task untag todo:3 @waiting          # the other person has acted
cairn task untag todo:3 due               # remove the due date
cairn task list @waiting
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

For example, `cairn task list @waiting +kitchen` shows the open tasks that
have both words.

### Answers in `cairn task inbox`

| Answer | Effect |
|---|---|
| `t` | Moves the capture to the todo list |
| Words such as `+kitchen @waiting` | Adds the words and moves the capture to the todo list. Every word is a `+project` or an `@context`. |
| `d` | Deletes the capture |
| `k`, or an empty answer | Keeps the capture in the inbox |
| `q` | Stops |

A capture that moves goes to the end of the todo list. Cairn saves after
each answer.

## `cairn note`

`NOTE` is the id, the file name without `.md`, the title, or an alias of a
note.

| Command | Effect |
|---|---|
| `new [--type TYPE] [-t TAG]... [--no-edit] TITLE...` | Creates a note in `notes/` and opens the note in the editor. |
| `list [-t TAG]` | Shows the id and the title of each note. |
| `find WORD...` | Shows the notes that contain every word in the title or in the text. |
| `show NOTE` | Prints the note. |
| `open NOTE` | Opens the note in the editor. |
| `backlinks NOTE` | Shows the notes that link to the note. |
| `check` | Shows each wikilink that matches no note. |
| `import DIR` | Copies the Markdown files of a folder into `notes/`, with the same paths and the same text. Does not replace a file that exists. |

`import` does not change the notes. A copied note keeps its file name, and
its id is the file name unless the note already has an id. To give ids to
imported notes, use the [Cairn skill](../skills/cairn/SKILL.md) with an LLM,
or edit the notes by hand.

The editor is the value of `$VISUAL`. If `$VISUAL` is not set, the editor
is the value of `$EDITOR`.

## `cairn pomo`

The pomodoro timer has three phases: work, a short break, and a long break.
One timer runs at a time on a device.

| Command | Effect |
|---|---|
| `start [TASK] [--minutes N]` | Starts a work session. `TASK` is the task that you work on, in the form `LIST:LINE`. |
| `break [--long] [--minutes N]` | Starts a break. Cairn starts a long break after every fourth work session of the day, and a short break at other times. `--long` starts a long break. |
| `status [--short]` | Shows the phase, the time that remains, and the task. `--short` prints only the time, and prints nothing if no timer runs. |
| `stop` | Stops the timer. |
| `wait` | Waits until the timer ends. Then rings the bell of the terminal and runs the `on_finish` command. |
| `log [--days N]` | Shows the work sessions and the breaks of the last `N` days, their counts, and the total of their minutes. The default is 1, which is today. |

- A work session or a break that runs to its end goes to `pomodoro.txt` in
  the vault. It goes to the log when you run `stop`, or when you start the
  next phase.
- A work session or a break that you stop before its end is not in the
  log.
- Breaks count as working time. The total of `log` adds the minutes of the
  work sessions and of the breaks.
- Only work sessions count toward the next long break.
- `start` and `break` fail while a timer runs. Run `stop` first.

No process runs while a timer runs. `start` stores the start time in
`pomo.state`, in the state folder of Cairn. On Linux, the folder is
`~/.local/state/cairn`. Every other command reads that file. The timer does
not sync between devices.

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
| Right | The details of the selected row. A terminal with fewer than 80 columns shows only the list. |
| Bottom rows | The first row has the pomodoro timer, the filter, and a message about the last action. The rows below it have every key that works now. |

Each pane has a border with a title. The title of the list has the name of
the tab and the number of its tasks, notes, or projects. The number does
not count the titles in a list, such as the name of a day.

### The details pane

The details pane shows the selected row of the list. You can give it the
focus and work in it. The border of the pane that has the focus is bold.

| The list shows | The details pane has these rows to select |
|---|---|
| A task | Each project of the task, and the note of the task |
| A project | Each open task of the project, and each note of the project |
| A note | Each note that the note links to, each note that links to it, each project of the note, and each open task that refers to the note |
| A folder | Each folder and each note in the folder |
| A day of a grid | Each task that is due or was completed on the day, and the journal note |

| Key | Action |
|---|---|
| Enter, `o` | Gives the focus to the details pane. In a grid of days, only `o` does, because Enter opens the day. |
| `j`, `k`, `g`, `G` | Move the selection in the pane that has the focus. In the details pane, the selection steps over the lines that are not tasks, notes, folders, or projects. |
| `e`, `t`, `T`, `x`, `d`, `p` | Work on the selected task of the details pane, as in a list |
| Enter | In the details pane, goes to the selected note or folder in the Notes tab, or to the selected project in the Projects tab |
| `o`, `h`, Left, Backspace, Esc | Gives the focus back to the list |

With the mouse, a click on a row of the details pane selects it, and a
second click on it does the action of Enter.

The details pane does not wrap a long line. It cuts the line at the border.

### The preview of a note

While the list shows a note, the place of the details pane has two panes,
one above the other.

| Pane | Contents |
|---|---|
| Preview | The title, the type, the tags, and the text of the note. A long line goes on in the next row. |
| Related | The things that belong to the note. This pane is the details pane, so you can give it the focus and work in it. |

These things belong to a note:

- The notes that the note links to, and the notes that link to it.
- The open tasks that refer to the note with a `note:` tag.
- The projects of those tasks, and each project whose name is a tag of
  the note.

The bottom rows are the one place for the keys. They show only the keys
that can do something now. For example, the keys for a task show only
while a task is selected, and the key that opens a folder shows only on a
folder. The keys change with the tab, the view of the Agenda tab, the pane
that has the focus, the selected row, and an open question. They take at
most 4 rows.

The inbox, the next actions, and the review together show every open task.
The review shows the tasks that the next actions hide.

| Tab | Rows |
|---|---|
| Inbox | The tasks in the inbox |
| Next | The next actions, as `cairn task next` shows them |
| Agenda | The tasks by their due dates, in five views: a schedule, a day, a week, a month, and a year. See [the views of the Agenda tab](#the-views-of-the-agenda-tab). |
| Projects | Each project with its number of open tasks and next actions. The details pane shows the open tasks of the project and its notes. A note belongs to a project if it has a tag with the name of the project, or if an open task of the project refers to it with a `note:` tag. |
| Notes | The folders and the notes of one folder. With a filter, the id and the title of each note that matches, from every folder. |
| Review | The lists of `cairn task review`: a title with a count for each group, and the tasks or the projects of the group below it. The keys for a task work on a task row. |

| Key | Action |
|---|---|
| `j`, Down | Selects the next row |
| `k`, Up | Selects the previous row |
| `g`, Home | Selects the first row |
| `G`, End | Selects the last row |
| `1` to `6` | Opens the tab with that number |
| Tab | Opens the tab at the right |
| Shift+Tab | Opens the tab at the left |
| `a` | Asks for the text of a new task and adds it to the inbox |
| `e` | Asks for the new line of the selected task |
| `t` | Asks for words to add to the selected task: `+project`, `@context`, or `key:value` |
| `T` | Asks for words to remove from the selected task. For a tag, type the key. |
| `x` | Completes the selected task |
| `d` | Deletes the selected task after you press `y` |
| `J`, `K` | Moves the selected task in its file to the place of the row below it or above it. Works in the Inbox tab and the Next tab. The other tabs are not in the order of the file. To move a task that the next actions hide, use `cairn task reorder`. |
| `m` | Moves the selected task from the inbox to the end of the todo list |
| `/` | Asks for a filter. The words work as in `cairn task list`: `@home +kitchen tiles`. The filter stays when you change the tab. |
| `p` | Starts a work session on the selected task |
| `b` | Starts a break |
| `P` | Stops the timer |
| `r` | Reads the vault again. The interface also does this by itself. |
| Esc | Removes the filter. Quits if no filter is set. |
| `q` | Quits |

### The folders of the Notes tab

Cairn does not prescribe how you file your notes. A note can be in any
folder below `notes/` and `journal/`, and the Notes tab shows the folders
as they are. A wide terminal shows three columns.

| Column | Contents |
|---|---|
| First | The folder above, with the shown folder in bold. Empty in the vault folder. |
| Second | The folders and then the notes of the shown folder. A folder shows the number of notes in it and below it. |
| Third | The preview of the selected note, or the contents of the selected folder |

A terminal with fewer than 80 columns shows only the second column. A
folder without notes does not appear.

| Key | Action |
|---|---|
| `l`, Right, Enter | Opens the selected folder |
| `h`, Left, Backspace | Goes to the folder above |

A click on the selected folder opens it, and a click on the first column
goes to the folder above.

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

In the schedule, the day view, and the week view, each task is a row, and
the keys for a task work on it: `x`, `e`, `t`, `T`, `d`, `p`. The day view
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
| Enter | In a grid, opens the view with more detail: the month from the year, and the day from the month |
| Backspace | Opens the view with less detail: the month from the day or the week, and the year from the month |

| Mouse | Action |
|---|---|
| A click on the name of a view | Opens the view |
| A click on a day of a grid | Selects the day |
| A click on the selected day of a grid | Opens the view with more detail |
| The wheel in a grid | Goes one month or one year earlier or later |

A grid takes 65 percent of the width, and the details pane shows the
selected day. In a grid, the selected day is reversed, today is bold, and
a dot follows each day that has something. The week starts on Monday.

The month grid grows with the terminal. When a day can be 12 columns wide
and 2 rows high, which needs a terminal of about 130 columns and 17 rows,
the grid shows the contents of each day:

- The first line is the number of tasks that are due, such as `2 tasks`.
  The grid does not show the texts of the tasks. The details pane and the
  day view show them.
- The next line is the number of tasks that were completed on the day,
  such as `2 done`.
- The next line has the projects of the tasks of both lines, such as
  `+garden +kitchen`. Each project shows once.
- A line that starts with `#` is the journal note.
- The last line is the number of pomodoro work sessions that ran to their
  end, such as `4 pomodoros`. A break does not count.
- If a day has more lines than rows, its last row shows how many lines do
  not fit.

The year grid shows up to 4 months in a row. If the 12 months do not fit,
the grid scrolls to the month of the selected day.

While the bottom row asks for text, Enter accepts the text and Esc cancels.
The arrow keys, Home, End, Backspace, and Delete edit the text.

The interface watches the vault folder. When another program changes a
todo file or a note, the interface reads the file again and shows a
message. If the operating system cannot watch the folder, press `r`.

Before the interface writes a change, it reads the todo files again. If
another program changed a file, the interface does not write. It shows the
new lists and a message, and you do the action again.

| Mouse | Action |
|---|---|
| A click on a tab name | Opens the tab |
| A click on a row | Selects the row |
| The wheel | Moves the selection by 3 rows |
| A drag of the line between two panes | Moves the line, so that one pane gets wider and the other narrower. The line stops before a pane gets narrower than a tenth of the screen. |

The lists, the grids of the Agenda tab, and the columns of the Notes tab
each keep their own lines. The interface does not store the lines, so they
are at their first places again when it starts.

The `[tui]` table of the config file has one setting.

| Setting | Meaning | Default |
|---|---|---|
| `mouse` | The interface reads the mouse | `true` |

While the interface reads the mouse, the terminal does not select text
with a drag. To select text, hold Shift and drag. In tmux, the mouse works
only with `set -g mouse on` in the tmux config.

The interface does not yet create or open a note, reopen a completed task,
or archive the completed tasks. Use the `cairn note` and `cairn task`
commands for those actions, then press `r`.
