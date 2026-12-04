# Roadmap

Each phase ends with a result that you can use. The self-hosted web app
(installable as a PWA) is the first graphical app, the iOS app is the
second, and the Android app is the third.

| Phase | Work | Result |
|---|---|---|
| 1 | Vault format and core library | The rules exist and have tests |
| 2 | Command-line tool | You can use Cairn daily from a shell |
| 3 | Full-screen terminal interface and pomodoro timer | The desktop terminal tool is complete |
| 4 | Self-hosted web app and PWA (`cairn serve`) | You can capture and read from any browser or installed PWA |
| 5 | iOS app | A native app with capture, a widget, and offline use |
| 6 | Android app | The same features on Android |
| 7 | Later features | Reminders, attachments, and AI |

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

- `cairn task` has every task command.
- `cairn note` has every note command, and `cairn note template` has the
  template commands.
- `cairn pomo` has every pomodoro command. Phase 3 added it.

Three commands are outside the groups: `cairn init` creates a vault,
`cairn skill` prints the skill for an LLM, and `cairn tui` opens the
full-screen interface.

`scripts/bench-index.sh` measured the commands on a large vault. Cairn does
not need the index cache yet.
[Architecture](architecture.md#why-cairn-has-no-daemon-and-no-shared-memory)
has the numbers and the decision.

## Phase 3: full-screen terminal interface and pomodoro timer

Phase 3 is complete. The
[command reference](../docs/command-reference.md#cairn-tui) describes the
full-screen interface. The pomodoro timer and these parts of the interface
exist:

- The tabs, the list, the details pane, and the bottom rows with the
  timer.
- The keys to move the selection and to add, complete, edit, delete, and
  move a task. The edit key changes every word of a task, including its
  tags.
- The input line and the filter.
- The keys to start and stop the timer.
- The mouse for tabs, rows, days, and the wheel.
- The Review tab. The review is in `cairn-core`, and `cairn task review`
  and the Review tab both use it.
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
- The look of the interface: the colors, the `[tui.theme]` table, the
  scrollbars, and the borders in the grids of days.
- A program from the config file for the preview of a note.
- A click on a key in the bottom rows, and the drag that moves a task to
  another row.

## Phase 4: self-hosted web app and PWA

- `cairn serve`, an HTTP server that reads and writes the local vault
  folder through `cairn-core`, watches the vault for external changes, and
  serves the web UI.
- A TypeScript web UI that you can install as a PWA on a computer or a
  phone.
- Capture, inbox processing, task lists, notes with wikilinks and
  backlinks, the agenda, and small edits.

## Phase 5: iOS app

- SwiftUI on UniFFI bindings to `cairn-core`.
- All the features of the web app, with offline use.
- The share sheet and a home-screen widget for capture.
- A local vault folder that you pick through the Files picker, synced by
  an external tool such as iCloud Drive, Syncthing, or git.

## Phase 6: Android app

- Kotlin and Jetpack Compose on UniFFI bindings to `cairn-core`.
- All the features of the iOS app, with the Android share target, a widget,
  and a quick-settings tile.
- A local vault folder synced by an external tool such as Syncthing, git,
  or a cloud drive.

## Phase 7: later features

The planned order is:

1. Reminders for due dates, as local notifications on phones.
2. Attachments and images in notes.
3. AI features that help you process the inbox, reflect, and find missing
   links between notes.
