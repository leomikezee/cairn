// The weekly review: a card for each check, then the tasks of each check
// that has some, the projects without a next action, and the tasks done in
// the last days.

import { run } from "../actions";
import { archiveTasks, getReview, type Section, type Task } from "../api";
import { shortDate } from "../dates";
import { busy, h, replace } from "../dom";
import { type Context, group, heading, taskList } from "./common";

/** The checks that ask for an action when they have tasks. */
const NEEDS_ACTION: ReadonlySet<Section["kind"]> = new Set<Section["kind"]>([
  "inbox",
  "unarchived",
  "overdue",
  "due_soon",
]);

/** The state of a check: nothing to do, something to act on, or a list to read. */
type State = "clear" | "look" | "log";

const STATE_LABELS: Record<State, string> = {
  clear: "Clear",
  look: "Needs attention",
  log: "Look over",
};

/**
 * A card of a check. A press scrolls to the tasks of the check in this view;
 * a clear check has no tasks, so its card is not a link.
 */
function card(title: string, count: number, state: State, anchor: string | null): HTMLElement {
  const content = [
    h("span", { class: "card-head" }, h("strong", { class: "card-count" }, String(count)), h("span", { class: `state ${state}` }, STATE_LABELS[state])),
    h("span", { class: "card-title" }, title),
  ];
  if (anchor === null || count === 0) {
    return h("div", { class: `card ${state}` }, content);
  }
  const target: string = anchor;
  return h(
    "a",
    {
      class: `card ${state}`,
      href: `#/review`,
      onclick: (event: Event) => {
        event.preventDefault();
        const smooth = !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
        document.getElementById(target)?.scrollIntoView({ behavior: smooth ? "smooth" : "auto", block: "start" });
      },
    },
    content,
  );
}

/** The tasks done in the last days, one group for each day, the latest first. */
function doneByDay(ctx: Context, tasks: Task[]): HTMLElement[] {
  const days = new Map<string, Task[]>();
  for (const task of tasks) {
    const key = task.completed_on ?? "";
    days.set(key, [...(days.get(key) ?? []), task]);
  }
  return [...days.entries()].map(([date, items]) => group(date === "" ? "No date" : shortDate(date), taskList(ctx, items)));
}

export async function reviewView(ctx: Context): Promise<void> {
  const review = await getReview();
  if (!ctx.current()) {
    return;
  }
  const sections = review.sections;
  const state = (section: Section): State =>
    section.tasks.length === 0 ? "clear" : NEEDS_ACTION.has(section.kind) ? "look" : "log";
  const anchor = (index: number): string => `review-${index}`;
  const clear = sections.filter((section) => state(section) === "clear").length;
  const checks = sections.length + 1;
  const stalled = review.stalled_projects;
  const unarchived = sections
    .filter((section) => section.kind === "unarchived")
    .reduce((count, section) => count + section.tasks.length, 0);
  const archive: HTMLButtonElement = h(
    "button",
    {
      type: "button",
      class: "button push-right",
      onclick: () =>
        void busy(archive, () =>
          run(ctx, archiveTasks, () => `Archived ${unarchived} completed ${unarchived === 1 ? "task" : "tasks"}`),
        ),
    },
    `Archive completed (${unarchived})`,
  );
  const cards = h(
    "div",
    { class: "cards" },
    sections.map((section, index) => card(section.title, section.tasks.length, state(section), anchor(index))),
    card("Projects with no next action", stalled.length, stalled.length === 0 ? "clear" : "look", "review-stalled"),
    card(review.done.title, review.done.tasks.length, "log", "review-done"),
  );
  replace(
    ctx.shell.main,
    heading("Weekly review", `${clear + (stalled.length === 0 ? 1 : 0)} of ${checks} checks clear`, unarchived === 0 ? null : archive),
    cards,
    sections.map((section, index) =>
      section.tasks.length === 0
        ? null
        : h("div", { id: anchor(index) }, group([section.title, section.tasks.length], taskList(ctx, section.tasks))),
    ),
    stalled.length === 0
      ? null
      : h(
          "div",
          { id: "review-stalled" },
          group(
            ["Projects with no next action", stalled.length],
            h(
              "ul",
              { class: "plain" },
              stalled.map((name) => h("li", {}, h("a", { class: "chip project", href: `#/projects/${encodeURIComponent(name)}` }, `+${name}`))),
            ),
          ),
        ),
    h(
      "div",
      { id: "review-done" },
      h("h2", { class: "section-title" }, review.done.title, h("span", { class: "count" }, String(review.done.tasks.length))),
      review.done.tasks.length === 0 ? h("p", { class: "muted" }, "No task was marked done in these days.") : doneByDay(ctx, review.done.tasks),
    ),
  );
}
