# Cairn

Cairn is a plain-text tool for GTD task management, a Zettelkasten, and the
pomodoro technique. Your tasks are [todo.txt](http://todotxt.org/) files and
your notes are Markdown files. Both are in one folder that you own, called
the vault.

- On a computer, you use Cairn in the terminal, as commands and as a
  full-screen interface.
- On a phone and on the web, you use a graphical app to capture, view, and
  make small edits.
- Every front end uses the same core library, so the rules are the same
  everywhere.

## What exists now

The core library, the `cairn` command, and the full-screen interface exist.
Sync and the graphical apps do not exist yet. The
[roadmap](designs/roadmap.md) lists the phases.

## Try the command

```sh
cargo run -- init ~/vault
cargo run -- task add Call Bob about the tiles @phone
cargo run -- task inbox
cargo run -- task next
cargo run -- note new Sync design
```

The [command reference](docs/command-reference.md) lists every command.

## What a vault contains

A vault has three todo.txt files, the log of the pomodoro timer, and two
folders of Markdown notes. A task is one line, and words in the line say
what the task belongs to:

```
Order the tiles +kitchen @computer due:2026-12-05
```

These documents have the details:

- The [vault format](specs/vault-format.md) lists the files and the rules
  for the todo lists.
- The [todo file format](specs/todo-format.md) specifies a task line and
  its words.
- The [note format](specs/note-format.md) specifies a note.

## Where things are in this repository

| Path | Contents |
|---|---|
| `crates/cairn-core` | The core library, in Rust |
| `crates/cairn-cli` | The `cairn` command |
| `specs/` | The files in a vault and what Cairn reads from each one |
| `designs/` | The architecture, the sync design, and the roadmap |
| `docs/` | Guides and reference for people who work on Cairn |
| `skills/cairn/` | A skill that teaches an LLM the vault format and the commands |
| `scripts/` | The smoke test and the benchmark of the `cairn` command |
| `AGENTS.md` | Rules for coding agents that work in this repository |

## Build and test

To install the tools and run the tests, follow
[Set up the development environment](docs/development-setup.md).

## License

Cairn is free software under the GNU Affero General Public License, version
3 or later. The [LICENSE](LICENSE) file has the full text.

You may use, change, and share Cairn. If you distribute a changed version,
or let people use a changed version over a network, you must give them your
source code under the same license.
