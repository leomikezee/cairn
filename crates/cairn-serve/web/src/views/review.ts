// The weekly review: the tasks of each check that has some, the projects
// without a next action, and the tasks done in the last days.

import { run } from "../actions";
import { archiveTasks, getReview, type Task } from "../api";
import { shortDate } from "../dates";
import { button, h, replace } from "../dom";
import { type Context, group, heading, taskList } from "./common";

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
  const stalled = review.stalled_projects;
  // A check without tasks is clear, and it does not show. The projects
  // without a next action are one more check.
  const clear = sections.filter((section) => section.tasks.length === 0).length + (stalled.length === 0 ? 1 : 0);
  const checks = sections.length + 1;
  const unarchived = sections
    .filter((section) => section.kind === "unarchived")
    .reduce((count, section) => count + section.tasks.length, 0);
  const archive = button(`Archive completed (${unarchived})`, {
    class: "button push-right",
    press: () => run(ctx, archiveTasks, () => `Archived ${unarchived} completed ${unarchived === 1 ? "task" : "tasks"}`),
  });
  replace(
    ctx.shell.main,
    heading("Weekly review", `${clear} of ${checks} checks clear`, unarchived === 0 ? null : archive),
    sections.map((section) =>
      section.tasks.length === 0 ? null : group([section.title, section.tasks.length], taskList(ctx, section.tasks)),
    ),
    stalled.length === 0
      ? null
      : group(
          ["Projects with no next action", stalled.length],
          h(
            "ul",
            { class: "plain" },
            stalled.map((name) => h("li", {}, h("a", { class: "chip project", href: `#/projects/${encodeURIComponent(name)}` }, `+${name}`))),
          ),
        ),
    h(
      "section",
      {},
      h("h2", { class: "section-title" }, review.done.title, h("span", { class: "count" }, String(review.done.tasks.length))),
      review.done.tasks.length === 0 ? h("p", { class: "muted" }, "No task was marked done in these days.") : doneByDay(ctx, review.done.tasks),
    ),
  );
}
