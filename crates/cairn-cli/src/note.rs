//! The `cairn note` commands.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use cairn_core::note::{
    create_template, list_templates, read_template, remove_template, NOTES_DIR, NOTE_EXTENSION,
};
use cairn_core::storage::{join, walk, SEPARATOR, VAULT_ROOT};
use cairn_core::task::PROJECT_PREFIX;
use cairn_core::{DirStorage, Link, NewNote, Note, NoteIndex, Related, Storage, Vault};

use crate::app::{command_line, fail, join_words, task_ref, CliResult, Ctx};
use crate::cli::{NoteCommand, TemplateCommand};
use crate::config::{FILE_PLACEHOLDER, LINE_PLACEHOLDER};

pub fn run(command: NoteCommand, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let mut index = NoteIndex::load(&ctx.storage)?;
    match command {
        NoteCommand::New {
            kind,
            tags,
            dir,
            template,
            no_edit,
            title,
        } => {
            let id = index.free_id(ctx.today, ctx.hour, ctx.minute)?;
            let tags: Vec<&str> = tags.iter().map(String::as_str).collect();
            let new_note = NewNote {
                title: &join_words(&title),
                kind: kind.as_deref(),
                tags: &tags,
                folder: dir.as_deref().unwrap_or_default(),
            };
            let note = match template.as_deref() {
                Some(name) => index.create_from_template(
                    &mut ctx.storage,
                    &id,
                    &new_note,
                    name,
                    ctx.today,
                    ctx.hour,
                    ctx.minute,
                )?,
                None => index.create(&mut ctx.storage, &id, &new_note)?,
            };
            writeln!(ctx.out, "{}", note.path)?;
            if !no_edit {
                open_in_editor(ctx, &note.path)?;
            }
        }
        NoteCommand::List { tag } => {
            let notes: Vec<&Note> = match &tag {
                Some(tag) => index.tagged(tag),
                None => index.notes().iter().collect(),
            };
            print_notes(ctx, &notes)?;
        }
        NoteCommand::Find { query } => {
            print_notes(ctx, &index.search(&join_words(&query)))?;
        }
        NoteCommand::Show { note } => {
            let note = find(&index, &note)?;
            write!(ctx.out, "{}", note.text)?;
        }
        NoteCommand::Open { note } => {
            let path = find(&index, &note)?.path.clone();
            open_in_editor(ctx, &path)?;
        }
        NoteCommand::Backlinks { note } => {
            let note = find(&index, &note)?;
            print_notes(ctx, &index.backlinks(note))?;
        }
        NoteCommand::Journal { date, no_edit } => {
            let day = date.unwrap_or(ctx.today);
            let note = index.journal(&mut ctx.storage, day)?;
            writeln!(ctx.out, "{}", note.path)?;
            if !no_edit {
                open_in_editor(ctx, &note.path)?;
            }
        }
        NoteCommand::Related { note } => {
            let note = find(&index, &note)?;
            // The tasks and the projects of a note come from the todo
            // lists, with the tag keys of the settings.
            let vault = Vault::load(&ctx.storage)?.with_rules(ctx.rules.clone());
            print_related(ctx, &index.related(&vault, note))?;
        }
        NoteCommand::Check => {
            for (path, target) in index.broken_links() {
                writeln!(ctx.out, "{path}  [[{target}]]")?;
            }
        }
        NoteCommand::Template(command) => run_template(command, ctx)?,
        NoteCommand::Import { dir } => {
            if !dir.is_dir() {
                return fail(format!("{} is not a folder", dir.display()));
            }
            let source = DirStorage::new(&dir);
            let mut copied = 0;
            let mut skipped = 0;
            for path in walk(&source, VAULT_ROOT)? {
                if !path.ends_with(NOTE_EXTENSION) {
                    continue;
                }
                let target = join(NOTES_DIR, &path);
                // Never replace a note that is already in the vault.
                if ctx.storage.exists(&target)? {
                    skipped += 1;
                    continue;
                }
                if let Some(text) = source.read(&path)? {
                    ctx.storage.write(&target, &text)?;
                    copied += 1;
                }
            }
            writeln!(
                ctx.out,
                "imported {copied} notes, skipped {skipped} that already exist"
            )?;
        }
    }
    Ok(())
}

fn run_template(command: TemplateCommand, ctx: &mut Ctx<'_>) -> CliResult<()> {
    match command {
        TemplateCommand::List => {
            for name in list_templates(&ctx.storage)? {
                writeln!(ctx.out, "{name}")?;
            }
        }
        TemplateCommand::New { no_edit, name } => {
            let path = create_template(&mut ctx.storage, &name)?;
            writeln!(ctx.out, "{path}")?;
            if !no_edit {
                open_in_editor(ctx, &path)?;
            }
        }
        TemplateCommand::Show { name } => {
            let (_, text) = read_template(&ctx.storage, &name)?;
            write!(ctx.out, "{text}")?;
        }
        TemplateCommand::Open { name } => {
            let (path, _) = read_template(&ctx.storage, &name)?;
            open_in_editor(ctx, &path)?;
        }
        TemplateCommand::Rm { name } => {
            let path = remove_template(&mut ctx.storage, &name)?;
            writeln!(ctx.out, "removed  {path}")?;
        }
    }
    Ok(())
}

fn find<'a>(index: &'a NoteIndex, target: &str) -> CliResult<&'a Note> {
    match index.resolve(target) {
        Some(note) => Ok(note),
        None => fail(format!(
            "no note has the id, file name, title, or alias {target:?}"
        )),
    }
}

/// Returns the line of a note in a list: its id in a column of a width,
/// and its label. A new journal note has no label yet, so its line is the
/// id alone.
fn note_line(note: &Note, width: usize) -> String {
    let line = format!("{:<width$}  {}", note.id, note.label());
    line.trim_end().to_string()
}

/// Prints the id and the label of each note.
fn print_notes(ctx: &mut Ctx<'_>, notes: &[&Note]) -> CliResult<()> {
    let width = notes.iter().map(|note| note.id.len()).max().unwrap_or(0);
    for note in notes {
        writeln!(ctx.out, "{}", note_line(note, width))?;
    }
    Ok(())
}

/// Prints the things that belong to a note in four groups. Each group has
/// a line with its name and its count, and then one line for each thing, as
/// `cairn task review` prints its groups.
fn print_related(ctx: &mut Ctx<'_>, related: &Related<'_>) -> CliResult<()> {
    writeln!(ctx.out, "Links to: {}", related.links.len())?;
    for link in &related.links {
        match link {
            Link::To(note) => writeln!(ctx.out, "  {}", note_line(note, 0))?,
            Link::Broken(text) => writeln!(ctx.out, "  {text}  (no such note)")?,
        }
    }
    writeln!(ctx.out, "Linked from: {}", related.backlinks.len())?;
    for note in &related.backlinks {
        writeln!(ctx.out, "  {}", note_line(note, 0))?;
    }
    writeln!(ctx.out, "Projects: {}", related.projects.len())?;
    for name in &related.projects {
        writeln!(ctx.out, "  {PROJECT_PREFIX}{name}")?;
    }
    writeln!(ctx.out, "Tasks: {}", related.tasks.len())?;
    for entry in &related.tasks {
        writeln!(
            ctx.out,
            "  {}  {}",
            task_ref(entry.list, entry.index),
            entry.task
        )?;
    }
    Ok(())
}

/// Opens a file of the vault in the editor and waits for the editor to
/// exit. Prints a hint if no editor is set. The full-screen interface calls
/// this function too, after it gives the terminal to the editor.
pub fn open_in_editor(ctx: &mut Ctx<'_>, path: &str) -> CliResult<()> {
    let file = vault_file(ctx, path);
    open_file_in_editor(ctx, &file)
}

/// Opens a file of the vault in the editor with the cursor on a line, and
/// waits for the editor to exit. The line number starts at 1. The
/// `line_arg` setting says how the editor reads the line.
pub fn open_in_editor_at(ctx: &mut Ctx<'_>, path: &str, line: usize) -> CliResult<()> {
    let file = vault_file(ctx, path);
    let arguments = line_arguments(&ctx.line_arg, line, &file)?;
    run_editor(ctx, arguments)
}

/// Opens any file path in the editor and waits for the editor to exit.
/// Prints a hint if no editor is set.
pub fn open_file_in_editor(ctx: &mut Ctx<'_>, file: &Path) -> CliResult<()> {
    run_editor(ctx, vec![file.as_os_str().to_os_string()])
}

/// Returns the path on disk of a file of the vault.
fn vault_file(ctx: &Ctx<'_>, path: &str) -> PathBuf {
    let mut file = ctx.storage.root().to_path_buf();
    for part in path.split(SEPARATOR) {
        file.push(part);
    }
    file
}

/// Returns the arguments that open `file` at `line`, from the `line_arg`
/// setting. Each word of the setting gets the line number in place of
/// `{line}` and the path in place of `{file}`. If no word has `{file}`,
/// the path follows the words.
fn line_arguments(line_arg: &str, line: usize, file: &Path) -> CliResult<Vec<OsString>> {
    // The config file checks the setting, so this error is rare.
    let Some(words) = shlex::split(line_arg) else {
        return fail(format!("line_arg {line_arg:?} has a quote without its end"));
    };
    let mut arguments = Vec::new();
    let mut has_file = false;
    for word in words {
        let word = word.replace(LINE_PLACEHOLDER, &line.to_string());
        // The path can be text that is not valid UTF-8, so the argument is
        // built from parts and not with `replace`.
        let mut parts = word.split(FILE_PLACEHOLDER);
        let mut argument = OsString::from(parts.next().unwrap_or_default());
        for part in parts {
            argument.push(file);
            argument.push(part);
            has_file = true;
        }
        arguments.push(argument);
    }
    if !has_file {
        arguments.push(file.as_os_str().to_os_string());
    }
    Ok(arguments)
}

/// Runs the editor with `arguments` after the arguments of `$VISUAL` or
/// `$EDITOR`, and waits for the editor to exit. Prints a hint if no editor
/// is set.
fn run_editor(ctx: &mut Ctx<'_>, arguments: Vec<OsString>) -> CliResult<()> {
    let Some(editor) = &ctx.editor else {
        writeln!(ctx.out, "Set $EDITOR to open notes from cairn.")?;
        return Ok(());
    };
    // The editor value can contain arguments, as in `code --wait`.
    let (program, editor_arguments) = command_line("the editor in $VISUAL or $EDITOR", editor)?;
    let status = Command::new(&program)
        .args(editor_arguments)
        .args(arguments)
        .status()?;
    if !status.success() {
        return fail(format!("{program} exited with {status}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use super::line_arguments;
    use crate::app::testing::{cairn, file};

    #[test]
    fn the_line_argument_puts_the_line_and_the_file_in_place() {
        let file = Path::new("/vault/todo.txt");
        let words =
            |line_arg: &str| -> Vec<OsString> { line_arguments(line_arg, 3, file).unwrap() };
        let strings =
            |words: &[&str]| -> Vec<OsString> { words.iter().map(OsString::from).collect() };
        // Without `{file}`, the path follows the words.
        assert_eq!(words("+{line}"), strings(&["+3", "/vault/todo.txt"]));
        assert_eq!(words("{file}:{line}"), strings(&["/vault/todo.txt:3"]));
        assert_eq!(
            words("-g {file}:{line}"),
            strings(&["-g", "/vault/todo.txt:3"])
        );
        // An empty value opens the file at its start.
        assert_eq!(words(""), strings(&["/vault/todo.txt"]));
        assert!(line_arguments("'+{line}", 3, file).is_err());
    }

    #[test]
    fn creates_lists_and_finds_notes() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        let created = cairn(
            dir,
            &[
                "note",
                "new",
                "--type",
                "permanent",
                "-t",
                "sync",
                "Sync",
                "design",
            ],
        )
        .unwrap();
        assert_eq!(
            created,
            "notes/202611271030-sync-design.md\nSet $EDITOR to open notes from cairn.\n"
        );
        // A second note in the same minute gets the next minute as its id.
        assert_eq!(
            cairn(dir, &["note", "new", "--no-edit", "Merge"]).unwrap(),
            "notes/202611271031-merge.md\n"
        );
        assert_eq!(
            cairn(dir, &["note", "list"]).unwrap(),
            "202611271030  Sync design\n202611271031  Merge\n"
        );
        assert_eq!(
            cairn(dir, &["note", "list", "--tag", "sync"]).unwrap(),
            "202611271030  Sync design\n"
        );
        assert_eq!(
            cairn(dir, &["note", "find", "merge"]).unwrap(),
            "202611271031  Merge\n"
        );
        let shown = cairn(dir, &["note", "show", "sync design"]).unwrap();
        assert_eq!(shown, file(dir, "notes/202611271030-sync-design.md"));
        assert!(shown.contains("title: Sync design"), "{shown}");
    }

    #[test]
    fn shows_backlinks_and_broken_links() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        std::fs::write(
            dir.join("notes/a.md"),
            "# Alpha\n\nSee [[b]] and [[ghost]].\n",
        )
        .unwrap();
        std::fs::write(dir.join("notes/b.md"), "# Beta\n").unwrap();
        assert_eq!(
            cairn(dir, &["note", "backlinks", "Beta"]).unwrap(),
            "a  Alpha\n"
        );
        assert_eq!(
            cairn(dir, &["note", "check"]).unwrap(),
            "notes/a.md  [[ghost]]\n"
        );
        assert!(cairn(dir, &["note", "show", "ghost"]).is_err());
    }

    #[test]
    fn creates_a_note_in_a_folder_below_notes() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        let new = [
            "note",
            "new",
            "--no-edit",
            "--dir",
            "projects/kitchen",
            "Tile choices",
        ];
        assert_eq!(
            cairn(dir, &new).unwrap(),
            "notes/projects/kitchen/202611271030-tile-choices.md\n"
        );
        assert!(dir
            .join("notes/projects/kitchen/202611271030-tile-choices.md")
            .exists());
        // The other commands find the note in its folder.
        assert_eq!(
            cairn(dir, &["note", "list"]).unwrap(),
            "202611271030  Tile choices\n"
        );
        // A folder cannot leave `notes/`.
        let outside = ["note", "new", "--no-edit", "--dir", "../journal", "Out"];
        assert!(cairn(dir, &outside).is_err());
        assert!(!dir.join("journal").exists());
    }

    #[test]
    fn creates_the_journal_note_of_a_day_and_keeps_one_that_exists() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        // Without a date, the day is today. The test clock is 2026-11-27.
        let journal = ["note", "journal", "--no-edit"];
        assert_eq!(cairn(dir, &journal).unwrap(), "journal/2026-11-27.md\n");
        assert_eq!(file(dir, "journal/2026-11-27.md"), "# 2026-11-27\n");

        // A second run does not change what a person wrote in the note.
        std::fs::write(dir.join("journal/2026-11-27.md"), "# Friday\n\nNotes.\n").unwrap();
        assert_eq!(cairn(dir, &journal).unwrap(), "journal/2026-11-27.md\n");
        assert_eq!(file(dir, "journal/2026-11-27.md"), "# Friday\n\nNotes.\n");

        // A date selects another day. A text that is not a date is an
        // error, and no file is written.
        assert_eq!(
            cairn(dir, &["note", "journal", "2026-12-01", "--no-edit"]).unwrap(),
            "journal/2026-12-01.md\n"
        );
        assert!(cairn(dir, &["note", "journal", "tomorrow"]).is_err());
        assert!(!dir.join("journal/tomorrow.md").exists());
    }

    #[test]
    fn shows_what_belongs_to_a_note() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::create_dir(dir.join("notes")).unwrap();
        std::fs::write(
            dir.join("notes/tiles.md"),
            "---\ntags: [Work]\n---\n# Tiles\n\nSee [[grout]] and [[missing]].\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("notes/grout.md"),
            "# Grout\n\nBack to [[tiles]].\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("todo.txt"),
            "Order tiles +kitchen note:tiles\nCall Bob +work\nx 2026-11-20 Old note:tiles\n",
        )
        .unwrap();
        assert_eq!(
            cairn(dir, &["note", "related", "Tiles"]).unwrap(),
            "Links to: 2\n\
             \x20 grout  Grout\n\
             \x20 missing  (no such note)\n\
             Linked from: 1\n\
             \x20 grout  Grout\n\
             Projects: 2\n\
             \x20 +kitchen\n\
             \x20 +work\n\
             Tasks: 1\n\
             \x20 todo:1  Order tiles +kitchen note:tiles\n"
        );
        // A note with nothing still has the four groups, so that a script
        // can read the counts.
        std::fs::write(dir.join("notes/alone.md"), "# Alone\n").unwrap();
        assert_eq!(
            cairn(dir, &["note", "related", "alone"]).unwrap(),
            "Links to: 0\nLinked from: 0\nProjects: 0\nTasks: 0\n"
        );
        assert!(cairn(dir, &["note", "related", "nothing"]).is_err());
    }

    #[test]
    fn imports_markdown_files_and_keeps_existing_notes() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        std::fs::write(dir.join("notes/keep.md"), "mine\n").unwrap();

        let source = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(source.path().join("deep")).unwrap();
        std::fs::write(source.path().join("keep.md"), "theirs\n").unwrap();
        std::fs::write(source.path().join("new.md"), "new\n").unwrap();
        std::fs::write(source.path().join("deep/nested.md"), "nested\n").unwrap();
        std::fs::write(source.path().join("image.png"), "png").unwrap();

        let import = ["note", "import", source.path().to_str().unwrap()];
        assert_eq!(
            cairn(dir, &import).unwrap(),
            "imported 2 notes, skipped 1 that already exist\n"
        );
        // The copies have the same paths and the same text as the sources.
        assert_eq!(file(dir, "notes/keep.md"), "mine\n");
        assert_eq!(file(dir, "notes/new.md"), "new\n");
        assert_eq!(file(dir, "notes/deep/nested.md"), "nested\n");
        assert_eq!(file(dir, "notes/image.png"), "");

        // A second import adds nothing.
        assert_eq!(
            cairn(dir, &import).unwrap(),
            "imported 0 notes, skipped 3 that already exist\n"
        );
    }

    #[test]
    fn manages_templates_and_creates_notes_from_them() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();

        assert_eq!(
            cairn(
                dir,
                &["note", "template", "new", "--no-edit", "work/standup"],
            )
            .unwrap(),
            "notes/templates/work/standup.md\n"
        );
        assert_eq!(
            cairn(dir, &["note", "template", "show", "work/standup"]).unwrap(),
            "---\nid: \"{{id}}\"\ntitle: \"{{title}}\"\n---\n\n# {{title}}\n"
        );
        assert_eq!(
            cairn(dir, &["note", "template", "open", "work/standup"]).unwrap(),
            "Set $EDITOR to open notes from cairn.\n"
        );

        std::fs::write(
            dir.join("notes/templates/meeting.md"),
            "---\nid: \"{{id}}\"\ntitle: \"{{title}}\"\ntype: meeting\n---\n\n# {{title}} ({{date}})\n",
        )
        .unwrap();

        assert_eq!(
            cairn(dir, &["note", "template", "list"]).unwrap(),
            "meeting\nwork/standup\n"
        );
        assert_eq!(
            cairn(
                dir,
                &[
                    "note",
                    "new",
                    "--no-edit",
                    "--template",
                    "meeting",
                    "Weekly",
                    "sync",
                ],
            )
            .unwrap(),
            "notes/202611271030-weekly-sync.md\n"
        );
        assert_eq!(
            file(dir, "notes/202611271030-weekly-sync.md"),
            "---\nid: \"202611271030\"\ntitle: \"Weekly sync\"\ntype: meeting\n---\n\n# Weekly sync (2026-11-27)\n"
        );
        assert_eq!(
            cairn(dir, &["note", "template", "rm", "work/standup"]).unwrap(),
            "removed  notes/templates/work/standup.md\n"
        );
        assert_eq!(
            cairn(dir, &["note", "template", "list"]).unwrap(),
            "meeting\n"
        );
        assert!(cairn(
            dir,
            &["note", "new", "--no-edit", "--template", "missing", "Nope"],
        )
        .is_err());
    }
}
