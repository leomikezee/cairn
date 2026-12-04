//! The command-line grammar. Every task command is under `cairn task`,
//! every note command is under `cairn note`, and every timer command is
//! under `cairn pomo`.

use std::num::NonZeroUsize;
use std::path::PathBuf;

use cairn_core::vault::INBOX_NAME;
use cairn_core::{Date, ListKind, TaskRef};
use clap::{Parser, Subcommand};

use crate::app::{parse_date, parse_open_list};
use crate::config::VAULT_VARIABLE;

#[derive(Debug, Parser)]
#[command(
    name = "cairn",
    version,
    about = "Plain-text GTD, Zettelkasten, and pomodoro"
)]
pub struct Cli {
    /// The vault folder. This option overrides the config file.
    #[arg(long, global = true, env = VAULT_VARIABLE, value_name = "DIR")]
    pub vault: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a vault with its lists and folders, and make it the default vault
    Init {
        /// The folder. The default is the folder of --vault or CAIRN_VAULT,
        /// and then the current folder.
        path: Option<PathBuf>,
    },
    /// Print the skill that teaches an LLM the vault format and the commands
    Skill,
    /// Work with tasks
    #[command(subcommand)]
    Task(TaskCommand),
    /// Work with notes
    #[command(subcommand)]
    Note(NoteCommand),
    /// Use the pomodoro timer
    #[command(subcommand)]
    Pomo(PomoCommand),
    /// Open the full-screen interface
    Tui,
}

#[derive(Debug, Subcommand)]
pub enum PomoCommand {
    /// Start a work session
    Start {
        /// The task that you work on, in the form LIST:LINE
        task: Option<TaskRef>,
        /// The length in minutes. The default comes from the config file.
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
        minutes: Option<u32>,
    },
    /// Start a break. Cairn chooses a short break or a long break.
    Break {
        /// Start a long break
        #[arg(long)]
        long: bool,
        /// The length in minutes. The default comes from the config file.
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
        minutes: Option<u32>,
    },
    /// Show the timer
    Status {
        /// Print only the time that remains, for a prompt or a status bar.
        /// After the end of the timer, print that the phase is over.
        #[arg(long)]
        short: bool,
    },
    /// Stop the timer. A work session or a break that is over goes to the
    /// log.
    Stop,
    /// Wait until the timer ends, then ring the bell and notify
    Wait,
    /// Show the work sessions and the breaks in the log, with their totals
    Log {
        /// The number of days to show. 1 is today.
        #[arg(long, default_value_t = 1, value_name = "N")]
        days: u32,
    },
}

#[derive(Debug, Subcommand)]
pub enum TaskCommand {
    /// Add a task. The default list is the inbox.
    Add {
        /// The list: inbox or todo
        #[arg(short, long, default_value = INBOX_NAME, value_name = "LIST", value_parser = parse_open_list)]
        list: ListKind,
        /// Put the task at the top of the list
        #[arg(long)]
        top: bool,
        /// The text of the task
        #[arg(required = true)]
        text: Vec<String>,
    },
    /// Show tasks. Narrow the result with @context, +project, and words.
    List {
        /// Show only this list: inbox, todo, or done. Repeat the option for
        /// more lists. The tasks of the done list are completed, so add
        /// --done or --all to see them.
        #[arg(short, long = "list", value_name = "LIST")]
        lists: Vec<ListKind>,
        /// Show open and completed tasks
        #[arg(long)]
        all: bool,
        /// Show only completed tasks
        #[arg(long, conflicts_with = "all")]
        done: bool,
        /// Words such as @home, +kitchen, or tiles
        query: Vec<String>,
    },
    /// Show the tasks that you can do today. Leaves out the tasks that the
    /// [next] table of the config file hides.
    Next {
        /// Words such as @home, +kitchen, or tiles
        query: Vec<String>,
    },
    /// Process the inbox one capture at a time
    Inbox,
    /// Complete tasks
    Done {
        /// Tasks in the form LIST:LINE, such as todo:3
        #[arg(required = true, value_name = "TASK")]
        tasks: Vec<TaskRef>,
    },
    /// Reopen a completed task
    Reopen {
        /// The task in the form LIST:LINE
        task: TaskRef,
    },
    /// Move a task to another list
    Move {
        /// The task in the form LIST:LINE
        task: TaskRef,
        /// The destination: inbox, todo, or done
        list: ListKind,
        /// Put the task at the top of the list
        #[arg(long)]
        top: bool,
    },
    /// Add words to a task: +project, @context, or key:value
    Tag {
        /// The task in the form LIST:LINE
        task: TaskRef,
        /// Words such as +kitchen, @waiting, or due:2026-12-05
        #[arg(required = true, value_name = "WORD")]
        words: Vec<String>,
    },
    /// Remove words from a task: +project, @context, or a tag key
    Untag {
        /// The task in the form LIST:LINE
        task: TaskRef,
        /// Words such as +kitchen, @waiting, or due
        #[arg(required = true, value_name = "WORD")]
        words: Vec<String>,
    },
    /// Move a task to another line of the same list
    Reorder {
        /// The task in the form LIST:LINE
        task: TaskRef,
        /// The new line number
        line: NonZeroUsize,
    },
    /// Replace the whole line of a task. The new text sets the priority, the
    /// dates, and the completion mark too.
    Edit {
        /// The task in the form LIST:LINE
        task: TaskRef,
        /// The new text of the task
        #[arg(required = true)]
        text: Vec<String>,
    },
    /// Delete a task
    Rm {
        /// The task in the form LIST:LINE
        task: TaskRef,
    },
    /// Move all completed tasks to done.txt
    Archive,
    /// Show the tasks with a due date, with the earliest date first
    Agenda {
        /// The number of days after today to include
        #[arg(long, default_value_t = 7)]
        days: u32,
    },
    /// Show what a weekly review needs
    Review,
    /// Add the tasks of a todo.txt file to a list
    Import {
        /// The todo.txt file
        file: PathBuf,
        /// The list: inbox or todo
        #[arg(short, long, default_value = INBOX_NAME, value_name = "LIST", value_parser = parse_open_list)]
        list: ListKind,
    },
    /// Show the projects, with the number of open tasks and of next actions
    /// in each one
    Projects,
}

#[derive(Debug, Subcommand)]
pub enum NoteCommand {
    /// Create a note and open it in the editor of $VISUAL or $EDITOR
    New {
        /// The type of the note, such as fleeting, literature, or permanent
        #[arg(long = "type", value_name = "TYPE")]
        kind: Option<String>,
        /// A tag. Repeat the option for more tags.
        #[arg(short, long = "tag", value_name = "TAG")]
        tags: Vec<String>,
        /// A folder below notes/ for the note, such as projects/kitchen.
        /// Cairn creates the folder if it does not exist.
        #[arg(long, value_name = "DIR")]
        dir: Option<String>,
        /// A Handlebars template in notes/templates/, without .md
        #[arg(long, value_name = "NAME")]
        template: Option<String>,
        /// Do not open the note in the editor
        #[arg(long)]
        no_edit: bool,
        /// The title of the note
        #[arg(required = true)]
        title: Vec<String>,
    },
    /// Show all notes
    List {
        /// Show only the notes that have this tag
        #[arg(short, long, value_name = "TAG")]
        tag: Option<String>,
    },
    /// Show the notes that contain every word
    Find {
        #[arg(required = true)]
        query: Vec<String>,
    },
    /// Print a note
    Show {
        /// The id, the file name, the title, or an alias of the note
        note: String,
    },
    /// Open a note in the editor of $VISUAL or $EDITOR
    Open {
        /// The id, the file name, the title, or an alias of the note
        note: String,
    },
    /// Show the notes that link to a note
    Backlinks {
        /// The id, the file name, the title, or an alias of the note
        note: String,
    },
    /// Open the journal note of a day in the editor of $VISUAL or $EDITOR.
    /// Create the note first if the day has none.
    Journal {
        /// The day, as YYYY-MM-DD. The default is today.
        #[arg(value_name = "DATE", value_parser = parse_date)]
        date: Option<Date>,
        /// Do not open the note in the editor
        #[arg(long)]
        no_edit: bool,
    },
    /// Show what belongs to a note: its links, the notes that link to it,
    /// its projects, and the open tasks that refer to it
    Related {
        /// The id, the file name, the title, or an alias of the note
        note: String,
    },
    /// Show the wikilinks that match no note
    Check,
    /// Manage note templates in notes/templates/
    #[command(subcommand)]
    Template(TemplateCommand),
    /// Copy the Markdown files of a folder into notes/
    Import {
        /// The folder that contains the Markdown files
        dir: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum TemplateCommand {
    /// List the note templates in notes/templates/
    List,
    /// Create a template in notes/templates/ and open it in the editor
    New {
        /// Do not open the template in the editor
        #[arg(long)]
        no_edit: bool,
        /// The template name, such as meeting or work/standup
        name: String,
    },
    /// Print a template
    Show {
        /// The template name, without .md
        name: String,
    },
    /// Open a template in the editor of $VISUAL or $EDITOR
    Open {
        /// The template name, without .md
        name: String,
    },
    /// Delete a template
    Rm {
        /// The template name, without .md
        name: String,
    },
}
