# Architecture

## What Cairn must do

- Combine GTD, a Zettelkasten, and the pomodoro technique in one tool.
- Keep all data as plain text in a folder that you own. Tasks are todo.txt
  files and notes are Markdown files. Other tools can read and edit the
  same files.
- Work in the terminal on a computer.
- Offer a graphical app on a phone and on the web. The app captures,
  displays, and makes small edits. Large edits happen in the terminal.
- Let you choose how the vault syncs.

## One core library and five front ends

```
             ┌───────────── cairn-core (Rust) ─────────────┐
             │ todo.txt lists · GTD views · repeating tasks│
             │ note index · pomodoro · agenda · sync merge │
             └─────────────────────────────────────────────┘
    direct     Tauri commands      WASM          UniFFI         UniFFI
┌────────────┐ ┌────────────┐ ┌────────────┐ ┌────────────┐ ┌────────────┐
│ Terminal   │ │ Desktop GUI│ │ Web app    │ │ iOS app    │ │ Android app│
│ Rust       │ │ TypeScript │ │ TypeScript │ │ SwiftUI    │ │ Compose    │
└────────────┘ └────────────┘ └────────────┘ └────────────┘ └────────────┘
```

`cairn-core` contains every rule. Each front end contains little logic.

| Platform | UI | Access to `cairn-core` |
|---|---|---|
| Terminal | Rust. `clap` for commands and `ratatui` for the full-screen interface. | Direct |
| Desktop GUI | The UI of the web app in a Tauri window, on Linux, macOS, and Windows | Tauri commands that call `cairn-core` as native Rust |
| Web | TypeScript. You can install the app as a PWA, a web app that runs like an installed app. | WASM through `wasm-bindgen` |
| iOS | Swift and SwiftUI | UniFFI, a tool that generates Swift and Kotlin bindings for Rust |
| Android | Kotlin and Jetpack Compose | UniFFI |

### The phone apps are native

The iOS app and the Android app each use the UI framework of their own
platform. A native framework gives each app the share sheet, the widgets,
and the file picker of its platform, and capture on a phone depends on all
three. One shared library already prevents duplicate logic.

### The desktop GUI reuses the web UI

Tauri is a framework that shows an HTML interface in the web view of the
operating system and runs Rust code behind it. The desktop GUI is the UI of
the web app in a Tauri window, so three desktop platforms need no second
UI.

Behind the window, `cairn-core` runs as native Rust with direct file
access. The desktop GUI can therefore open a vault folder and work in
folder mode, and the web app in a browser cannot.

The UI of the web app calls `cairn-core` through one interface with two
implementations. In a browser, the implementation calls the WASM build. In
the Tauri window, the implementation sends Tauri commands.

The Rust GUI frameworks gpui, iced, egui, and Freya were the alternatives.
Each one needs a second UI that Cairn would build and maintain. The cost of
Tauri is a UI in TypeScript and not in Rust, and a web view on Linux,
WebKitGTK, that is slower than the web views on macOS and Windows.

## `cairn-core` has no side effects

`cairn-core` does not read the clock, the environment, or the network.
`cairn-core` reads and writes files only through the `Storage` trait. Each
platform supplies three things:

- **Storage.** A directory on a computer, a folder that you pick on a
  phone, or browser storage on the web.
- **The current date.** The caller passes the date to every function that
  needs it.
- **HTTP.** The sync adapters will need HTTP in phase 4.

Because the platform supplies all three, the same code runs as a native
program and in a browser. You can also test every rule without a file
system and without a clock.

## The vault files hold all the data

Cairn rebuilds everything that it knows from the vault. Cairn has no
database. People edit vault files in other editors, and sync tools rewrite
vault files. A second copy of the data would become wrong after each of
those changes.

Two properties of `cairn-core` follow from this decision. The
[Todo file format](../specs/todo-format.md) specifies both.

- **Lossless parsing.** When Cairn reads a todo file and writes the file
  back, every byte is the same.
- **Stable order.** The order of lines belongs to you. `cairn-core` does
  not re-sort a todo file.

## Why Cairn has its own todo.txt parser

Cairn uses an existing, well-maintained crate where one fits:

| Need | Crate |
|---|---|
| Dates | `jiff` |
| 干支 calendar and solar terms | `tyme4rs` |
| Markdown and wikilinks | `pulldown-cmark` |
| Front matter | `serde_yaml_ng` |
| Error types | `thiserror` |
| Atomic file writes | `tempfile` |

The todo.txt parser is the exception. Cairn must not change a line that you
did not edit, for three reasons:

- **The sync merge compares lines.** The merge finds a task that moved, or
  a task that the other device did not change, by the exact text of the
  line. Suppose that Cairn changed the spacing of every line on each save.
  Each of those lines would then look like an edit. Those false edits would
  conflict with real edits from another device.
- **Other tools use the same files.** You can edit a vault by hand and with
  other todo.txt apps. If Cairn rewrote your lines on each save, the git
  history of the vault would show changes that you did not make.
- **Cairn must keep text that it does not understand.** A line can contain
  an extension from another tool. Cairn must write that line back
  unchanged.

A typical todo.txt library parses a line into fields and prints a
normalized line. The parser in Cairn keeps the body of a line as you wrote
it, and an edit replaces one word in the body. With that design, Cairn
cannot change a line that you did not edit.

Nobody compared the existing crates before this decision. One
alternative remains open. Cairn could store the original text of each line
next to the fields that an existing crate parses. Cairn would then write
the original text unless you edited the line. The cost is that Cairn would
normalize the whole of an edited line. That change would touch only
`task.rs` and `todo_file.rs`.

## Why Cairn has no daemon and no shared memory

A daemon is a background process that keeps running. A daemon could keep
all tasks and notes indexed in memory, and a shared-memory segment could
give every command access to that index. Cairn uses neither.

- **The data is small.** `scripts/bench-index.sh` measured a vault with
  5000 notes, 2000 open tasks, and 4000 archived tasks, 21 MB on disk. A
  task command took from 5 to 13 ms. A note command took about 105 ms,
  because it reads and parses every note. That is about 20 microseconds for
  each note.
- **A daemon must still watch the files.** An editor or a sync tool can
  change a file while the daemon runs. A daemon therefore needs cache
  invalidation and its own start and stop handling, and it adds a second
  place for bugs. The time that it saves is small.
- **Shared memory needs an owner.** Some process must create the segment,
  keep it current, and guard it with locks. That process is a daemon. Every
  version of Cairn must also agree on the binary layout of the segment.
- **Phones and browsers cannot use a daemon or shared memory.** Each app
  keeps its own index in memory while the app is open.

The time of a note command grows in proportion to the number of notes. At
5000 notes, a note command is at the limit of what feels instant, about
100 ms. A vault with a few hundred notes takes a few milliseconds. Cairn
therefore has no index cache yet.

If a vault grows well past 5000 notes, the fix is an index cache file
outside the vault. The cache stores the parsed data of each note with the
path, the size, and the modification time of the note. A command then
parses only the notes that changed. The operating system keeps a file that
programs read often in memory, so the cache is as fast as shared memory and
needs no owner process. If you delete the cache, Cairn builds it again.

Two parts of Cairn do run for a long time. The full-screen terminal
interface keeps its index in memory and watches the vault for changes.
`cairn serve` will do the same when phase 4 of the [roadmap](roadmap.md)
adds it. The other commands do not need either of them.

## State that belongs to one device

Some state belongs to a device and not to the vault:

- The path of the vault to open.
- A pomodoro timer that is in progress.
- The base copies that the sync engine keeps.

Cairn stores device state outside the vault, in the directory that the
platform provides for application state. If you lose device state, you do
not lose any of your data.

## Pomodoro timer

Each device has its own timer. While a timer runs, a small state file holds
the start time and the length. `cairn pomo status` reads that file and
compares it with the clock, so you can show the timer in a shell prompt or
a status bar without a daemon.

Cairn appends each work session and each break that ran to its end to
`pomodoro.txt` in the vault. Breaks are in the log because a break is part
of the pomodoro cycle, so breaks count as working time. The log syncs with
the vault, and the timer that runs does not. `cairn-core` contains the
timer logic, and the caller passes the current time.

Without a daemon, nothing runs at the moment that a timer ends. A
notification therefore needs a process that waits. In the terminal, that
process is `cairn pomo wait`, which sleeps until the end and then runs a
command from the config file. The full-screen interface and the phone apps
show their own notifications while they are open.

## Planned features that affect the design now

- **End-to-end encryption.** Cairn will encrypt the files that it uploads
  to a sync remote. Cairn will not encrypt the local vault. The
  [sync design](sync.md) has the details.
- **AI features.** Planned features help you process the inbox, reflect,
  and find missing links between notes. These features will use the same
  `cairn-core` operations as the commands. The AI proposes a change, and
  you approve it. Your device sends each AI request. A hosted Cairn service
  never sends one, so the AI features work with end-to-end encryption.
- **Reminders.** Each phone will schedule local notifications from the
  `due:` tags. Reminders need no server.
