# Source layout

The repository has three crates. `cairn-core` is the core library,
`cairn-serve` is the web app, and `cairn-cli` is the `cairn` command.

## `crates/cairn-core/src`

| File | Contents |
|---|---|
| `lib.rs` | The crate root and the public exports |
| `agenda.rs` | What a calendar shows for each day |
| `calendar.rs` | The Gregorian and 干支 months and years of a calendar, their weeks and titles, and the steps by a day, a week, a month, or a year |
| `date.rs` | Calendar dates, built on the `jiff` crate, the steps by a day, a week, a month, or a year, a date with a time of day (`LocalTime`), and one reading of a clock that a front end passes (`Clock`) |
| `ganzhi.rs` | The 干支 calendar, the solar terms, and the lunar date, built on the `tyme4rs` crate |
| `task.rs` | One line of a todo file |
| `todo_file.rs` | One todo file |
| `recur.rs` | Repeating tasks |
| `refs.rs` | The names of the todo lists (`ListKind`), and the references to a task: `TaskRef`, and `CheckedRef`, which checks the text of a line |
| `rules.rs` | The words that hide a task from a view, and the default rules of the views (`Rules::standard`) |
| `vault.rs` | The todo lists of a vault and the operations on them, the files and the folders of a new vault, and the lines that tell a person what a delete and an archive did |
| `query.rs` | The task filter |
| `review.rs` | The lists of a weekly review |
| `settings.rs` | The settings file of a vault, `cairn.toml`: the views, the pomodoro lengths, and the calendar |
| `note.rs` | One note: its front matter, its wikilinks, the parts of its text, the save and the delete of a note that did not change, and the names of the folders of a vault. It also exports the items of `note_index.rs` and `template.rs`. |
| `note_index.rs` | All the notes of a vault: the note of a wikilink, backlinks, search, journal notes, and the things that belong to a note |
| `template.rs` | New notes, their ids and file names, the folders below `notes/`, and the Handlebars templates |
| `browse.rs` | The folders of the notes, for a front end that shows them |
| `pomodoro.rs` | The pomodoro timer, the log of work sessions, and the totals of a group of sessions. The rules of the cycle say which break comes next, and what a stop or a new phase does with the running timer. The file also has the lines that tell a person what a start and a stop did. |
| `storage.rs` | The `Storage` trait, with storage in memory and in a directory, and the parts of a vault path |
| `watch.rs` | The part of the vault that a changed file belongs to, for a front end that watches the vault folder |
| `error.rs` | The error type |

To list the files, run this command from the repository root:

```sh
ls crates/cairn-core/src
```

## `crates/cairn-cli/src`

| File | Contents |
|---|---|
| `main.rs` | The entry point. It reads the arguments, the environment, and the config file, and runs the command. |
| `cli.rs` | The command-line grammar |
| `app.rs` | The context of one run, the reader of the system clock, the error type, the skill, and the names of lists and tasks |
| `command.rs` | The external commands that a setting or an environment variable names: the split into a program and its arguments, and the run |
| `task.rs` | The `cairn task` commands |
| `note.rs` | The `cairn note` commands |
| `editor.rs` | The editor in `$VISUAL` or `$EDITOR`, and the `line_arg` setting that opens a file at a line |
| `pomo.rs` | The `cairn pomo` commands |
| `tui/mod.rs` | The full-screen interface: the terminal, the keys, and the mouse |
| `tui/state.rs` | The state of the interface: the loaded vault, the tab, the focus, and the selection |
| `tui/state/actions.rs` | The input line, and the changes that the interface writes to the todo files |
| `tui/state/agenda.rs` | The views of the Agenda tab and their rows |
| `tui/state/layout.rs` | The lines between the panes, and the drags of the mouse |
| `tui/state/notes.rs` | The folders of the Notes tab, the preview of a note, and the things that belong to a note |
| `tui/state/rows.rs` | The rows of a pane, and the functions that build them |
| `tui/state/tests.rs` | The tests of the state of the interface |
| `tui/calendar.rs` | The size of a day of the month and year grids on the screen, and the day at a place of the screen |
| `tui/keys.rs` | The table of the keys: what each key does and when the bottom rows show it |
| `tui/preview.rs` | The program that previews a note, from the config file |
| `tui/signals.rs` | The signals that end the interface from outside, such as SIGTERM. The interface gives the terminal back before it ends. |
| `tui/theme.rs` | The colors and the styles of the interface |
| `tui/view.rs` | The layout and the drawing of the interface |
| `tui/view/tests.rs` | The tests of the layout and the drawing |
| `tui/watch.rs` | The file watcher of the interface |
| `config.rs` | The config file of a device, and the choice of the vault folder |
| `init.rs` | `cairn init`: creates the vault, and writes the config file and the settings file of the vault with every setting |
| `serve.rs` | `cairn serve`: reads the `[serve]` settings and starts the server of `cairn-serve` |

To list the files, run this command from the repository root:

```sh
ls crates/cairn-cli/src crates/cairn-cli/src/tui crates/cairn-cli/src/tui/state crates/cairn-cli/src/tui/view
```

## `crates/cairn-serve`

| File | Contents |
|---|---|
| `Cargo.toml` | The manifest of the crate |
| `build.rs` | Bundles the TypeScript of the web UI, of its markdown editor, and of its service worker with `esbuild` |
| `src/lib.rs` | The options of the server, the routes, the run loop, and `/api/status` |
| `src/api.rs` | The read API: the data of each view, read from the vault for each request |
| `src/api/tests.rs` | The tests of the read API, on a vault in a temporary folder |
| `src/write.rs` | The write API: the changes of the tasks, the notes, the folders, and the templates, and the reads of the templates |
| `src/write/tests.rs` | The tests of the write API |
| `src/testing.rs` | The test vault and the requests that the tests of the API share |
| `src/timer.rs` | The timer API: the timer of the vault, the start of a phase, and the stop |
| `src/timer/tests.rs` | The tests of the timer API and of the stream of events |
| `src/events.rs` | The live updates: the watcher of the vault and the stream of Server-Sent Events |
| `src/model.rs` | The JSON types of the API. `web/src/api.ts` has a twin of each one. |
| `src/theme.rs` | The theme and the mode of the web app, from the config file |
| `src/assets.rs` | The embedded files of the web UI: the page, the bundles, the styles, the manifest, and the icons from `icons/` |
| `src/auth.rs` | The token check, the login page, and the cookie |
| `src/tests.rs` | The tests of the routes and of the token check |
| `web/index.html` | The page of the app |
| `web/login.html` | The login page for a server with a token |
| `web/manifest.webmanifest` | The manifest of the PWA: the name, the icons, and the start page |
| `web/worker/sw.ts` | The service worker: the copy of the files of the app, and the notifications |
| `web/worker/tsconfig.json` | The settings of `tsc` for the service worker, with the types of a worker |
| `web/src/pwa.ts` | The install of the app, the service worker, and the notifications of the system |
| `web/src/views/settings.ts` | The settings page of the browser |
| `web/app.css` | The styles, with the values of the `cairn` and `material` themes in light and dark |
| `web/src/main.ts` | The entry point: the routes after `#`, the counts in the navigation, and the keys |
| `web/src/api.ts` | The JSON API, with a type for each answer |
| `web/src/shell.ts` | The frame: the top bar, the navigation, the panes, and the More sheet of a phone |
| `web/src/dom.ts` | The helpers that build the DOM, the buttons, and the icons |
| `web/src/dialogs.ts` | The sheets over the page: a dialog, a form in a sheet, and the question before a delete |
| `web/src/labels.ts` | The names of the lists and of the phases of the timer |
| `web/src/editor.ts` | The markdown editor of a note, built on CodeMirror 6. The build makes this file its own bundle, `editor.js`. |
| `web/vendor/` | The CodeMirror 6 packages, kept in the repository. Its `README.md` lists them. |
| `web/src/dates.ts` | The counting and the formatting of dates |
| `web/src/theme.ts` | The theme and the mode of the browser |
| `web/src/tasks.ts` | A task in a list, and the details of a task |
| `web/src/actions.ts` | The changes of a task: done, reopen, edit, move, and delete |
| `web/src/timer.ts` | The timer: the chip of the top bar, the bar of a phone, and the sheet with the clock |
| `web/src/views/*.ts` | One file for each view: the lists, the agenda, the projects, the notes, and the review |
| `web/src/views/note-editor.ts` | The editor page of a note or a template, around the markdown editor |
| `web/src/views/templates.ts` | The templates of the notes: the list, and the forms that make, edit, and delete one |
| `web/src/views/common.ts` | The parts that the views share: the list of tasks, the headings, and the groups |
| `web/tsconfig.json` | The settings of `tsc`, which checks the types |

To list the files, run this command from the repository root:

```sh
ls crates/cairn-serve crates/cairn-serve/src crates/cairn-serve/src/api crates/cairn-serve/src/timer crates/cairn-serve/src/write crates/cairn-serve/web crates/cairn-serve/web/src crates/cairn-serve/web/src/views crates/cairn-serve/web/worker
```

## Other directories

The [README](../README.md#where-things-are-in-this-repository) lists the
other directories of the repository.
