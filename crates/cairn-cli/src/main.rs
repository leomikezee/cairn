//! The `cairn` command.
//!
//! This file reads everything that `cairn-core` must not read: the
//! arguments, the clock, the environment, and the config file. The modules
//! [`task`] and [`note`] run the commands.

mod app;
mod cli;
mod config;
mod note;
mod pomo;
mod task;
mod tui;

use std::io;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use cairn_core::{Date, DirStorage};
use clap::Parser;

use crate::app::{fail, CliResult, Ctx};
use crate::cli::{Cli, Command};

/// The environment variables that name the editor, in the order of use.
const EDITOR_VARIABLES: [&str; 2] = ["VISUAL", "EDITOR"];
/// The name of the command, at the start of an error message.
const COMMAND_NAME: &str = "cairn";

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{COMMAND_NAME}: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> CliResult<()> {
    let mut out = io::stdout().lock();
    let mut input = io::stdin().lock();
    match cli.command {
        Command::Init { path } => config::init(path.or(cli.vault), &mut out),
        // The skill does not depend on a vault, so no vault is resolved.
        Command::Skill => app::print_skill(&mut out),
        command => {
            let config = config::load_config()?;
            let vault = config::resolve_vault(cli.vault, &config)?;
            let now = jiff::ZonedDateTime::now();
            let Some(today) =
                Date::new(i32::from(now.year()), now.month() as u32, now.day() as u32)
            else {
                return fail("the system clock has a date that Cairn does not support");
            };
            let Some(state_dir) = config::state_dir() else {
                return fail("this platform has no folder for the state of Cairn");
            };
            // A clock before 1970 gives 0. The timer then only shows a
            // wrong time, and no command fails.
            let seconds = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            let mut ctx = Ctx {
                storage: DirStorage::new(vault),
                today,
                hour: now.hour() as u32,
                minute: now.minute() as u32,
                editor: editor(),
                rules: config.rules(),
                now: i64::try_from(seconds).unwrap_or(i64::MAX),
                state_dir,
                lengths: config.lengths(),
                on_finish: config.on_finish(),
                mouse: config.mouse(),
                out: &mut out,
                input: &mut input,
            };
            app::run(command, &mut ctx)
        }
    }
}

/// Returns the editor command from `$VISUAL`, or from `$EDITOR` if
/// `$VISUAL` is not set.
fn editor() -> Option<String> {
    EDITOR_VARIABLES
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.trim().is_empty())
}
