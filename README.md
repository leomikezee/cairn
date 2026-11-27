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

## Cairn is at the start of development

The core library and the `cairn` command exist. The full-screen interface,
sync, and the graphical apps do not exist yet. The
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

```
vault/
  inbox.txt     captures that you have not processed
  todo.txt      every task that you have processed
  done.txt      completed tasks
  pomodoro.txt  the log of your pomodoro work sessions and breaks
  notes/        notes in Markdown, linked with [[wikilinks]]
  journal/      one note for each day
```

Words in a task say what the task belongs to:

```
Order the tiles +kitchen @computer due:2026-12-05
Quote for the tiles from Ann +kitchen @waiting
Learn to sail @someday
```

`+kitchen` is a project, and `@computer`, `@waiting`, and `@someday` are
contexts. You choose the contexts and the tags. Settings list the contexts
and the tags that hide a task from each view. By default, your next actions
leave out a task with `@waiting`, `@someday`, or a `t:` date in the future.

Cairn never re-sorts a todo list. The order of the lines is yours.

## Where things are in this repository

| Path | Contents |
|---|---|
| `crates/cairn-core` | The core library, in Rust |
| `crates/cairn-cli` | The `cairn` command |
| `specs/` | The files in a vault and what Cairn reads from each one |
| `designs/` | The architecture, the sync design, and the roadmap |
| `docs/` | Guides and reference for people who work on Cairn |
| `skills/cairn/` | A skill that teaches an LLM the vault format and the commands |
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
