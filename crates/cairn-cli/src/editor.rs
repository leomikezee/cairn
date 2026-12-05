//! The editor in `$VISUAL` or `$EDITOR`: the `line_arg` setting that opens
//! a file at a line, and the functions that open a file and wait for the
//! editor to exit.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use cairn_core::storage::SEPARATOR;

use crate::app::{run_command, CliError, CliResult, Ctx};

/// The text in a word of `line_arg` that becomes the line number.
pub const LINE_PLACEHOLDER: &str = "{line}";
/// The text in a word of `line_arg` that becomes the path of the file.
const FILE_PLACEHOLDER: &str = "{file}";
/// The character before a line number in the arguments of vi, vim, nano,
/// and emacs, as in `vim +3 todo.txt`.
pub const VI_LINE_PREFIX: char = '+';
/// The characters that start and end a placeholder.
const PLACEHOLDER_MARKS: [char; 2] = ['{', '}'];

/// The name of the editor setting in error messages.
const EDITOR_SETTING: &str = "the editor in $VISUAL or $EDITOR";

/// The line that a command prints in place of opening the editor when no
/// editor is set.
const NO_EDITOR_HINT: &str = "Set $EDITOR to open files from cairn.";

/// Returns the words of a `line_arg` setting, split by the quoting rules of
/// a shell. Returns an error if the setting has a quote without its end, or
/// a placeholder that Cairn does not know.
pub fn line_arg_words(line_arg: &str) -> CliResult<Vec<String>> {
    let words = shlex::split(line_arg).filter(|words| {
        words.iter().all(|word| {
            !word
                .replace(LINE_PLACEHOLDER, "")
                .replace(FILE_PLACEHOLDER, "")
                .contains(PLACEHOLDER_MARKS)
        })
    });
    words.ok_or_else(|| {
        CliError::Message(format!(
            "the config file is not valid: line_arg {line_arg:?} is not a list of arguments \
             with {LINE_PLACEHOLDER} and {FILE_PLACEHOLDER}"
        ))
    })
}

/// Opens a file of the vault in the editor and waits for the editor to
/// exit. Prints a hint if no editor is set. The full-screen interface calls
/// this function too, after it gives the terminal to the editor.
pub fn open(ctx: &mut Ctx<'_>, path: &str) -> CliResult<()> {
    let file = vault_file(ctx, path);
    open_file(ctx, &file)
}

/// Opens a file of the vault in the editor with the cursor on a line, and
/// waits for the editor to exit. The line number starts at 1. The
/// `line_arg` setting says how the editor reads the line.
pub fn open_at(ctx: &mut Ctx<'_>, path: &str, line: usize) -> CliResult<()> {
    let file = vault_file(ctx, path);
    let arguments = line_arguments(&ctx.config.line_arg(), line, &file)?;
    run_editor(ctx, arguments)
}

/// Opens any file path in the editor and waits for the editor to exit.
/// Prints a hint if no editor is set.
pub fn open_file(ctx: &mut Ctx<'_>, file: &Path) -> CliResult<()> {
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
    let mut arguments = Vec::new();
    let mut has_file = false;
    for word in line_arg_words(line_arg)? {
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
        writeln!(ctx.out, "{NO_EDITOR_HINT}")?;
        return Ok(());
    };
    // The editor value can contain arguments, as in `code --wait`.
    run_command(EDITOR_SETTING, editor, arguments)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use super::line_arguments;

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
}
