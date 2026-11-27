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

Only the core library, `crates/cairn-core`, exists. There is no command to
run yet. The [roadmap](designs/roadmap.md) lists the phases.

## What a vault contains

```
vault/
  inbox.txt                    captures that you have not processed
  todo.txt                     next actions that belong to no project
  kitchen-renovation.todo.txt  one list for each project
  someday.txt                  things you have not committed to
  done.txt                     completed tasks
  notes/                       notes in Markdown, linked with [[wikilinks]]
  journal/                     one note for each day
```

Cairn never re-sorts a todo list. The order of the lines is yours.

## Where things are in this repository

| Path | Contents |
|---|---|
| `crates/cairn-core` | The core library, in Rust |
| `specs/` | The files in a vault and what Cairn reads from each one |
| `designs/` | The architecture, the sync design, and the roadmap |
| `docs/` | Guides and reference for people who work on Cairn |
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
