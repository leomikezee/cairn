// The JSON API of `cairn serve`. Each type matches a type that the server
// sends. Most of them are in crates/cairn-serve/src/model.rs. Each function
// matches one route of the server. The reads are in api.rs, the changes in
// write.rs, the timer in timer.rs, and the status in lib.rs. A date is a
// text in the form YYYY-MM-DD.

/** The answer of `/api/status`. */
export interface Status {
  /** The version of Cairn. */
  version: string;
  /** The name of the vault folder. */
  vault: string;
  /** The theme of a browser that has not chosen one: `cairn` or `material`. */
  theme: string;
  /** The mode of a browser that has not chosen one: `auto`, `light`, or `dark`. */
  mode: string;
  /** True if the server has a token, so this browser can log out. */
  login: boolean;
}

/** The kind of one part of a task line. */
export type PartKind =
  | "space"
  | "completion"
  | "date"
  | "priority"
  | "project"
  | "context"
  | "due"
  | "tag"
  | "text";

export interface Part {
  text: string;
  kind: PartKind;
}

export type ListName = "inbox" | "todo" | "done";

export interface Task {
  /** The reference with the code of the line, such as `todo:3:k7q`. */
  ref: string;
  list: ListName;
  /** The line number in the file. The first line is 1. */
  line: number;
  /** The whole line, as it is in the file. */
  text: string;
  /** The text after the completion mark, the priority, and the dates. */
  body: string;
  completed: boolean;
  priority: string | null;
  created: string | null;
  completed_on: string | null;
  due: string | null;
  /** True if the task is open and its due date is before the date of the server. */
  overdue: boolean;
  /** How the task repeats. `null` for a task that does not repeat. */
  recurrence: Recurrence | null;
  projects: string[];
  contexts: string[];
  tags: [string, string][];
  /** The id of the note that the `note:` tag names. */
  note: string | null;
  /** The parts of the line. Their texts, joined, are the line. */
  parts: Part[];
}

/** How a task repeats. */
export interface Recurrence {
  /** The interval, such as `1w`. */
  interval: string;
  /** The words for a person, such as `every 1w, from the due date`. */
  text: string;
}

export interface Lengths {
  work: number;
  short_break: number;
  long_break: number;
  long_break_every: number;
}

export interface Settings {
  /** The date of the server, which decides what the views hide. */
  today: string;
  ganzhi: boolean;
  pomo: Lengths;
}

export interface TaskList {
  name: string;
  tasks: Task[];
}

export interface Project {
  name: string;
  open: number;
  next: number;
}

/** A context with the number of next actions that have it. */
export interface ContextCount {
  /** The name, without the `@`. */
  name: string;
  count: number;
}

/** The counts that the navigation shows. */
export interface Counts {
  inbox: number;
  next: number;
  projects: Project[];
  /** The contexts of the next actions, the one with the most first. */
  contexts: ContextCount[];
}

export interface NoteSummary {
  path: string;
  id: string;
  title: string;
  /** The title, or the first line of a journal note named after its date. Never empty. */
  label: string;
  kind: string | null;
  tags: string[];
  /** The day of a journal note. */
  journal: string | null;
}

export interface ProjectDetail {
  name: string;
  tasks: Task[];
  notes: NoteSummary[];
}

export interface DueTask {
  date: string;
  task: Task;
}

export interface Link {
  note: NoteSummary | null;
  broken: string | null;
}

/** One part of a line of a note: text, a wikilink to a note, or a wikilink that names no note. */
export interface BodyPart {
  kind: "text" | "link" | "broken";
  /** The text that the line shows. */
  text: string;
  /** The vault path of the note of a `link`. */
  path: string | null;
}

/**
 * One note. The server also sends `body` and `wikilinks`. The app does not
 * read them, because `lines` has both.
 */
export interface NoteDetail extends NoteSummary {
  aliases: string[];
  /** The whole text of the file. */
  text: string;
  /** The lines after the front matter, each one as its parts. A blank line has no part. */
  lines: BodyPart[][];
  /** The notes that the note links to, each one time, and the broken links. */
  links: Link[];
  backlinks: NoteSummary[];
  projects: string[];
  /** The open tasks that refer to the note. */
  tasks: Task[];
}

export interface FolderItem {
  name: string;
  path: string;
  notes: number;
}

export interface Folder {
  path: string;
  /** The folders at the top that hold notes. */
  roots: string[];
  /** True for a folder of journal notes. */
  journal: boolean;
  /**
   * The folder that `createNote` and `createFolder` take for a new note or
   * a new folder here. `null` for a folder that takes none.
   */
  new_in: string | null;
  parent: string | null;
  folders: FolderItem[];
  notes: NoteSummary[];
}

export type Phase = "work" | "short-break" | "long-break";

export interface Session {
  /** The start as `YYYY-MM-DD HH:MM`. */
  start: string;
  minutes: number;
  phase: Phase;
  task: string;
}

export interface Day {
  date: string;
  due: Task[];
  done: Task[];
  journal: NoteSummary | null;
  sessions: Session[];
  work_minutes: number;
}

export interface DayCounts {
  due: number;
  done: number;
  projects: string[];
  journal: NoteSummary | null;
  pomodoros: number;
}

export interface Month {
  title: string;
  short_title: string;
  ganzhi: boolean;
  first: string;
  last: string;
  /** The days of each week, Monday first. A place outside the month is null. */
  weeks: (string | null)[][];
}

export interface MonthDetail extends Month {
  /** The counts of the days that have something. */
  days: Record<string, DayCounts>;
}

export interface Year {
  months: Month[];
  days: Record<string, DayCounts>;
}

export type SectionKind =
  | "inbox"
  | "unarchived"
  | "overdue"
  | "due_soon"
  | "context"
  | "tag"
  | "done";

export interface Section {
  kind: SectionKind;
  title: string;
  tasks: Task[];
}

export interface Review {
  sections: Section[];
  stalled_projects: string[];
  done: Section;
}

/** An answer that is not a success, with the message of the server. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

const LOGIN_PATH = "/login";
const UNAUTHORIZED = 401;

/** Returns a path with its query parameters. Parameters without a value are left out. */
function withQuery(path: string, parameters: Record<string, string | undefined>): string {
  const query = new URLSearchParams();
  for (const [name, value] of Object.entries(parameters)) {
    if (value !== undefined) {
      query.set(name, value);
    }
  }
  const text = query.toString();
  return text === "" ? path : `${path}?${text}`;
}

/** Reads a JSON answer. A request without the token opens the login page. */
async function getJson<T>(path: string): Promise<T> {
  return readJson<T>(await fetch(path, { headers: { Accept: "application/json" } }));
}

/** Sends a change as JSON and reads the JSON answer. */
async function postJson<T>(path: string, body: unknown): Promise<T> {
  const response = await fetch(path, {
    method: "POST",
    headers: { Accept: "application/json", "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  return readJson<T>(response);
}

/** Reads an answer. A request without the token opens the login page. */
async function readJson<T>(response: Response): Promise<T> {
  if (response.status === UNAUTHORIZED) {
    window.location.assign(LOGIN_PATH);
    throw new ApiError(response.status, "This server needs its token.");
  }
  if (!response.ok) {
    let message = `${response.status} ${response.statusText}`;
    try {
      const body = (await response.json()) as { error?: string };
      message = body.error ?? message;
    } catch {
      // The answer has no JSON, so the status is the message.
    }
    throw new ApiError(response.status, message);
  }
  return (await response.json()) as T;
}

export function getStatus(): Promise<Status> {
  return getJson("/api/status");
}

export function getSettings(): Promise<Settings> {
  return getJson("/api/settings");
}

export function getCounts(): Promise<Counts> {
  return getJson("/api/counts");
}

export function getList(name: ListName): Promise<TaskList> {
  return getJson(`/api/lists/${name}`);
}

export function getNext(): Promise<TaskList> {
  return getJson("/api/next");
}

export function getProjects(): Promise<Project[]> {
  return getJson("/api/projects");
}

/** One project, by its name without the `+`. */
export function getProject(name: string): Promise<ProjectDetail> {
  return getJson(`/api/projects/${encodeURIComponent(name)}`);
}

/** The due tasks up to `until`, overdue tasks included. */
export function getAgenda(until?: string): Promise<DueTask[]> {
  return getJson(withQuery("/api/agenda", { until }));
}

export function getDay(date: string): Promise<Day> {
  return getJson(`/api/days/${date}`);
}

/**
 * The days of the week of a date, from Monday to Sunday. Without a date,
 * the week of today. The week at an end of the calendar can be shorter.
 */
export function getWeek(date?: string): Promise<Day[]> {
  return getJson(withQuery("/api/week", { date }));
}

/** The month of a date. Without a date, the month of today. */
export function getMonth(date?: string): Promise<MonthDetail> {
  return getJson(withQuery("/api/month", { date }));
}

/** The year of a date. Without a date, the year of today. */
export function getYear(date?: string): Promise<Year> {
  return getJson(withQuery("/api/year", { date }));
}

export function getReview(): Promise<Review> {
  return getJson("/api/review");
}

/** A folder of notes. Without a path, the folder `notes`. */
export function getFolder(path?: string): Promise<Folder> {
  return getJson(withQuery("/api/notes/folder", { path }));
}

export function getNote(path: string): Promise<NoteDetail> {
  return getJson(withQuery("/api/notes/note", { path }));
}

/**
 * The lines of a text that the editor has not saved, as its note would
 * show them. The request changes nothing.
 */
export function previewNote(text: string): Promise<{ lines: BodyPart[][] }> {
  return postJson("/api/notes/preview", { text });
}

export function searchNotes(query: string): Promise<NoteSummary[]> {
  return getJson(withQuery("/api/notes/search", { q: query }));
}

/** The answer of a change of the tasks. */
export interface Changed {
  /** A line for the person, such as `done`. */
  message: string;
  /** The task after the change, in its list now. */
  task: Task | null;
  /** The next task of a repeating task that was completed. */
  next: Task | null;
}

/** The lists that a new task can go to. */
export type OpenList = "inbox" | "todo";

/** Adds a task. Without a list, it goes to the inbox. */
export function addTask(text: string, list?: OpenList, top = false): Promise<Changed> {
  return postJson("/api/tasks/add", { text, list, top });
}

/** Completes a task and moves it to the archive. */
export function completeTask(ref: string): Promise<Changed> {
  return postJson("/api/tasks/done", { ref });
}

/** Reopens a completed task. */
export function reopenTask(ref: string): Promise<Changed> {
  return postJson("/api/tasks/reopen", { ref });
}

/** Replaces the whole line of a task. */
export function editTask(ref: string, text: string): Promise<Changed> {
  return postJson("/api/tasks/edit", { ref, text });
}

/** Moves a task to another list. A move to `done` completes it. */
export function moveTask(ref: string, list: ListName, top = false): Promise<Changed> {
  return postJson("/api/tasks/move", { ref, list, top });
}

export function deleteTask(ref: string): Promise<Changed> {
  return postJson("/api/tasks/delete", { ref });
}

/** Moves a task to the line of another task of the same list. */
export function reorderTask(ref: string, to: string): Promise<Changed> {
  return postJson("/api/tasks/reorder", { ref, to });
}

/** Moves the completed tasks of the inbox and the todo list to the archive. */
export function archiveTasks(): Promise<Changed> {
  return postJson("/api/tasks/archive", {});
}

export interface NewNote {
  title: string;
  /** The folder below `notes/`. Empty is `notes/` itself. */
  folder?: string;
  /** The name of a template in `notes/templates/`. */
  template?: string;
}

export function createNote(note: NewNote): Promise<NoteSummary> {
  return postJson("/api/notes/new", note);
}

/** A template of `notes/templates/` with its text. */
export interface Template {
  /** The name, such as `meeting` or `work/standup`. */
  name: string;
  /** The vault path, such as `notes/templates/meeting.md`. */
  path: string;
  text: string;
}

export function getTemplate(name: string): Promise<Template> {
  return getJson(withQuery("/api/templates/template", { name }));
}

/** Creates a template with the starter text. */
export function createTemplate(name: string): Promise<Template> {
  return postJson("/api/templates/new", { name });
}

/** Replaces the text of a template, if it still has the text `base`. If not, the server answers 409. */
export function saveTemplate(name: string, base: string, text: string): Promise<Template> {
  return postJson("/api/templates/save", { name, base, text });
}

/** Removes a template, if it still has the text `base`. */
export function deleteTemplate(name: string, base: string): Promise<Changed> {
  return postJson("/api/templates/delete", { name, base });
}

/** Creates a folder below `notes/`, such as `projects/kitchen`, and answers its vault path. */
export function createFolder(folder: string): Promise<{ path: string }> {
  return postJson("/api/notes/folders/new", { folder });
}

/**
 * Replaces the whole text of a note. `base` is the text that the browser
 * read. If the file has another text now, the server saves nothing and
 * answers 409.
 */
export function saveNote(path: string, base: string, text: string): Promise<NoteSummary> {
  return postJson("/api/notes/save", { path, base, text });
}

/** Removes the file of a note, if it still has the text `base`. */
export function deleteNote(path: string, base: string): Promise<Changed> {
  return postJson("/api/notes/delete", { path, base });
}

/** The journal note of a day, which the server creates if the day has none. */
export function journalNote(date?: string): Promise<NoteSummary> {
  return postJson("/api/notes/journal", { date });
}

/** A template in a list: its name, such as `work/standup`, and its vault path. */
export interface TemplateFile {
  name: string;
  path: string;
}

/** The templates, sorted by name. */
export function getTemplateFiles(): Promise<TemplateFile[]> {
  return getJson("/api/templates/files");
}

/** The timer of the vault, as the server shows it at the time of the answer. */
export interface TimerView {
  phase: Phase;
  /** The length of the phase in seconds. */
  seconds: number;
  /** The seconds that remain at the time of the answer. 0 or less after the end. */
  remaining: number;
  /** The start as `YYYY-MM-DD HH:MM`. */
  started: string;
  task: string | null;
}

export interface TimerAnswer {
  timer: TimerView | null;
  /** The work sessions of today in the log. */
  work_today: number;
  lengths: Lengths;
  /** The lines for the person about a change. */
  messages: string[];
}

export function getTimer(): Promise<TimerAnswer> {
  return getJson("/api/timer");
}

/** Starts a work session, on the task of a reference or on nothing. */
export function startWork(ref?: string, minutes?: number): Promise<TimerAnswer> {
  return postJson("/api/timer/start", { ref, minutes });
}

/** Starts a break. Without `long`, the work sessions of today choose its kind. */
export function startBreak(long = false, minutes?: number): Promise<TimerAnswer> {
  return postJson("/api/timer/break", { long, minutes });
}

export function stopTimer(): Promise<TimerAnswer> {
  return postJson("/api/timer/stop", {});
}

/** The path of the stream of the live updates. */
export const EVENTS_PATH = "/api/events";
