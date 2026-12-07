// The changes that a person makes to a task: done, reopen, edit the line,
// move to another list, and delete. Each one calls the API, shows what
// happened, and draws the view again with the files as they are now.

import {
  completeTask,
  deleteTask,
  editTask,
  moveTask,
  reopenTask,
  type ListName,
  type Task,
} from "./api";
import { h, icon, replace } from "./dom";
import type { Context } from "./views/common";

const LISTS: readonly { name: ListName; label: string }[] = [
  { name: "inbox", label: "Inbox" },
  { name: "todo", label: "Todo" },
  { name: "done", label: "Archive (done)" },
];

/**
 * Runs a change, shows its message or its error, and draws the view again.
 * A refused change, such as one on a line that another program changed,
 * also draws again, so the person sees the files as they are.
 */
export async function run(ctx: Context, change: () => Promise<{ message: string }>): Promise<void> {
  try {
    const result = await change();
    ctx.notify(result.message);
  } catch (error) {
    ctx.notify(error instanceof Error ? error.message : String(error), true);
  }
  ctx.refresh();
}

/** Marks a task done, or reopens a completed task. */
export function toggle(ctx: Context, task: Task): void {
  void run(ctx, () => (task.completed ? reopenTask(task.ref) : completeTask(task.ref)));
}

/** The form that edits the whole line of a task. */
function editForm(ctx: Context, task: Task, bar: HTMLElement): HTMLElement {
  const input = h("input", {
    type: "text",
    class: "field",
    value: task.text,
    "aria-label": "The line of the task",
    autocomplete: "off",
    spellcheck: "false",
  });
  const form = h(
    "form",
    {
      class: "edit-line",
      onsubmit: (event: Event) => {
        event.preventDefault();
        const text = input.value.trim();
        if (text === "" || text === task.text) {
          replace(bar, buttons(ctx, task, bar));
          return;
        }
        void run(ctx, () => editTask(task.ref, text));
      },
    },
    input,
    h("div", { class: "button-row" },
      h("button", { type: "submit", class: "button filled" }, "Save"),
      h("button", { type: "button", class: "button", onclick: () => replace(bar, buttons(ctx, task, bar)) }, "Cancel"),
    ),
  );
  // The field takes the keys at once, with the cursor at the end.
  queueMicrotask(() => {
    input.focus();
    input.setSelectionRange(input.value.length, input.value.length);
  });
  return form;
}

/** The buttons of the actions of a task. */
function buttons(ctx: Context, task: Task, bar: HTMLElement): (HTMLElement | null)[] {
  const move = h(
    "select",
    { class: "button", "aria-label": "Move to" },
    h("option", { value: "", selected: true, disabled: true }, "Move to…"),
    LISTS.filter((list) => list.name !== task.list).map((list) => h("option", { value: list.name }, list.label)),
  );
  move.addEventListener("change", () => {
    const list = move.value as ListName;
    void run(ctx, () => moveTask(task.ref, list));
  });
  return [
    h(
      "button",
      { type: "button", class: "button filled", onclick: () => toggle(ctx, task) },
      icon("check", 16),
      task.completed ? "Reopen" : "Mark done",
    ),
    task.completed
      ? null
      : h(
          "button",
          { type: "button", class: "button", onclick: () => ctx.startTimer(task.ref) },
          icon("timer", 16),
          "Start timer",
        ),
    h(
      "button",
      { type: "button", class: "button", onclick: () => replace(bar, editForm(ctx, task, bar)) },
      "Edit line",
    ),
    move,
    h(
      "button",
      {
        type: "button",
        class: "icon-button danger",
        "aria-label": "Delete the task",
        onclick: () => {
          if (window.confirm(`Delete this line from ${task.list}.txt?\n\n${task.text}`)) {
            void run(ctx, () => deleteTask(task.ref));
          }
        },
      },
      icon("trash", 18),
    ),
  ];
}

/** The actions of a task, for its details. */
export function actionBar(ctx: Context, task: Task): HTMLElement {
  const bar = h("div", { class: "actions" });
  replace(bar, buttons(ctx, task, bar));
  return bar;
}
