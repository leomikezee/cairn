# Roadmap

Each phase ends with a result that you can use. The self-hosted web app,
which you can install as a PWA, is the only graphical app. It is the app
for computers and for phones.

| Phase | Work | Result |
|---|---|---|
| 1 | Vault format and core library | The rules exist and have tests |
| 2 | Command-line tool | You can use Cairn daily from a shell |
| 3 | Full-screen terminal interface and pomodoro timer | The desktop terminal tool is complete |
| 4 | Self-hosted web app and PWA (`cairn serve`) | You can capture and read from any browser or installed PWA |
| 5 | Later features | Reminders, attachments, and AI |

## Phase 1: vault format and core library

Phase 1 is complete. It delivered these parts:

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

Four commands are outside the groups. `cairn init` creates a vault,
`cairn skill` prints the skill for an LLM, and `cairn tui` opens the
full-screen interface. `cairn serve` serves the web app, and phase 4
added it.

`scripts/bench-index.sh` measured the commands on a large vault. Cairn does
not need the index cache yet.
[Architecture](architecture.md#why-cairn-has-no-daemon-and-no-shared-memory)
has the numbers and the decision.

## Phase 3: full-screen terminal interface and pomodoro timer

Phase 3 is complete. The full-screen interface has the tabs of the lists,
the projects, the notes, the agenda, and the weekly review. The pomodoro
timer runs in the interface and from the command line. The interface
reloads the vault when another program changes a file. The
[command reference](../docs/command-reference.md#cairn-tui) describes the
keys, the mouse, the views, and the settings.

Before phase 4, the rules that the web app needs moved into `cairn-core`:
the day and the week of the agenda, the parts of a task line, the
pomodoro cycle, the months and the years of the calendar, and the settings
file of the vault. The timer that runs also moved into the vault, so the
terminal and every browser show the same timer.

## Phase 4: self-hosted web app and PWA

Phase 4 is complete. It delivered these parts:

- `cairn serve`, an HTTP server that reads and writes the local vault
  folder through `cairn-core`, watches the vault for external changes, and
  serves the web UI.
- A TypeScript web UI that you can install as a PWA on a computer or a
  phone.
- Capture, inbox processing, task lists, notes with wikilinks and
  backlinks, the agenda, and small edits.

[Architecture](architecture.md#how-cairn-serve-works) explains how the
server works.

Phase 4 was built in steps. Each step ended with something that you can
run. The [command reference](../docs/command-reference.md#web-app-settings)
describes the result.

| Step | Work | Result |
|---|---|---|
| 1 | The `cairn-serve` crate, `cairn serve`, the `[serve]` settings, the token, and the build of the web UI with `esbuild` | `cairn serve` serves a page and `/api/status` |
| 2 | The read API: the lists, the next actions, the projects, the agenda, the review, the notes, and the settings | Every view has its data as JSON |
| 3 | The web UI: the layout, the views, and the `cairn` and `material` themes in light and dark | You can read the vault in a browser |
| 4 | The write API and the UI for it: capture, done, reopen, edit a line, move, delete, and a new note | You can make small edits in a browser |
| 5 | The timer API and the timer bar, and live updates with Server-Sent Events | A change on one device shows on the others |
| 6 | The PWA: the manifest, the service worker, the icons, and the settings page of the browser | You can install the app on a phone |
| 7 | The command reference, the smoke test, and a service in the NixOS module and the Home Manager module | `cairn serve` runs as a service |

## Phase 5: later features

The planned order is:

1. Reminders for due dates, in the web app.
2. Attachments and images in notes.
3. AI features that help you process the inbox, reflect, and find missing
   links between notes.
