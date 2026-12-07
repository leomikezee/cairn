//! The `cairn note` commands.

use cairn_core::note::{edit_template, list_templates};
use cairn_core::task::PROJECT_PREFIX;
use cairn_core::{Link, NewNote, Note, NoteIndex, Related, Vault};

use crate::app::{CliResult, Ctx, entry_line, fail, join_words};
use crate::cli::{NoteCommand, TemplateCommand};
use crate::editor;

pub fn run(command: NoteCommand, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let mut index = NoteIndex::load(&ctx.storage)?;
    match command {
        NoteCommand::Add {
            kind,
            tags,
            dir,
            template,
            no_edit,
            title,
        } => {
            let id = index.free_id(ctx.clock.local)?;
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
                    ctx.clock.local,
                )?,
                None => index.create(&mut ctx.storage, &id, &new_note)?,
            };
            writeln!(ctx.out, "{}", note.path)?;
            if !no_edit {
                editor::open(ctx, &note.path)?;
            }
        }
        NoteCommand::List { tag, query } => {
            let mut notes: Vec<&Note> = if query.is_empty() {
                index.notes().iter().collect()
            } else {
                index.search(&join_words(&query))
            };
            if let Some(tag) = &tag {
                let tagged = index.tagged(tag);
                notes.retain(|note| tagged.iter().any(|other| other.path == note.path));
            }
            print_notes(ctx, &notes)?;
        }
        NoteCommand::Show { note } => {
            let note = find(&index, &note)?;
            write!(ctx.out, "{}", note.text)?;
        }
        NoteCommand::Edit { note } => {
            let path = find(&index, &note)?.path.clone();
            editor::open(ctx, &path)?;
        }
        NoteCommand::Journal { date, no_edit } => {
            let day = date.unwrap_or(ctx.clock.today());
            let note = index.journal(&mut ctx.storage, day)?;
            writeln!(ctx.out, "{}", note.path)?;
            if !no_edit {
                editor::open(ctx, &note.path)?;
            }
        }
        NoteCommand::Related { note } => {
            let note = find(&index, &note)?;
            // The tasks and the projects of a note come from the todo
            // lists.
            let vault = Vault::load(&ctx.storage)?;
            print_related(ctx, &index.related(&vault, note))?;
        }
        NoteCommand::Check => {
            for (path, target) in index.broken_links() {
                writeln!(ctx.out, "{path}  [[{target}]]")?;
            }
        }
        NoteCommand::Template(command) => run_template(command, ctx)?,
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
        TemplateCommand::Edit { name } => {
            let (path, _) = edit_template(&mut ctx.storage, &name)?;
            writeln!(ctx.out, "{path}")?;
            editor::open(ctx, &path)?;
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
        writeln!(ctx.out, "  {}", entry_line(entry))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::app::testing::{cairn, file};

    #[test]
    fn creates_lists_and_finds_notes() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        let created = cairn(
            dir,
            &[
                "note",
                "add",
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
            "notes/202611271030-sync-design.md\nSet $EDITOR to open files from cairn.\n"
        );
        // A second note in the same minute gets the next minute as its id.
        assert_eq!(
            cairn(dir, &["note", "add", "--no-edit", "Merge"]).unwrap(),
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
        // Words narrow the list to the notes that contain every word, and a
        // tag narrows it further.
        assert_eq!(
            cairn(dir, &["note", "list", "merge"]).unwrap(),
            "202611271031  Merge\n"
        );
        assert_eq!(
            cairn(dir, &["note", "list", "design", "--tag", "sync"]).unwrap(),
            "202611271030  Sync design\n"
        );
        assert_eq!(
            cairn(dir, &["note", "list", "merge", "--tag", "sync"]).unwrap(),
            ""
        );
        let shown = cairn(dir, &["note", "show", "sync design"]).unwrap();
        assert_eq!(shown, file(dir, "notes/202611271030-sync-design.md"));
        assert!(shown.contains("title: Sync design"), "{shown}");
        // The tests have no editor, so `edit` prints the hint.
        assert_eq!(
            cairn(dir, &["note", "edit", "merge"]).unwrap(),
            "Set $EDITOR to open files from cairn.\n"
        );
        assert!(cairn(dir, &["note", "edit", "nothing"]).is_err());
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
            cairn(dir, &["note", "related", "Beta"]).unwrap(),
            "Links to: 0\nLinked from: 1\n  a  Alpha\nProjects: 0\nTasks: 0\n"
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
            "add",
            "--no-edit",
            "--dir",
            "projects/kitchen",
            "Tile choices",
        ];
        assert_eq!(
            cairn(dir, &new).unwrap(),
            "notes/projects/kitchen/202611271030-tile-choices.md\n"
        );
        assert!(
            dir.join("notes/projects/kitchen/202611271030-tile-choices.md")
                .exists()
        );
        // The other commands find the note in its folder.
        assert_eq!(
            cairn(dir, &["note", "list"]).unwrap(),
            "202611271030  Tile choices\n"
        );
        // A folder cannot leave `notes/`.
        let outside = ["note", "add", "--no-edit", "--dir", "../journal", "Out"];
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
    fn manages_templates_and_creates_notes_from_them() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();

        // The tests have no editor, so the command prints the path and the
        // hint. A missing template gets the starter text.
        let edit = ["note", "template", "edit", "work/standup"];
        let printed = "notes/templates/work/standup.md\nSet $EDITOR to open files from cairn.\n";
        assert_eq!(cairn(dir, &edit).unwrap(), printed);
        let starter = "---\nid: \"{{id}}\"\ntitle: {{yaml title}}\n---\n\n# {{title}}\n";
        assert_eq!(file(dir, "notes/templates/work/standup.md"), starter);
        // A template that exists keeps its text.
        std::fs::write(dir.join("notes/templates/work/standup.md"), "# Mine\n").unwrap();
        assert_eq!(cairn(dir, &edit).unwrap(), printed);
        assert_eq!(file(dir, "notes/templates/work/standup.md"), "# Mine\n");
        // A name that leaves the folder of the templates is an error.
        assert!(cairn(dir, &["note", "template", "edit", "../escape"]).is_err());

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
                    "add",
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
        assert!(
            cairn(
                dir,
                &["note", "add", "--no-edit", "--template", "missing", "Nope"],
            )
            .is_err()
        );
    }
}
