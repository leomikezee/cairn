// The entry point of the web UI. It reads the status and the settings,
// builds the frame and the timer, draws the view of the address after `#`,
// such as `#/next` or `#/agenda/month?date=2026-11-01`, and listens for the
// live updates of the server.

import {
  EVENTS_PATH,
  addTask,
  getCounts,
  getSettings,
  getStatus,
  type OpenList,
  type Settings,
  type Status,
} from "./api";
import { errorText, failure, h, replace } from "./dom";
import { LIST_LABELS } from "./labels";
import { DEFAULT_VIEW, Shell, VIEWS, parseRoute, viewLabel } from "./shell";
import * as look from "./theme";
import { Timer } from "./timer";
import { agendaView } from "./views/agenda";
import type { Context } from "./views/common";
import { listView } from "./views/lists";
import { notesView } from "./views/notes";
import { projectsView } from "./views/projects";
import { reviewView } from "./views/review";
import { settingsView } from "./views/settings";
import * as pwa from "./pwa";

/** The views by the first part of the address. */
const ROUTES: Record<string, (ctx: Context) => Promise<void>> = {
  inbox: (ctx) => listView(ctx, "inbox"),
  next: (ctx) => listView(ctx, "next"),
  todo: (ctx) => listView(ctx, "todo"),
  done: (ctx) => listView(ctx, "done"),
  agenda: agendaView,
  projects: projectsView,
  notes: notesView,
  review: reviewView,
  settings: settingsView,
};

/**
 * How long the app waits after a change of the vault before it reads the
 * view again. One save writes a few files, and a sync tool can write many,
 * so the app reads once after they settle.
 */
const CHANGE_DELAY_MS = 300;

/** The parts of the running app. */
interface App {
  shell: Shell;
  status: Status;
  /** The settings as the server last sent them. Each drawing reads them again. */
  settings: Settings;
  timer: Timer;
}

/** The number of the latest drawing. An older drawing that ends late draws nothing. */
let drawing = 0;

async function draw(app: App): Promise<void> {
  const { shell, status, settings, timer } = app;
  drawing += 1;
  const mine = drawing;
  const route = parseRoute(window.location.hash);
  const view = ROUTES[route.view] === undefined ? DEFAULT_VIEW : route.view;
  shell.setActive(view);
  shell.showDetail(null);
  document.title = `${viewLabel(view) ?? "Cairn"} · Cairn`;
  const ctx: Context = {
    shell,
    status,
    settings,
    route,
    current: () => mine === drawing,
    refresh: () => void draw(app),
    notify: (message, error, action) => shell.notify(message, error, action),
    startTimer: (ref) => void timer.startWork(ref),
  };
  try {
    await ROUTES[view]?.(ctx);
  } catch (error) {
    if (ctx.current()) {
      replace(shell.main, failure(error));
    }
  }
  void counts(shell);
  void timer.refresh();
  void readSettings(app);
}

/** True while a note or a template is open in the editor, which a drawing would close. */
function editing(): boolean {
  return document.querySelector(".note-editor") !== null;
}

/**
 * True while the person reads the details of something, types, or edits a
 * note. A drawing then waits, so that nothing moves under the hands of the
 * person.
 */
function occupied(shell: Shell): boolean {
  return (
    typing(document.activeElement) ||
    shell.hasDetail() ||
    editing() ||
    document.querySelector("dialog[open]") !== null
  );
}

/**
 * Reads the settings again. The date of the server changes at midnight
 * while the app stays open; the views then show the new day.
 */
async function readSettings(app: App): Promise<void> {
  try {
    const settings = await getSettings();
    const newDay = settings.today !== app.settings.today;
    app.settings = settings;
    if (newDay && !occupied(app.shell)) {
      void draw(app);
    }
  } catch {
    // The view shows the error of the server. The settings keep their last answer.
  }
}

/** Shows the counts of the views, the projects, and the contexts in the rail. */
async function counts(shell: Shell): Promise<void> {
  try {
    const all = await getCounts();
    shell.setCount("inbox", all.inbox);
    shell.setCount("next", all.next);
    shell.setCount("projects", all.projects.length);
    shell.setGroups(all.projects, all.contexts);
  } catch {
    // The counts are a help. The view shows the error of the server.
  }
}

/** True if the key goes to a field, so it is text and not a command. */
function typing(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement ||
    (target instanceof HTMLElement && target.isContentEditable)
  );
}

/**
 * Follows the live updates. After a change of the vault, the timer and the
 * counts are read again. The view is drawn again too, unless the person
 * reads the details of something or types: then a message says that the
 * vault changed, so that nothing moves under the hands of the person.
 */
function listen(app: App): void {
  if (!("EventSource" in window)) {
    return;
  }
  let pending: number | undefined;
  let lost = false;
  const source = new EventSource(EVENTS_PATH);
  source.addEventListener("open", () => {
    app.shell.setLive(true);
    // Changes made while the connection was lost sent no event, so the app
    // reads the vault again once it is back.
    if (lost) {
      lost = false;
      changed();
    }
  });
  source.addEventListener("error", () => {
    lost = true;
    app.shell.setLive(false);
  });
  source.addEventListener("change", () => changed());
  function changed(): void {
    window.clearTimeout(pending);
    pending = window.setTimeout(() => {
      void app.timer.refresh();
      if (occupied(app.shell)) {
        void counts(app.shell);
      } else {
        void draw(app);
      }
    }, CHANGE_DELAY_MS);
  }
}

/** Moves the selection of the rows of the view by one, as j and k do in the terminal. */
function moveSelection(shell: Shell, step: number): void {
  const rows = [...shell.main.querySelectorAll<HTMLElement>(".row-main")];
  if (rows.length === 0) {
    return;
  }
  const current = rows.findIndex((item) => item.closest(".row")?.classList.contains("selected") ?? false);
  const target = rows[Math.min(Math.max(current + step, 0), rows.length - 1)];
  target?.click();
  target?.focus();
  target?.scrollIntoView({ block: "nearest" });
}

/** The keys of the terminal that the web app knows: 1 to 6, j and k, a, and Esc. */
function keys(shell: Shell): void {
  document.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey || typing(event.target)) {
      return;
    }
    const number = Number(event.key);
    const view = Number.isInteger(number) ? VIEWS[number - 1] : undefined;
    if (view !== undefined) {
      window.location.hash = `#/${view.name}`;
    } else if (event.key === "j") {
      moveSelection(shell, 1);
    } else if (event.key === "k") {
      moveSelection(shell, -1);
    } else if (event.key === "a") {
      shell.openCapture();
    } else if (event.key === "Escape") {
      shell.showDetail(null);
    } else {
      return;
    }
    event.preventDefault();
  });
}

async function start(): Promise<void> {
  const root = document.getElementById("app");
  if (root === null) {
    return;
  }
  try {
    const [status, settings] = await Promise.all([getStatus(), getSettings()]);
    look.start(status.theme, status.mode);
    // The timer and the capture call the app, which exists after the frame.
    let app: App | null = null;
    const notify = (message: string, error?: boolean): void => app?.shell.notify(message, error);
    const timer = new Timer(notify);
    const capture = async (text: string, list: OpenList): Promise<string | null> => {
      try {
        await addTask(text, list);
        notify(`Added to ${LIST_LABELS[list]}`);
        // A drawing would close the editor of a note; the counts show the new task.
        if (app !== null && editing()) {
          void counts(app.shell);
        } else if (app !== null) {
          void draw(app);
        }
        return null;
      } catch (error) {
        return errorText(error);
      }
    };
    const shell = new Shell(root, status, {
      today: () => app?.settings.today ?? settings.today,
      capture,
      timerChip: timer.chip,
      timerStrip: timer.strip,
    });
    const running: App = { shell, status, settings, timer };
    app = running;
    keys(shell);
    listen(running);
    pwa.start();
    // The settings page shows the install, which can change at any time.
    pwa.onInstallChange(() => {
      if (parseRoute(window.location.hash).view === "settings") {
        void draw(running);
      }
    });
    // A note with unsaved changes in the editor asks before another place
    // replaces it. The address goes back if the person keeps the changes.
    let shown = window.location.hash;
    window.addEventListener("hashchange", () => {
      if (window.location.hash === shown) {
        return;
      }
      if (
        document.querySelector(".note-editor[data-dirty]") !== null &&
        !window.confirm("Discard your changes to this note?")
      ) {
        window.location.hash = shown;
        return;
      }
      shown = window.location.hash;
      void draw(running);
    });
    await draw(running);
  } catch (error) {
    replace(root, h("div", { class: "page" }, h("h1", {}, "Cairn"), failure(error)));
  }
}

void start();
