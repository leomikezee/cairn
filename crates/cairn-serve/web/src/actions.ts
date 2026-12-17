// The changes that a person makes to a task: done, reopen, edit the line,
// move to another list, and delete. Each one calls the API, shows what
// happened, and draws the view again with the files as they are now.
//
// This module writes the messages and does not take them from the server.
// The server answers with the short lines of the terminal, and the app
// knows which action the person took.

import { completeTask, deleteTask, editTask, moveTask, reopenTask, type ListName, type Task } from "./api";
import { shortDate } from "./dates";
import { confirmDelete } from "./dialogs";
import { busy, button, errorText, h, replace } from "./dom";
import { LIST_LABELS } from "./labels";
import { syntaxHint } from "./tasks";
import type { Context } from "./views/common";

/** An action that a message offers, such as Undo. */
export interface MessageAction {
  label: string;
  run: () => void;
}

/** What follows a change that the server made. */
export interface RunOptions<T> {
  /** An action for the message, such as Undo. */
  undo?: (result: T) => MessageAction | null;
  /** What happens in place of drawing the view again, such as opening another place. */
  then?: (result: T) => void;
}

/**
 * Runs a change, shows a message or the error, and draws the view again.
 * A refused change, such as one on a line that another program changed,
 * also draws again, so the person sees the files as they are.
 */
export async function run<T>(
  ctx: Context,
  change: () => Promise<T>,
  message: (result: T) => string,
  options: RunOptions<T> = {},
): Promise<void> {
  let result: T;
  try {
    result = await change();
  } catch (error) {
    ctx.notify(errorText(error), true);
    ctx.refresh();
    return;
  }
  ctx.notify(message(result), false, options.undo?.(result) ?? null);
  if (options.then === undefined) {
    ctx.refresh();
  } else {
    options.then(result);
  }
}

/** Moves an open task of the inbox to the end of the todo list, with Undo in the message. */
export function clarify(ctx: Context, task: Task): Promise<void> {
  return run(ctx, () => moveTask(task.ref, "todo"), () => `Moved to ${LIST_LABELS.todo}`, {
    undo: (result) => {
      const moved = result.task;
      return moved === null
        ? null
        : { label: "Undo", run: () => void run(ctx, () => moveTask(moved.ref, "inbox"), () => `Moved back to ${LIST_LABELS.inbox}`) };
    },
  });
}

/** Marks a task done, with Undo in the message, or reopens a completed task. */
export function toggle(ctx: Context, task: Task): Promise<void> {
  if (task.completed) {
    return run(
      ctx,
      () => reopenTask(task.ref),
      (result) => `Reopened in ${LIST_LABELS[result.task?.list ?? "todo"]}`,
    );
  }
  return run(
    ctx,
    () => completeTask(task.ref),
    (result) =>
      result.next === null
        ? "Marked done"
        : `Marked done. The next one is added${result.next.due === null ? "" : `, due ${shortDate(result.next.due)}`}.`,
    {
      undo: (result) => {
        const done = result.task;
        return done === null
          ? null
          : { label: "Undo", run: () => void run(ctx, () => reopenTask(done.ref), () => "Reopened") };
      },
    },
  );
}

/** The field with the whole line of a task, as it is in the file. */
function lineField(task: Task, look: string): HTMLInputElement {
  return h("input", {
    type: "text",
    class: look,
    value: task.text,
    "aria-label": "Task line",
    autocomplete: "off",
    spellcheck: "false",
  });
}

/** Gives the field the keys, with the cursor at the end of the line. */
function focusEnd(input: HTMLInputElement): void {
  input.focus();
  input.setSelectionRange(input.value.length, input.value.length);
}

/** Saves the line of a field. Returns `null` for an empty line or a line without a change. */
function saveLine(ctx: Context, task: Task, input: HTMLInputElement): Promise<void> | null {
  const text = input.value.trim();
  if (text === "" || text === task.text) {
    return null;
  }
  return run(ctx, () => editTask(task.ref, text), () => "Saved");
}

/** The form that edits the line of a task in its details, with the words that a line understands. */
function editForm(ctx: Context, task: Task, bar: HTMLElement): HTMLElement {
  const input = lineField(task, "field");
  const back = (): void => {
    replace(bar, buttons(ctx, task, bar));
  };
  const form: HTMLFormElement = h(
    "form",
    {
      class: "edit-line",
      onsubmit: (event: SubmitEvent) => {
        event.preventDefault();
        const saving = saveLine(ctx, task, input);
        if (saving === null) {
          back();
        } else {
          void busy(form, () => saving);
        }
      },
      onkeydown: (event: KeyboardEvent) => {
        if (event.key === "Escape") {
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
      button("Cancel", { class: "button text", press: back }),
      button("Save", { type: "submit", class: "button filled" }),
    ),
  );
  queueMicrotask(() => focusEnd(input));
  return form;
}

/**
 * Edits the line of a task in its row. The line becomes a field. Enter, or
 * a press elsewhere, saves a changed line. Esc puts the row back.
 */
export function inlineEdit(ctx: Context, task: Task, item: HTMLElement): void {
  const main = item.querySelector(".row-main");
  if (main === null) {
    return;
  }
  const input = lineField(task, "field inline-edit");
  let finished = false;
  const finish = (keep: boolean): void => {
    if (finished) {
      return;
    }
    finished = true;
    item.setAttribute("draggable", item.classList.contains("draggable") ? "true" : "false");
    if (keep && saveLine(ctx, task, input) !== null) {
      // The view is drawn again after the save.
      input.disabled = true;
    } else {
      form.replaceWith(main);
    }
  };
  const form = h(
    "form",
    {
      class: "row-edit",
      onsubmit: (event: SubmitEvent) => {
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
  focusEnd(input);
}

/** The buttons of the actions of a task. */
function buttons(ctx: Context, task: Task, bar: HTMLElement): (HTMLElement | null)[] {
  const back = (): void => {
    replace(bar, buttons(ctx, task, bar));
  };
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
  return [
    button(task.completed ? "Reopen" : "Mark done", {
      class: "button filled",
      icon: "check",
      press: () => toggle(ctx, task),
    }),
    task.completed ? null : button("Start timer", { icon: "timer", press: () => ctx.startTimer(task.ref) }),
    button("Edit line", { press: () => replace(bar, editForm(ctx, task, bar)) }),
    move,
    button(null, {
      class: "icon-button danger",
      icon: "trash",
      iconSize: 18,
      name: "Delete task",
      press: () =>
        replace(
          bar,
          confirmDelete(
            "Delete task",
            `Delete this task from ${LIST_LABELS[task.list]}? This can't be undone.`,
            () => run(ctx, () => deleteTask(task.ref), () => `Deleted from ${LIST_LABELS[task.list]}`),
            back,
          ),
        ),
    }),
  ];
}

/** The actions of a task, for its details. */
export function actionBar(ctx: Context, task: Task): HTMLElement {
  const bar = h("div", { class: "actions" });
  replace(bar, buttons(ctx, task, bar));
  return bar;
}
