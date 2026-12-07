// The weekly review: a card for each check, then the tasks of each check
// that has some, the projects without a next action, and the tasks done in
// the last days.

import { run } from "../actions";
import { archiveTasks, getReview, type Section, type Task } from "../api";
import { shortDate } from "../dates";
import { h, replace } from "../dom";
import { type Context, group, heading, taskList } from "./common";

/** The checks that ask for an action when they have tasks. */
const NEEDS_ACTION: ReadonlySet<Section["kind"]> = new Set<Section["kind"]>([
  "inbox",
  "unarchived",
  "overdue",
  "due_soon",
]);

function card(title: string, count: number, state: "clear" | "look" | "log", target: string): HTMLElement {
  return h(
    "a",
    { class: `card ${state}`, href: `#${target}` },
    h("span", { class: "card-head" }, h("strong", { class: "card-count" }, String(count)), h("span", { class: `state ${state}` }, state)),
    h("span", { class: "card-title" }, title),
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
  const state = (section: Section): "clear" | "look" | "log" =>
    section.tasks.length === 0 ? "clear" : NEEDS_ACTION.has(section.kind) ? "look" : "log";
  const anchor = (index: number): string => `review-${index}`;
  const clear = sections.filter((section) => state(section) === "clear").length;
  const checks = sections.length + 1;
  const stalled = review.stalled_projects;
  const unarchived = sections
    .filter((section) => section.kind === "unarchived")
    .reduce((count, section) => count + section.tasks.length, 0);
  // The cards jump to their sections in this view.
  const cards = h(
    "div",
    { class: "cards" },
    sections.map((section, index) => {
      const element = card(section.title, section.tasks.length, state(section), `/review`);
      element.addEventListener("click", (event) => {
        event.preventDefault();
        document.getElementById(anchor(index))?.scrollIntoView({ behavior: "smooth", block: "start" });
      });
      return element;
    }),
    card("Projects with no next action", stalled.length, stalled.length === 0 ? "clear" : "look", "/projects"),
    card(review.done.title, review.done.tasks.length, "log", "/review"),
  );
  replace(
    ctx.shell.main,
    heading(
      "Weekly review",
      `${clear + (stalled.length === 0 ? 1 : 0)} of ${checks} checks are clear`,
      unarchived === 0
        ? null
        : h(
            "button",
            { type: "button", class: "button push-right", onclick: () => void run(ctx, archiveTasks) },
            `Archive completed (${unarchived})`,
          ),
    ),
    cards,
    sections.map((section, index) =>
      section.tasks.length === 0
        ? null
        : h("div", { id: anchor(index) }, group(`${section.title} · ${section.tasks.length}`, taskList(ctx, section.tasks))),
    ),
    stalled.length === 0
      ? null
      : group(
          "Projects with no next action",
          h(
            "ul",
            { class: "plain" },
            stalled.map((name) => h("li", {}, h("a", { class: "chip project", href: `#/projects/${encodeURIComponent(name)}` }, `+${name}`))),
          ),
        ),
    h("h2", { class: "section-title" }, `${review.done.title} · ${review.done.tasks.length}`),
    doneByDay(ctx, review.done.tasks),
  );
}
