// The changes that a person makes to a task: done, reopen, edit the line,
// move to another list, and delete. Each one calls the API, shows what
// happened, and draws the view again with the files as they are now.
//
// The messages are written here, not taken from the server: the server
// answers with the short lines of the terminal, and the app knows which
// action the person took.

import {
  completeTask,
  deleteTask,
  editTask,
  moveTask,
  reopenTask,
  type Changed,
  type ListName,
  type Task,
} from "./api";
import { shortDate } from "./dates";
import { busy, errorText, h, icon, replace } from "./dom";
import { syntaxHint } from "./tasks";
import type { Context } from "./views/common";

/** The names of the lists, as the views call them. */
export const LIST_LABELS: Record<ListName, string> = {
  inbox: "Inbox",
  todo: "Todo",
  done: "Archive",
};

/** An action that a message offers, such as Undo. */
export interface MessageAction {
  label: string;
  run: () => void;
}

/**
 * Runs a change, shows a message or the error, and draws the view again.
 * A refused change, such as one on a line that another program changed,
 * also draws again, so the person sees the files as they are.
 */
export async function run(
  ctx: Context,
  change: () => Promise<Changed>,
  message: (result: Changed) => string,
  undo?: (result: Changed) => MessageAction | null,
): Promise<void> {
  try {
    const result = await change();
    ctx.notify(message(result), false, undo?.(result) ?? null);
  } catch (error) {
    ctx.notify(errorText(error), true);
  }
  ctx.refresh();
}

/** Marks a task done, with Undo in the message, or reopens a completed task. */
export function toggle(ctx: Context, task: Task, control?: HTMLElement): void {
  const work = (): Promise<void> =>
    task.completed
      ? run(ctx, () => reopenTask(task.ref), (result) => `Reopened in ${LIST_LABELS[result.task?.list ?? "todo"]}`)
      : run(
          ctx,
          () => completeTask(task.ref),
          (result) =>
            result.next === null
              ? "Marked done"
              : `Marked done. The next one is added${result.next.due === null ? "" : `, due ${shortDate(result.next.due)}`}.`,
          (result) =>
            result.task === null
              ? null
              : {
                  label: "Undo",
                  run: () => {
                    const done = result.task;
                    if (done !== null) {
                      void run(ctx, () => reopenTask(done.ref), () => "Reopened");
                    }
                  },
                },
        );
  void (control === undefined ? work() : busy(control, work));
}

/** The form that edits the whole line of a task. */
function editForm(ctx: Context, task: Task, bar: HTMLElement): HTMLElement {
  const input = h("input", {
    type: "text",
    class: "field",
    value: task.text,
    "aria-label": "Task line",
    autocomplete: "off",
    spellcheck: "false",
  });
  const back = (): void => {
    replace(bar, buttons(ctx, task, bar));
  };
  const form: HTMLFormElement = h(
    "form",
    {
      class: "edit-line",
      onsubmit: (event: Event) => {
        event.preventDefault();
        const text = input.value.trim();
        if (text === "" || text === task.text) {
          back();
          return;
        }
        void busy(form, () => run(ctx, () => editTask(task.ref, text), () => "Saved"));
      },
      onkeydown: (event: Event) => {
        if (event instanceof KeyboardEvent && event.key === "Escape") {
          event.stopPropagation();
          back();
        }
      },
    },
    input,
    syntaxHint(ctx.settings.today),
    h(
      "div",
      { class: "button-row" },
      h("button", { type: "button", class: "button text", onclick: back }, "Cancel"),
      h("button", { type: "submit", class: "button filled" }, "Save"),
    ),
  );
  // The field takes the keys at once, with the cursor at the end.
  queueMicrotask(() => {
    input.focus();
    input.setSelectionRange(input.value.length, input.value.length);
  });
  return form;
}

/**
 * Edits the line of a task in its row: the line becomes a field. Enter, or
 * a press elsewhere, saves a changed line; Esc puts the row back.
 */
export function inlineEdit(ctx: Context, task: Task, item: HTMLElement): void {
  const main = item.querySelector(".row-main");
  if (main === null) {
    return;
  }
  const input = h("input", {
    type: "text",
    class: "field inline-edit",
    value: task.text,
    "aria-label": "Task line",
    autocomplete: "off",
    spellcheck: "false",
  });
  let finished = false;
  const finish = (keep: boolean): void => {
    if (finished) {
      return;
    }
    finished = true;
    item.setAttribute("draggable", item.classList.contains("draggable") ? "true" : "false");
    const text = input.value.trim();
    if (!keep || text === "" || text === task.text) {
      form.replaceWith(main);
      return;
    }
    input.disabled = true;
    void run(ctx, () => editTask(task.ref, text), () => "Saved");
  };
  const form = h(
    "form",
    {
      class: "row-edit",
      onsubmit: (event: Event) => {
        event.preventDefault();
        finish(true);
      },
    },
    input,
  );
  input.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      finish(false);
    }
  });
  input.addEventListener("blur", () => finish(true));
  // A row that is being edited cannot be dragged, so the mouse selects text.
  item.setAttribute("draggable", "false");
  main.replaceWith(form);
  input.focus();
  input.setSelectionRange(input.value.length, input.value.length);
}

/** Asks before a task line is deleted, in place of the buttons. */
function deleteConfirm(ctx: Context, task: Task, bar: HTMLElement): HTMLElement {
  const remove: HTMLButtonElement = h(
    "button",
    {
      type: "button",
      class: "button danger",
      onclick: () =>
        void busy(remove, () =>
          run(ctx, () => deleteTask(task.ref), () => `Deleted from ${task.list}.txt`),
        ),
    },
    icon("trash", 16),
    "Delete",
  );
  queueMicrotask(() => remove.focus());
  return h(
    "div",
    { class: "confirm", role: "group", "aria-label": "Delete task" },
    h("p", {}, `Delete this line from ${task.list}.txt? This can't be undone.`),
    h(
      "div",
      { class: "button-row" },
      h("button", { type: "button", class: "button text", onclick: () => replace(bar, buttons(ctx, task, bar)) }, "Cancel"),
      remove,
    ),
  );
}

/** The buttons of the actions of a task. */
function buttons(ctx: Context, task: Task, bar: HTMLElement): (HTMLElement | null)[] {
  const move = h(
    "select",
    { class: "button", "aria-label": "Move to list" },
    h("option", { value: "", selected: true, disabled: true }, "Move to…"),
    (Object.keys(LIST_LABELS) as ListName[])
      .filter((name) => name !== task.list)
      .map((name) => h("option", { value: name }, LIST_LABELS[name])),
  );
  move.addEventListener("change", () => {
    const list = move.value as ListName;
    void busy(move, () => run(ctx, () => moveTask(task.ref, list), () => `Moved to ${LIST_LABELS[list]}`));
  });
  const done: HTMLButtonElement = h(
    "button",
    { type: "button", class: "button filled", onclick: () => toggle(ctx, task, done) },
    icon("check", 16),
    task.completed ? "Reopen" : "Mark done",
  );
  return [
    done,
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
        "aria-label": "Delete task",
        title: "Delete task",
        onclick: () => replace(bar, deleteConfirm(ctx, task, bar)),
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
