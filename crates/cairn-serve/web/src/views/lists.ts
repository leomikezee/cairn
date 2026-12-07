// The views of the lists: the inbox, the next actions, the todo list, and
// the archive. The next actions have filter chips for their contexts and
// projects.

import { getList, getNext, type ListName, type Task } from "../api";
import { button, empty, h, replace } from "../dom";
import { LIST_LABELS } from "../labels";
import { type Context, heading, taskList } from "./common";

const TITLES: Record<ListName | "next", string> = { ...LIST_LABELS, next: "Next actions" };

/** A filter chip: all tasks, a context such as `@work`, or a project such as `+cairn`. */
interface Chip {
  key: string;
  label: string;
  count: number;
  matches: (task: Task) => boolean;
}

/** Returns a chip for each context and each project of the tasks, the most used first. */
function chips(tasks: Task[]): Chip[] {
  const counts = new Map<string, number>();
  for (const task of tasks) {
    for (const name of task.contexts) {
      counts.set(`@${name}`, (counts.get(`@${name}`) ?? 0) + 1);
    }
    for (const name of task.projects) {
      counts.set(`+${name}`, (counts.get(`+${name}`) ?? 0) + 1);
    }
  }
  const words = [...counts.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  return [
    { key: "", label: "All", count: tasks.length, matches: () => true },
    ...words.map(([word, count]) => ({
      key: word,
      label: word,
      count,
      matches: (task: Task) =>
        word.startsWith("@") ? task.contexts.includes(word.slice(1)) : task.projects.includes(word.slice(1)),
    })),
  ];
}

/** What an empty list says, and the next step where there is one. */
function emptyState(ctx: Context, source: ListName | "next"): HTMLElement {
  switch (source) {
    case "inbox":
      return empty(
        "The inbox is empty.",
        button("Capture a task", { icon: "plus", press: () => ctx.shell.openCapture() }),
      );
    case "next":
      return empty(`No next actions. Open tasks in ${LIST_LABELS.todo} show here.`);
    case "todo":
      return empty(
        `${LIST_LABELS.todo} has no tasks. Move a task here from ${LIST_LABELS.inbox} when you know what to do with it.`,
      );
    case "done":
      return empty("The archive is empty. Tasks you mark done move here.");
  }
}

export async function listView(ctx: Context, source: ListName | "next"): Promise<void> {
  const list = source === "next" ? await getNext() : await getList(source);
  if (!ctx.current()) {
    return;
  }
  const all = list.tasks;
  const available = chips(all);
  const context = ctx.route.params.get("context");
  const project = ctx.route.params.get("project");
  let active = context !== null ? `@${context}` : project !== null ? `+${project}` : "";
  if (!available.some((chip) => chip.key === active)) {
    active = "";
  }

  const chipBar = h("div", { class: "chips", role: "group", "aria-label": "Filter" });
  const body = h("div", { class: "list-body" });

  const draw = (): void => {
    const chip = available.find((item) => item.key === active) ?? available[0];
    const shown = chip === undefined ? all : all.filter(chip.matches);
    replace(
      chipBar,
      available.length > 1
        ? available.map((item) =>
            h(
              "button",
              {
                type: "button",
                class: `filter${item.key === active ? " on" : ""}${item.key.startsWith("@") ? " context" : item.key.startsWith("+") ? " project" : ""}`,
                "aria-pressed": String(item.key === active),
                onclick: () => {
                  active = item.key;
                  draw();
                },
              },
              item.label,
              h("span", { class: "count" }, String(item.count)),
            ),
          )
        : null,
    );
    // The inbox, the todo list, and the next actions show the lines in the
    // order of the file, so a drag changes that order. The archive does not.
    replace(body, taskList(ctx, shown, emptyState(ctx, source), source !== "done"));
  };
  draw();

  replace(
    ctx.shell.main,
    // The title names a list already. The next actions say which list they come from.
    heading(
      TITLES[source],
      all.length,
      source === "next" ? h("span", { class: "muted file" }, `From ${LIST_LABELS.todo}, in its order`) : null,
    ),
    source === "next" ? chipBar : null,
    body,
  );
}
