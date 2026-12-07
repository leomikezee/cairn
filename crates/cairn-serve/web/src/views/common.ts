// The parts that the views share.

import type { Settings, Status, Task } from "../api";
import { actionBar, toggle } from "../actions";
import { empty, h } from "../dom";
import type { Route, Shell } from "../shell";
import { details, row } from "../tasks";

/** What a view gets to draw itself. */
export interface Context {
  shell: Shell;
  /** The server and the defaults of its config file. */
  status: Status;
  settings: Settings;
  route: Route;
  /** False after the person opened another place. A view then draws nothing more. */
  current(): boolean;
  /** Draws the view again, with the files as they are now. */
  refresh(): void;
  /** Shows a short message, or an error. */
  notify(message: string, error?: boolean): void;
  /** Starts a work session of the timer of the vault, on a task or on nothing. */
  startTimer(ref?: string): void;
}

/**
 * A list of tasks. A press on a task selects it and shows its details and
 * its actions. A press on the checkbox marks the task done or reopens it.
 * The keys j and k move the selection, see main.ts.
 */
export function taskList(ctx: Context, tasks: Task[], emptyText = "Nothing here."): HTMLElement {
  if (tasks.length === 0) {
    return empty(emptyText);
  }
  const list = h("ul", { class: "rows" });
  for (const task of tasks) {
    const item: HTMLElement = row(task, {
      today: ctx.settings.today,
      selected: false,
      onToggle: () => toggle(ctx, task),
      onSelect: () => {
        for (const other of ctx.shell.main.querySelectorAll(".row.selected")) {
          other.classList.remove("selected");
          other.querySelector(".row-main")?.setAttribute("aria-pressed", "false");
        }
        item.classList.add("selected");
        item.querySelector(".row-main")?.setAttribute("aria-pressed", "true");
        ctx.shell.showDetail(details(task, ctx.settings.today, actionBar(ctx, task)));
      },
    });
    list.appendChild(item);
  }
  return list;
}

/** The heading of a view, with an optional count and more parts after it. */
export function heading(title: string, count?: number | string, ...extra: (Node | null)[]): HTMLElement {
  return h(
    "div",
    { class: "view-head" },
    h("h1", {}, title),
    count === undefined ? null : h("span", { class: "muted" }, String(count)),
    extra,
  );
}

/** A group of rows with a small title. */
export function group(title: string, ...children: (Node | null)[]): HTMLElement {
  return h("section", { class: "group" }, h("h2", { class: "group-title" }, title), children);
}
