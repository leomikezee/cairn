//! The `cairn` command.
//!
//! This file reads the arguments, the environment, and the config file,
//! which `cairn-core` must not read, and the settings file of the vault. [`app`] reads the clock. The modules
//! [`task`], [`note`], [`pomo`], and [`tui`] run the commands.

mod app;
mod cli;
mod config;
mod note;
mod pomo;
mod task;
mod tui;

use std::io;
use std::process::ExitCode;

use cairn_core::{DirStorage, Settings};
use clap::Parser;

use crate::app::{fail, CliError, CliResult, Clock, Ctx};
use crate::cli::{Cli, Command};

/// The environment variables that name the editor, in the order of use.
const EDITOR_VARIABLES: [&str; 2] = ["VISUAL", "EDITOR"];
/// The name of the command, at the start of an error message.
const COMMAND_NAME: &str = "cairn";
/// The environment variable that turns the colors off.
const NO_COLOR_VARIABLE: &str = "NO_COLOR";

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        // The reader of the output closed it, as `head` does after its last
        // line. That reader has what it wants, so the command succeeded.
        Err(CliError::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{COMMAND_NAME}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> CliResult<()> {
    let mut out = io::stdout().lock();
    match cli.command {
        Command::Init { path } => config::init(path.or(cli.vault), &mut out),
        // The skill does not depend on a vault, so this arm resolves none.
        Command::Skill => app::print_skill(&mut out),
        command => {
            let config_path = config::config_path();
            let config = match &config_path {
                Some(path) => config::load(path)?,
                None => config::Config::default(),
            };
            let no_color = no_color();
            let vault = config::resolve_vault(cli.vault, &config)?;
            let Some(clock) = Clock::read() else {
                return fail("the system clock has a date that Cairn does not support");
            };
            let Some(state_dir) = config::state_dir() else {
                return fail("this platform has no folder for the state of Cairn");
            };
            let storage = DirStorage::new(vault);
            let settings = Settings::load(&storage)?;
            let mut ctx = Ctx {
                storage,
                today: clock.today,
                hour: clock.hour,
                minute: clock.minute,
                editor: editor(),
                line_arg: config.line_arg(),
                config_path,
                no_color,
                rules: settings.rules(),
                now: clock.now,
                state_dir,
                lengths: settings.lengths(),
                on_finish: config.on_finish(),
                mouse: config.mouse(),
                ganzhi: settings.ganzhi(),
                theme: config.theme(no_color),
                preview_command: config.preview_command(),
                out: &mut out,
            };
            app::run(command, &mut ctx)
        }
    }
}

/// Returns true if the environment asks for no colors. The variable counts
/// when it is set to a value that is not empty, as <https://no-color.org>
/// says.
fn no_color() -> bool {
    std::env::var_os(NO_COLOR_VARIABLE).is_some_and(|value| !value.is_empty())
}

/// Returns the editor command from `$VISUAL`, or from `$EDITOR` if
/// `$VISUAL` is not set or is blank. Returns `None` if both are.
fn editor() -> Option<String> {
    EDITOR_VARIABLES
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.trim().is_empty())
}
