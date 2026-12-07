# Rules for work on Cairn

Cairn is a plain-text tool for GTD, a Zettelkasten, and the pomodoro
technique. Before you change behavior, read these documents:

- `README.md` for the overview.
- `specs/` for the vault format.
- `designs/` for the architecture and the roadmap.

## Commands

direnv loads the tools from `flake.nix`. Outside a direnv shell, put
`nix develop -c` before each command.

| Task | Command |
|---|---|
| Run the tests | `cargo test` |
| Lint | `cargo clippy --all-targets -- -D warnings` |
| Format the Rust code | `cargo fmt` |
| Check the types of the web UI and of its service worker | `tsc --noEmit -p crates/cairn-serve/web && tsc --noEmit -p crates/cairn-serve/web/worker` |
| Run the `cairn` command against a temporary vault | `scripts/smoke-test.sh` |
| Measure the commands on a large random vault | `scripts/bench-index.sh` |
| Format the Nix files | `nix fmt` |

[Set up the development environment](docs/development-setup.md) explains
the output of each command, and what to do if Nix cannot find a new file.

## Commit messages

Follow
[Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/).
Keep the message short.

```
<type>[optional scope]: <description>

[optional body]

[optional footer(s)]
```

- Use the type `feat` for a new feature and `fix` for a bug fix. For other
  changes, use `docs`, `test`, `refactor`, `perf`, `build`, `ci`, or
  `chore`.
- Add a scope when the scope helps the reader. The scope is the area that
  you changed: `feat(vault): ...`, `fix(note): ...`, `docs(specs): ...`.
- Write the description in lower case and in the imperative, with no period
  at the end. Keep the description to about 50 characters. For example:
  `fix(task): keep trailing whitespace when adding a tag`.
- Most commits need only the first line. Add a body of one or two lines
  when the change does not show the reason.
- Mark a breaking change with `!` after the type or scope, and add a
  `BREAKING CHANGE: <what breaks>` footer.
- A change to the vault format in `specs/` is a breaking change when Cairn
  then reads an existing vault differently.

## Rules for all code

- **The vault files hold all the data.** People edit the files in other
  editors, and sync tools rewrite the files. Do not keep state that Cairn
  cannot rebuild from the vault.
- **Do not change a line that the user did not edit.** When Cairn reads a
  todo file and writes the file back, every byte is the same. That includes
  blank lines, spacing, line endings, and text that Cairn does not
  understand. For each new parsing rule, add a case to the round-trip
  tests.
- **The user owns the order of lines.** Do not re-sort a todo file. Sort
  only in views. Change the order only when the user moves a line.
- **Do not lose a task.** When an operation can fail after the first
  change, do all the checks before the first change.
- **`cairn-core` has no side effects.** `cairn-core` does not read the
  clock, the environment, or the network. `cairn-core` reads and writes
  files only through the `Storage` trait. The caller passes the current
  date as an argument. These limits make `cairn-core` testable and
  portable across platforms.
- **Every dependency of `cairn-core` must build on all targets.** The
  targets are Linux and macOS, the systems of `flake.nix`.
- **Use an existing crate first.** Choose a well-maintained crate before
  you write a utility. Write your own code only when no crate meets a
  requirement in `specs/`, and give the reason in a comment. The todo.txt
  parser is the one case so far.
  [Architecture](designs/architecture.md) gives the reason.
- **Name each literal.** A string, a character, or a number that names a
  part of the vault format or of the command line is a constant or an enum,
  defined one time. Examples are file names, tag keys, front matter fields,
  list names, markers, and environment variables. Messages for the user and
  test data stay in place.
- **Indent with spaces.** Do not use tab characters in code or in
  documents, and that includes code blocks in Markdown.
- **Change the vault format in `specs/` first.** Change the spec and the
  code in the same commit.
- **Keep the smoke test current.** When you add or change a command in
  `crates/cairn-cli`, add or change its checks in `scripts/smoke-test.sh`.
- **Keep the skill current.** `skills/cairn/SKILL.md` teaches an LLM the
  vault format and the commands, and `cairn skill` prints that file. When
  you change the format in `specs/` or a command in `crates/cairn-cli`,
  change the skill and `docs/command-reference.md` in the same commit.

## Front ends

Each front end contains little logic.
[Architecture](designs/architecture.md#one-core-library-and-two-front-ends)
has the table of the front ends, with the UI of each one and its access to
`cairn-core`.

- Serve the web app and the PWA from `cairn serve`. `cairn serve` calls
  `cairn-core` on the server. The installed PWA is the app for phones.
  There are no native phone apps.
- Write the web UI in plain TypeScript, with no framework and no npm
  packages. `esbuild` bundles it in the build script of `cairn-serve`.
  The one exception is CodeMirror 6, for the markdown editor of notes.
  Its packages are in `crates/cairn-serve/web/vendor/`, and only
  `scripts/vendor-codemirror.sh` fetches them again. A build never runs
  npm. Ask before adding another package.
- Put logic that two front ends need in `cairn-core`. The web UI shows
  what the API returns and does not repeat a rule of the vault format.

## Tests

- Name each test after the behavior that the test checks.
- Compare whole lines or whole files, so a failure shows the exact text
  that changed.
- Use `MemoryStorage` in vault tests.
