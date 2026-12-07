// The entry point of the web UI. It reads the status and the settings,
// builds the frame, and draws the view of the address after `#`, such as
// `#/next` or `#/agenda/month?date=2026-11-01`.

import {
  addTask,
  getList,
  getNext,
  getProjects,
  getSettings,
  getStatus,
  type OpenList,
  type Settings,
} from "./api";
import { failure, h, replace } from "./dom";
import { DEFAULT_VIEW, Shell, VIEWS, parseRoute } from "./shell";
import * as look from "./theme";
import { agendaView } from "./views/agenda";
import type { Context } from "./views/common";
import { listView } from "./views/lists";
import { notesView } from "./views/notes";
import { projectsView } from "./views/projects";
import { reviewView } from "./views/review";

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
};

/** The number of the latest drawing. An older drawing that ends late draws nothing. */
let drawing = 0;

async function draw(shell: Shell, settings: Settings): Promise<void> {
  drawing += 1;
  const mine = drawing;
  const route = parseRoute(window.location.hash);
  const view = ROUTES[route.view] === undefined ? DEFAULT_VIEW : route.view;
  shell.setActive(view);
  shell.showDetail(null);
  const label = VIEWS.find((item) => item.name === view)?.label ?? "Cairn";
  document.title = `${label} · Cairn`;
  const ctx: Context = {
    shell,
    settings,
    route,
    current: () => mine === drawing,
    refresh: () => void draw(shell, settings),
    notify: (message, error) => shell.notify(message, error),
  };
  try {
    const render = ROUTES[view];
    if (render !== undefined) {
      await render(ctx);
    }
  } catch (error) {
    if (ctx.current()) {
      replace(shell.main, failure(error));
    }
  }
  void counts(shell);
}

/** Shows the counts of the views, the projects, and the contexts in the rail. */
async function counts(shell: Shell): Promise<void> {
  try {
    const [inbox, next, projects] = await Promise.all([getList("inbox"), getNext(), getProjects()]);
    shell.setCount("inbox", inbox.tasks.length);
    shell.setCount("next", next.tasks.length);
    shell.setCount("projects", projects.length);
    const contexts = new Map<string, number>();
    for (const task of next.tasks) {
      for (const name of task.contexts) {
        contexts.set(name, (contexts.get(name) ?? 0) + 1);
      }
    }
    shell.setGroups(
      projects,
      [...contexts.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])),
    );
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

/** The keys of the terminal that the web app knows: 1 to 6 for the views, j and k, and Esc. */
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
    // The frame calls this function for a capture, after it exists.
    let shell: Shell | null = null;
    const capture = async (text: string, list: OpenList): Promise<boolean> => {
      try {
        const changed = await addTask(text, list);
        shell?.notify(changed.message);
        if (shell !== null) {
          void draw(shell, settings);
        }
        return true;
      } catch (error) {
        shell?.notify(error instanceof Error ? error.message : String(error), true);
        return false;
      }
    };
    const frame = new Shell(root, status, { today: settings.today, capture });
    shell = frame;
    keys(frame);
    window.addEventListener("hashchange", () => void draw(frame, settings));
    await draw(frame, settings);
  } catch (error) {
    replace(root, h("div", { class: "page" }, h("h1", {}, "Cairn"), failure(error)));
  }
}

void start();
