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
- `cairn pomo` will have every pomodoro command. Phase 3 adds it.

`cairn init` creates a vault and writes its path to the config file.

`scripts/bench-index.sh` measured the commands on a vault with 5000 notes.
A note command took about 105 ms, so Cairn does not need the index cache
yet.
[Architecture](architecture.md#why-cairn-has-no-daemon-and-no-shared-memory)
has the numbers and the decision.

## Phase 3: full-screen terminal interface and pomodoro timer

- A dashboard that uses the `ratatui` crate. The dashboard shows the inbox,
  the next actions, the projects, the agenda, and the notes. You can move a
  task up and down, and you can add and remove its words.
- The pomodoro timer. The timer logic is in `cairn-core`, and the session
  log is in the vault. The commands are `cairn pomo start`,
  `cairn pomo status`, and `cairn pomo stop`. The desktop shows a
  notification when a session ends.
- A watcher that reloads the vault when another program changes a file.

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
