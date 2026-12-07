//! The external commands that a setting or an environment variable names:
//! the editor, the command at the end of a timer, and the program that
//! previews a note.

use std::ffi::OsStr;
use std::process::Command;

use crate::app::{CliResult, fail};

/// Splits a command from a setting or from an environment variable into
/// the program and its arguments. `name` is the name of the setting, for
/// the error message.
///
/// The words follow the quoting rules of a shell, so a quoted argument can
/// contain spaces, as in `notify-send "Cairn timer"`. Cairn runs the
/// program directly and not in a shell, so a pipe or a variable has no
/// meaning. Returns an error for a command without a word, and for a quote
/// that does not end.
pub fn command_line(name: &str, command: &str) -> CliResult<(String, Vec<String>)> {
    let mut words = shlex::split(command).unwrap_or_default().into_iter();
    match words.next() {
        Some(program) => Ok((program, words.collect())),
        None => fail(format!(
            "{name} is not a command: {command:?}. A command is a program and its arguments, \
             and each quote needs its end."
        )),
    }
}

/// Runs a command as [`command_line`] splits it, with `extra` after its own
/// arguments, and waits for it to exit. Returns an error if the program
/// fails.
pub fn run_command<S: AsRef<OsStr>>(
    name: &str,
    command: &str,
    extra: impl IntoIterator<Item = S>,
) -> CliResult<()> {
    let (program, arguments) = command_line(name, command)?;
    let status = Command::new(&program)
        .args(arguments)
        .args(extra)
        .status()?;
    if !status.success() {
        return fail(format!("{name}: {program} exited with {status}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_splits_into_a_program_and_arguments() {
        let words = |command| command_line("on_finish", command).unwrap();
        assert_eq!(words("bat"), ("bat".to_string(), Vec::new()));
        assert_eq!(
            words("code --wait"),
            ("code".to_string(), vec!["--wait".to_string()])
        );
        // A quoted argument keeps its spaces, and so does a quoted program.
        assert_eq!(
            words("notify-send 'Cairn timer' \"is over\""),
            (
                "notify-send".to_string(),
                vec!["Cairn timer".to_string(), "is over".to_string()]
            )
        );
        assert_eq!(
            words("'/opt/my editor/bin/edit' -w"),
            (
                "/opt/my editor/bin/edit".to_string(),
                vec!["-w".to_string()]
            )
        );
        // No word and a quote without its end are errors that name the
        // setting.
        for command in ["", "   ", "notify-send 'Cairn"] {
            let error = command_line("on_finish", command).unwrap_err();
            assert!(error.to_string().starts_with("on_finish is not"), "{error}");
        }
    }
}
