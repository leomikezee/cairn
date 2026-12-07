# Architecture

## What Cairn must do

Cairn has five goals:

- Combine GTD, a Zettelkasten, and the pomodoro technique in one tool.
- Keep all data as plain text in a folder that you own. Tasks are todo.txt
  files and notes are Markdown files. Other tools can read and edit the
  same files.
- Work in the terminal on a computer.
- Offer a self-hosted web app that you can install as a PWA on a computer
  or a phone. The web app captures, displays, and makes small edits. Large
  edits happen in the terminal.
- Work cleanly with external sync tools, such as git, Syncthing, and cloud
  drives. Cairn does not sync.

## One core library and two front ends

```
        ┌───────────── cairn-core (Rust) ─────────────┐
        │ todo.txt lists · GTD views · repeating tasks│
        │         note index · pomodoro · agenda      │
        └─────────────────────────────────────────────┘
             direct                 HTTP to cairn serve
        ┌────────────┐         ┌─────────────────────────┐
        │ Terminal   │         │ Web app and PWA         │
        │ Rust       │         │ TypeScript              │
        └────────────┘         └─────────────────────────┘
```

`cairn-core` contains every rule. Each front end contains little logic.

| Platform | UI | Access to `cairn-core` |
|---|---|---|
| Terminal | Rust. `clap` for commands and `ratatui` for the full-screen interface. | Direct |
| Web and PWA | TypeScript. You can install the app as a PWA, a web app that runs like an installed app on a computer or a phone. | Over HTTP to `cairn serve`, which calls `cairn-core` directly as native Rust |

### The web app is self-hosted and installable as a PWA

`cairn serve` runs `cairn-core` directly against a local vault folder and
serves a TypeScript web UI over HTTP. You can open the web app in a
browser or install it as a PWA on a computer or a phone.

The PWA fills the role of a desktop GUI and of a phone app without a
separate framework. Tauri, the Rust GUI frameworks (gpui, iced, egui, and
Freya), and native iOS and Android apps were the alternatives. Each
alternative adds another front end to build, package, and maintain.

Because `cairn-core` runs on the server inside `cairn serve`, `cairn-core`
does not build for WebAssembly and the browser keeps no local copy of the
vault. The cost is that the web app needs a connection to `cairn serve`.
The terminal works offline on a local folder.

### How `cairn serve` works

- **Crates.** The crate `cairn-serve` holds the HTTP server and the web UI.
  `cairn serve` in `cairn-cli` reads the config file and the vault, and
  starts the server. The server uses `axum` on `tokio`.
- **The web UI.** The source is plain TypeScript in
  `crates/cairn-serve/web/`, with no framework and no npm packages, except
  CodeMirror 6 for the markdown editor of notes. The repository keeps the
  CodeMirror files in `web/vendor/`, so no build runs npm. The app loads
  the editor as a bundle of its own, and only when a person edits a note.
  The build script of `cairn-serve` runs `esbuild` to bundle the source,
  and the `cairn` binary embeds the bundles, the HTML, the CSS, and the
  icons. One binary therefore serves the whole app. `tsc --noEmit` checks
  the types.
- **The API.** The browser reads and changes the vault through a JSON API
  under `/api/`. Each request that changes the vault calls the same
  `cairn-core` operation as the command, so the rules are the same.
- **Live updates.** The server watches the vault, as the full-screen
  interface does. When a file changes, it sends an event to each open
  browser over Server-Sent Events, and the browser reads the changed data
  again. The timer comes from `pomodoro.state` in the vault.
- **Access.** The server listens on `127.0.0.1` by default, so only the
  computer that runs it can open the app. To listen on another address,
  such as a home network or a VPN, the server needs a secret token, from
  the config file or from the `CAIRN_TOKEN` environment variable. A
  browser enters the token once and keeps it in a cookie. The
  server does not serve HTTPS. For a phone, use a VPN or a reverse proxy
  that adds HTTPS, because a PWA needs HTTPS outside `localhost`.

## Sync stays outside Cairn

Cairn does not sync files between devices. External tools such as git,
Syncthing, iCloud Drive, Dropbox, and Nextcloud already solve file sync,
conflict handling, and transport encryption. A sync engine, remote
adapters, and merge rules in Cairn would duplicate those tools. Cairn would
also have to handle the edge cases of each remote.

Instead, Cairn does four things that help external sync tools:

- **Atomic file writes.** Cairn writes a temporary file in the same folder
  and renames it into place. A sync tool never reads a partial file.
- **File watching.** The front ends that run for a long time, the
  full-screen terminal interface and `cairn serve`, watch the vault folder
  and show the change when another program changes a file.
- **Minimal diffs.** Lossless parsing and stable line order ensure that an
  edit changes only the line that you changed. Git history stays readable,
  and external three-way merges have fewer conflicts.
- **No hidden database.** Every piece of vault data is in the plain-text
  files, and device state is outside the vault.

When two devices edit the same file at once, your sync tool handles the
conflict. You resolve git merge conflicts or conflict copies in your
editor or merge tool.

## `cairn-core` has no side effects

`cairn-core` does not read the clock, the environment, or the network.
`cairn-core` reads and writes files only through the `Storage` trait. Each
platform supplies two things:

- **Storage.** The storage is a directory on a computer or a server.
  `cairn-core` has two implementations of the trait: `MemoryStorage` for
  tests, and `DirStorage` for a directory, which the terminal and the
  server use. `DirStorage` is the one place in `cairn-core` that calls
  `std::fs`.
- **The current date.** The caller passes the date to every function that
  needs it.

Because the platform supplies both, you can test every rule without a file
system and without a clock.

## The vault files hold all the data

Cairn rebuilds everything that it knows from the vault. Cairn has no
database. People edit vault files in other editors, and sync tools rewrite
vault files. A second copy of the data would become wrong after each of
those changes.

Two properties of `cairn-core` follow from this decision. The
[todo file format](../specs/todo-format.md) specifies both.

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
| The settings file and the timer file of a vault | `toml` |
| Note templates | `handlebars` |
| Error types | `thiserror` |
| Atomic file writes | `tempfile` |

The todo.txt parser is the exception. Cairn must not change a line that you
did not edit, for three reasons:

- **Clean diffs and external merges.** When you sync a vault with git,
  Syncthing, or a cloud drive, every rewritten line looks like a real edit.
  Suppose that Cairn normalized spacing or moved tags on every save. Each
  save would then add unedited lines to `git diff` and cause false merge
  conflicts with edits from another device.
- **Other tools use the same files.** You can edit a vault by hand and with
  other todo.txt apps. Blank lines, spacing, and line endings that you set
  in another editor stay intact.
- **Cairn must keep text that it does not understand.** A line can contain
  an extension from another tool. Cairn must write that line back
  unchanged.

A typical todo.txt library parses a line into fields and prints a
normalized line. The parser in Cairn keeps the body of a line as you wrote
it, and an edit replaces one word in the body. With that design, Cairn
cannot change a line that you did not edit.

A wrapper around an existing crate does not meet the same rule. Cairn
could keep the original text of each line next to the fields that the
crate parses, and write the original text of a line that you did not edit.
But such a crate prints a whole line from its fields, so an edit of one
tag can also change the rest of that line: its spacing, the order of its
words, and an extension that the crate does not know. The
[todo file format](../specs/todo-format.md#guarantees-when-cairn-writes-a-file)
requires that an edit changes only one word, so a wrapper is not enough.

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
`cairn serve`, which phase 4 of the [roadmap](roadmap.md) added, watches
the vault too, but it keeps no index and reads the files again for each
request. The other commands do not keep an index in memory and do not
watch the vault.

## Settings that belong to the vault

Settings that change what Cairn shows belong to the vault. `cairn.toml` in
the vault root holds the views, the pomodoro lengths, and the calendar. The
file syncs with the vault, so the terminal and the web app on every device
hide the same tasks and run the same pomodoro cycle. `cairn-core` reads the
file, so no front end parses it on its own.

## State that belongs to one device

Some state and some settings belong to a device and not to the vault:

- The path of the vault to open. It differs on each device.
- Programs on the device: the editor, the program that previews a note,
  and the command at the end of a timer.
- The look of one front end, such as the colors and the mouse of the
  terminal, and the theme of the web app.
- The address and the token of `cairn serve`.

Cairn stores device state outside the vault, in the directory that the
platform provides for application state and settings. If you lose device
state, you do not lose any of your data.

## Pomodoro timer

The timer belongs to the vault. One timer runs at a time in a vault, and
every device and every front end that opens the vault shows the same
timer. You can start a work session in the web app on your phone and see
it in the terminal.

While a timer runs, `pomodoro.state` in the vault holds the start time,
the length, the phase, and the task. The start time is in UTC, so every
device computes the same end in any time zone. `cairn pomo status` reads
that file and compares it with the clock, so you can show the timer in a
shell prompt or a status bar without a daemon. The file syncs with the rest
of the vault. A front end that watches the vault shows a timer that another
device starts or stops.

Cairn appends each work session and each break that ran to its end to
`pomodoro.txt` in the vault. Breaks are in the log because a break is part
of the pomodoro cycle, so breaks count as working time. The device that
ends a timer writes its line to the log and removes the state file.
`cairn-core` contains the timer logic, and the caller passes the current
time.

A sync tool can deliver a change late. If two devices change the timer
before a sync, your sync tool reports a conflict, as it does for any other
file in the vault.
[Pomodoro timer](../specs/vault-format.md#pomodoro-timer) in the vault
format specifies the file.

Without a daemon, nothing runs at the moment that a timer ends. A
notification therefore needs a process that waits. In the terminal, that
process is `cairn pomo wait`, which waits until the end and then runs a
command from the config file. While they are open, the full-screen
interface shows in its bottom rows that the phase is over, and the web app
shows a notification. The command at the end of a timer stays in the
config file of each device, because each device has its own programs.

## Planned features that affect the design now

- **AI features.** Planned features will help you process the inbox,
  reflect, and find missing links between notes. These features will use
  the same `cairn-core` operations as the commands. The AI will propose a
  change, and you will approve it. Your device will send each AI request.
- **Reminders.** The web app will show notifications for the `due:` tags.
  A browser shows a notification only while the app is open, or through a
  push service, so reminders need more design.
