// The views of the lists: the inbox, the next actions, the todo list, and
// the archive. The next actions have filter chips for their contexts and
// projects.

import { getList, getNext, type ListName, type Task } from "../api";
import { h, replace } from "../dom";
import { type Context, heading, taskList } from "./common";

const TITLES: Record<ListName | "next", string> = {
  inbox: "Inbox",
  next: "Next actions",
  todo: "Todo",
  done: "Archive",
};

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
    replace(body, taskList(ctx, shown, source === "inbox" ? "The inbox is empty." : "Nothing here."));
  };
  draw();

  replace(
    ctx.shell.main,
    heading(TITLES[source], all.length, h("span", { class: "muted file" }, source === "next" ? "todo.txt, file order" : `${source}.txt`)),
    source === "next" ? chipBar : null,
    body,
  );
}
