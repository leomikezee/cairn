# Roadmap

Each phase ends with a result that you can use. The web app is the first
graphical app, the iOS app is the second, and the Android app is the third.

| Phase | Work | Result |
|---|---|---|
| 1 | Vault format and core library | The rules exist and have tests |
| 2 | Command-line tool | You can use Cairn daily from a shell |
| 3 | Full-screen terminal interface and pomodoro timer | The desktop tool is complete |
| 4 | Sync engine | A vault syncs between devices |
| 5 | Web app | You can capture and read from any browser or phone |
| 6 | iOS app | A native app with capture, a widget, and offline use |
| 7 | Android app | The same features on Android |
| 8 | Later features | A desktop GUI, reminders, attachments, encryption, git, and AI |

## Phase 1: vault format and core library

Phase 1 is complete.

- The vault format in `specs/`.
- `cairn-core`, with these parts:
  - Lossless todo.txt lines and files.
  - Repeating tasks.
  - The todo lists and their operations: add, complete, reopen, edit,
    move, reorder, and archive.
  - The next actions, the agenda, and a task filter that all front ends
    share.
  - The note index, with wikilinks, backlinks, tags, search, and note
    creation.
  - Storage in memory and in a directory.

## Phase 2: command-line tool

Phase 2 is complete. The
[command reference](../docs/command-reference.md) lists every command.

The `cairn` command is the crate `cairn-cli`, and it uses the `clap` crate.
The commands are in three groups:

- `cairn task` has every task command: `add`, `list`, `next`, `inbox`,
  `done`, `reopen`, `move`, `tag`, `untag`, `reorder`, `edit`, `rm`,
  `archive`, `agenda`, `review`, `import`, and `projects`.
  `cairn task inbox` shows the captures one at a time so that you can
  process each one.
- `cairn note` has every note command: `new`, `list`, `find`, `show`,
  `open`, `backlinks`, `check`, and `import`. A note opens in `$EDITOR`.
- `cairn pomo` has every pomodoro command. Phase 3 added it.

`cairn init` creates a vault and writes its path to the config file.

`scripts/bench-index.sh` measured the commands on a vault with 5000 notes.
A note command took about 105 ms, so Cairn does not need the index cache
yet.
[Architecture](architecture.md#why-cairn-has-no-daemon-and-no-shared-memory)
has the numbers and the decision.

## Phase 3: full-screen terminal interface and pomodoro timer

Phase 3 is complete. The
[command reference](../docs/command-reference.md#cairn-tui) describes the
full-screen interface. The pomodoro timer and these parts of the interface
exist:

- The tabs, the list, the details pane, and the status line with the
  timer.
- The keys to move the selection and to add, complete, edit, tag, delete,
  and move a task.
- The input line and the filter.
- The keys to start and stop the timer.
- The mouse for tabs, rows, days, and the wheel.
- The review tab. The review is in `cairn-core`, and `cairn task review`
  and the review tab both use it.
- The watcher that reloads the vault when another program changes a file.
- The folders of the Notes tab in three columns.
- The five views of the Agenda tab.
- The drag of the line between two panes.
- The borders of the panes, and the bottom rows with every key.
- The notes of a project in the Projects tab.
- A details pane that takes the focus, with rows that the keys work on.
- A preview of a note above the things that belong to the note.
- Every pane of a tab can have the focus, also the first column of the
  Notes tab. `o` and `O` go round the panes.
- The look of the interface: the colours, the `[tui.theme]` table, the
  scrollbars, and the borders in the grids of days.
- A program from the config file for the preview of a note.
- A click on a key in the bottom rows, and the drag that moves a task to
  another row.

The list below is the plan that phase 3 followed.

- The pomodoro timer. The timer logic is in `cairn-core`, and the session
  log is `pomodoro.txt` in the vault. The commands are `cairn pomo start`,
  `break`, `status`, `stop`, `wait`, and `log`. `cairn pomo wait` runs a
  command from the config file when a session ends, for a notification.
- A full-screen interface that uses the `ratatui` crate, with these parts:
  - Tabs for the inbox, the next actions, the agenda, the projects, the
    notes, and the review. The interface opens on the next actions. Only
    Tab, Shift+Tab, and the numbers change the tab.
  - A list on the left and the details of the selected item on the right.
    A narrow terminal shows only the list.
  - Three columns in the notes tab: the folder above, the shown folder,
    and the preview. Cairn does not prescribe how a person files notes, so
    the tab shows the folders as they are.
  - Five views in the agenda tab: a schedule, a day, a week, a month,
    and a year. The schedule is a list and is the default. The day and
    the week show the due tasks, the journal note, and the pomodoro
    sessions, and the keys for a task work there. The month and the year
    are grids of days, and the month grid grows with the terminal.
  - Bottom rows that show the pomodoro timer and every key that works
    in the tab.
  - A border with a title around each pane.
  - Keys in the style of vim, `j` and `k`, and the arrow keys. You can add,
    complete, edit, tag, move, and delete a task, and start a timer on it.
  - The mouse: a click selects a tab, a task, a note, or a key in the
    status line, and the wheel scrolls. A `[tui]` setting turns the mouse
    off. A drag that moves a task comes last.
- A watcher that reloads the vault when another program changes a file.
- The look of the interface, with these parts:
  - Colours for the parts of a task line: the priority, each `+project`,
    each `@context`, the `key:value` tags, and a due date that is overdue.
  - The task reference, such as `todo:12`, in a column of one width, so
    that the task texts line up.
  - A border and a title for each pane, with the number of rows in the
    title, and a scrollbar for a long list.
  - A tab bar that marks the open tab, a timer in a colour for its phase,
    and the keys in the status line as pairs of a key and a label.
  - A details pane with a bold title.
  - A preview of a note that shows the text of the file, or what a
    program from the config file prints for the note, such as `bat`.
  - The 16 colours of the terminal by default, so that the interface
    follows the theme of the terminal. Each colour has one purpose, and
    the default colours are all different. A `[tui.theme]` table sets the
    colour of each purpose. A `[tui]` setting and the `NO_COLOR` environment
    variable turn the colours off.

## Phase 4: sync engine

The [sync design](sync.md) explains each item.

- Base copies and the three-way merge. The merge of a todo list keeps the
  order of lines.
- Folder mode, with the file watcher and the merge of conflict copies.
- The remote interface and the WebDAV adapter.
- `cairn serve`, a WebDAV server for the vault that also hosts the web app.
- A remote file layout that allows for encryption.

## Phase 5: web app

- TypeScript on `cairn-core` compiled to WASM. You can install the app as a
  PWA.
- Capture, inbox processing, task lists, notes with wikilinks and
  backlinks, the agenda, and small edits.
- A copy of the vault in browser storage. The copy syncs through WebDAV or
  `cairn serve`.
- One interface between the UI and `cairn-core`, with a WASM
  implementation. The desktop GUI in phase 8 adds a second implementation
  and reuses the UI.

## Phase 6: iOS app

- SwiftUI on UniFFI bindings to `cairn-core`.
- All the features of the web app.
- The share sheet and a home-screen widget for capture.
- A vault in a folder that you pick, for example in iCloud Drive, and sync
  through WebDAV.

## Phase 7: Android app

- Kotlin and Jetpack Compose on UniFFI bindings to `cairn-core`.
- All the features of the iOS app, with the Android share target, a widget,
  and a quick-settings tile.

## Phase 8: later features

The planned order is:

1. A desktop GUI for Linux, macOS, and Windows. The GUI is the UI of the
   web app in a Tauri window.
   [Architecture](architecture.md#the-desktop-gui-reuses-the-web-ui)
   explains the choice.
2. Reminders for due dates, as local notifications on phones.
3. Attachments and images in notes.
4. End-to-end encryption, and then the hosted sync service that needs it.
5. The git sync adapter.
6. AI features that help you process the inbox, reflect, and find missing
   links between notes.
