# Rules for work on Cairn

Cairn is a plain-text tool for GTD, a Zettelkasten, and the pomodoro
technique. Before you change behavior, read these documents:

- `README.md` for the overview.
- `specs/` for the vault format.
- `designs/` for the architecture, the sync design, and the roadmap.

## Commands

direnv loads the tools from `flake.nix`. Outside a direnv shell, put
`nix develop -c` before each command.

| Task | Command |
|---|---|
| Run the tests | `cargo test` |
| Lint | `cargo clippy --all-targets -- -D warnings` |
| Format the Rust code | `cargo fmt` |
| Run the `cairn` command against a temporary vault | `scripts/smoke-test.sh` |
| Measure the commands on a large random vault | `scripts/bench-index.sh` |
| Format the Nix files | `nix fmt` |

Nix reads only the files that git tracks. Run `git add` on a new file before
you run a `nix` command that needs the file.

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
  change, do all the checks before the first change. When a merge cannot
  decide, keep both versions.
- **`cairn-core` has no side effects.** `cairn-core` does not read the
  clock, the environment, or the network. `cairn-core` reads and writes
  files only through the `Storage` trait. The caller passes the current
  date as an argument. These limits make `cairn-core` testable, and they
  let `cairn-core` build for the browser.
- **Every dependency of `cairn-core` must build on all targets.** The
  targets are the desktop, iOS, Android, and `wasm32-unknown-unknown`.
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
  vault format and the commands, and `cairn skill` prints that file. When you change the format in `specs/` or
  a command in `crates/cairn-cli`, change the skill and
  `docs/command-reference.md` in the same commit.

## Front ends

Each front end contains little logic.

| Platform | UI | Access to `cairn-core` |
|---|---|---|
| Terminal | Rust | Direct |
| Desktop GUI | The UI of the web app in a Tauri window | Tauri commands |
| Web | TypeScript | `cairn-core` compiled to WASM |
| iOS | SwiftUI | UniFFI bindings |
| Android | Kotlin with Jetpack Compose | UniFFI bindings |

- Build the iOS app and the Android app with the UI framework of their own
  platform. Do not use Tauri or another cross-platform UI framework on
  phones.
- Use Tauri only for the desktop GUI.
- In the UI of the web app, call `cairn-core` only through the one
  interface that has a WASM implementation and a Tauri implementation.
- Put logic that two front ends need in `cairn-core`.

## Tests

- Name each test after the behavior that the test checks.
- Compare whole lines or whole files, so a failure shows the exact text
  that changed.
- Use `MemoryStorage` in vault tests.
