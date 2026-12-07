// The parts that the views share.

import type { Settings, Status, Task } from "../api";
import { actionBar, toggle, type MessageAction } from "../actions";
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
  /** Shows a short message, or an error, with an optional action such as Undo. */
  notify(message: string, error?: boolean, action?: MessageAction | null): void;
  /** Starts a work session of the timer of the vault, on a task or on nothing. */
  startTimer(ref?: string): void;
}

/** Marks no row of the view as selected. */
export function clearSelection(root: ParentNode): void {
  for (const other of root.querySelectorAll(".row.selected")) {
    other.classList.remove("selected");
    other.querySelector(".row-main")?.setAttribute("aria-pressed", "false");
  }
}

/**
 * A list of tasks. A press on a task selects it and shows its details and
 * its actions. A press on the checkbox marks the task done or reopens it.
 * The keys j and k move the selection, see main.ts.
 */
export function taskList(ctx: Context, tasks: Task[], emptyState: string | HTMLElement = "Nothing here."): HTMLElement {
  if (tasks.length === 0) {
    return typeof emptyState === "string" ? empty(emptyState) : emptyState;
  }
  const list = h("ul", { class: "rows" });
  for (const task of tasks) {
    const item: HTMLElement = row(task, {
      today: ctx.settings.today,
      selected: false,
      onToggle: (control) => toggle(ctx, task, control),
      onSelect: () => {
        clearSelection(ctx.shell.main);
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

/** A group of rows with a small title and an optional count after it. */
export function group(title: string | [string, number], ...children: (Node | null)[]): HTMLElement {
  const text = typeof title === "string" ? title : title[0];
  const count = typeof title === "string" ? null : title[1];
  return h(
    "section",
    { class: "group" },
    h("h2", { class: "group-title" }, text, count === null ? null : h("span", { class: "count" }, String(count))),
    children,
  );
}
