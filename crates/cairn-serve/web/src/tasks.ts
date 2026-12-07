// A task in a list, and the details of a task. The parts of the line come
// from the server, which reads the line with the same rules as the
// terminal, so this module only gives each kind of part its look.

import type { Part, Task } from "./api";
import { addDays, relative } from "./dates";
import { h, icon } from "./dom";

/** The kinds of parts that a row shows as a chip. */
const CHIPS: Partial<Record<Part["kind"], string>> = {
  project: "chip project",
  context: "chip context",
  priority: "chip priority",
};

/** The look of one part of a line. The date at the start of a line is left out of a row. */
function part(item: Part, inRow: boolean): Node | null {
  switch (item.kind) {
    case "space":
      return document.createTextNode(" ");
    case "date":
    case "completion":
      return inRow ? null : h("span", { class: "muted mono" }, item.text);
    case "due":
      return inRow ? null : h("span", { class: "chip due" }, item.text);
    case "tag":
      return h("span", { class: "tag mono" }, item.text);
    case "text":
      return document.createTextNode(item.text);
    default: {
      const look = CHIPS[item.kind];
      return look === undefined ? document.createTextNode(item.text) : h("span", { class: look }, item.text);
    }
  }
}

/** Returns the line as styled parts. A row leaves out the dates at the start and the due tag. */
export function line(task: Task, inRow = true): HTMLElement {
  const parts = task.parts.map((item) => part(item, inRow)).filter((node): node is Node => node !== null);
  // Leading spaces are left over from the dates that a row leaves out.
  while (parts[0] instanceof Text && parts[0].data.trim() === "") {
    parts.shift();
  }
  return h("span", { class: "line" }, parts);
}

/** A line that shows the words a task line understands, with real dates. */
export function syntaxHint(today: string): HTMLElement {
  return h(
    "p",
    { class: "hint" },
    "Add ",
    h("code", {}, "+project"),
    ", ",
    h("code", {}, "@context"),
    ", ",
    h("code", {}, `due:${addDays(today, 1)}`),
    ", or ",
    h("code", {}, "rec:1w"),
    " anywhere in the line.",
  );
}

/** The recurrence of a task, such as `+1w`, from its `rec:` tag. */
function recurrence(task: Task): string | undefined {
  return task.tags.find(([key]) => key === "rec")?.[1];
}

export interface RowOptions {
  /** The date of the server, for the distance to the due date. */
  today: string;
  selected: boolean;
  onSelect: () => void;
  /** Marks the task done, or reopens it. */
  onToggle: (control: HTMLElement) => void;
  /** Edits the line in the row, on a double click. */
  onEdit: () => void;
  /** True if the row can be dragged to another place in its list. */
  draggable: boolean;
}

/** One task in a list, with a checkbox that marks it done or reopens it. */
export function row(task: Task, options: RowOptions): HTMLElement {
  const rec = recurrence(task);
  const due = task.due;
  const overdue = due !== null && !task.completed && due < options.today;
  return h(
    "li",
    {
      class: `row task${options.selected ? " selected" : ""}${task.completed ? " completed" : ""}${options.draggable ? " draggable" : ""}`,
      "data-ref": task.ref,
      draggable: options.draggable ? "true" : null,
    },
    h(
      "button",
      {
        type: "button",
        class: `check${task.completed ? " checked" : ""}`,
        "aria-label": task.completed ? "Reopen" : "Mark done",
        title: task.completed ? "Reopen" : "Mark done",
        onclick: (event: Event) => options.onToggle(event.currentTarget as HTMLElement),
      },
      task.completed ? icon("check", 14) : null,
    ),
    h(
      "button",
      {
        type: "button",
        class: "row-main",
        title: "Double-click to edit",
        onclick: options.onSelect,
        ondblclick: options.onEdit,
        "aria-pressed": String(options.selected),
      },
      line(task),
    ),
    h(
      "span",
      { class: "row-side" },
      rec === undefined ? null : h("span", { class: "rec muted" }, icon("repeat", 14), rec.replace("+", "")),
      due === null ? null : h("span", { class: `pill ${overdue ? "overdue" : "due"}` }, relative(due, options.today)),
      options.draggable ? h("span", { class: "grip", title: "Drag to reorder", "aria-hidden": "true" }, icon("grip", 16)) : null,
    ),
  );
}

/** The details of a task: its line as it is in the file, its fields, and the actions. */
export function details(task: Task, today: string, actions: Node | null = null): HTMLElement {
  const fields: [string, Node | string][] = [];
  if (task.projects.length > 0) {
    fields.push(["Project", h("span", {}, task.projects.map((name) => h("a", { class: "chip project", href: `#/projects/${encodeURIComponent(name)}` }, `+${name}`)))]);
  }
  if (task.contexts.length > 0) {
    fields.push(["Context", h("span", {}, task.contexts.map((name) => h("span", { class: "chip context" }, `@${name}`)))]);
  }
  if (task.priority !== null) {
    fields.push(["Priority", task.priority]);
  }
  if (task.due !== null) {
    fields.push(["Due", `${task.due} · ${relative(task.due, today)}`]);
  }
  const rec = recurrence(task);
  if (rec !== undefined) {
    fields.push(["Repeats", rec.startsWith("+") ? `every ${rec.slice(1)}, from the due date` : `every ${rec}, from completion`]);
  }
  if (task.created !== null) {
    fields.push(["Created", `${task.created} · ${relative(task.created, today)}`]);
  }
  if (task.completed_on !== null) {
    fields.push(["Completed", `${task.completed_on} · ${relative(task.completed_on, today)}`]);
  }
  const other = task.tags.filter(([key]) => key !== "due" && key !== "rec");
  if (other.length > 0) {
    fields.push(["Tags", other.map(([key, value]) => `${key}:${value}`).join("  ")]);
  }
  if (task.note !== null) {
    fields.push(["Note", task.note]);
  }
  return h(
    "div",
    { class: "details" },
    h("h2", { class: "details-title" }, line(task)),
    actions,
    h("p", { class: "label" }, `${task.list}.txt, line ${task.line}`),
    h("code", { class: "raw" }, task.text),
    h(
      "dl",
      { class: "fields" },
      fields.flatMap(([name, value]) => [h("dt", {}, name), h("dd", {}, value)]),
    ),
  );
}
