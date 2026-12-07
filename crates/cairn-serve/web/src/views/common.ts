// The parts that the views share.

import { reorderTask, type Settings, type Status, type Task } from "../api";
import { actionBar, inlineEdit, run, toggle, type MessageAction } from "../actions";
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
export function taskList(
  ctx: Context,
  tasks: Task[],
  emptyState: string | HTMLElement = "Nothing here.",
  reorder = false,
): HTMLElement {
  if (tasks.length === 0) {
    return typeof emptyState === "string" ? empty(emptyState) : emptyState;
  }
  const list = h("ul", { class: "rows" });
  /** The task that is being dragged, and its row. */
  let dragged: { task: Task; item: HTMLElement } | null = null;
  const clearDrop = (): void => {
    for (const other of list.querySelectorAll(".drop-before, .drop-after")) {
      other.classList.remove("drop-before", "drop-after");
    }
  };
  tasks.forEach((task, position) => {
    const item: HTMLElement = row(task, {
      today: ctx.settings.today,
      selected: false,
      draggable: reorder,
      onToggle: (control) => toggle(ctx, task, control),
      onEdit: () => {
        // Where the details open as a sheet over the list, the first click
        // of the double click opened them; the edit happens in the list.
        if (window.matchMedia("(max-width: 1100px)").matches) {
          ctx.shell.showDetail(null);
        }
        inlineEdit(ctx, task, item);
      },
      onSelect: () => {
        clearSelection(ctx.shell.main);
        item.classList.add("selected");
        item.querySelector(".row-main")?.setAttribute("aria-pressed", "true");
        ctx.shell.showDetail(details(task, ctx.settings.today, actionBar(ctx, task)));
      },
    });
    item.dataset["position"] = String(position);
    if (reorder) {
      // A dragged task takes the line of the task it is dropped on: before
      // it when it moves up, after it when it moves down, as in the file.
      item.addEventListener("dragstart", (event) => {
        dragged = { task, item };
        item.classList.add("dragging");
        event.dataTransfer?.setData("text/plain", task.text);
        if (event.dataTransfer !== null) {
          event.dataTransfer.effectAllowed = "move";
        }
      });
      item.addEventListener("dragend", () => {
        item.classList.remove("dragging");
        clearDrop();
        dragged = null;
      });
      item.addEventListener("dragover", (event) => {
        const source = dragged;
        if (source === null || source.task === task) {
          return;
        }
        event.preventDefault();
        const down = Number(source.item.dataset["position"]) < position;
        clearDrop();
        item.classList.add(down ? "drop-after" : "drop-before");
      });
      item.addEventListener("dragleave", (event) => {
        if (!(event.relatedTarget instanceof Node) || !item.contains(event.relatedTarget)) {
          item.classList.remove("drop-before", "drop-after");
        }
      });
      item.addEventListener("drop", (event) => {
        event.preventDefault();
        const moving = dragged;
        clearDrop();
        if (moving === null || moving.task === task) {
          return;
        }
        // The row moves at once; the view is drawn again after the save.
        const down = Number(moving.item.dataset["position"]) < position;
        item.insertAdjacentElement(down ? "afterend" : "beforebegin", moving.item);
        void run(
          ctx,
          () => reorderTask(moving.task.ref, task.ref),
          (result) => (result.task === null ? "Moved" : `Moved to line ${result.task.line}`),
        );
      });
    }
    list.appendChild(item);
  });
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
