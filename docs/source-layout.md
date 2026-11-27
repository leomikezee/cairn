# Source layout

The repository has one crate, `cairn-core`.

## `crates/cairn-core/src`

| File | Contents |
|---|---|
| `lib.rs` | The crate root and the public exports |
| `date.rs` | Calendar dates, built on the `jiff` crate |
| `task.rs` | One line of a todo file |
| `todo_file.rs` | One todo file |
| `recur.rs` | Repeating tasks |
| `vault.rs` | The todo lists of a vault and the operations on them |
| `query.rs` | The task filter |
| `note.rs` | Notes, wikilinks, backlinks, and search |
| `storage.rs` | The `Storage` trait, with storage in memory and in a directory |
| `error.rs` | The error type |

To list the files, run this command from the repository root:

```sh
ls crates/cairn-core/src
```

## Other directories

| Path | Contents |
|---|---|
| `specs/` | The vault format |
| `designs/` | The architecture, the sync design, and the roadmap |
| `docs/` | This document and the setup guide |
