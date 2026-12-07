// The projects: each project with its counts, and the open tasks and the
// notes of the project that is selected.

import { getProject, getProjects, type ProjectDetail } from "../api";
import { empty, h, replace } from "../dom";
import { type Context, group, heading, taskList } from "./common";

function projectPanel(ctx: Context, project: ProjectDetail): HTMLElement {
  return h(
    "div",
    { class: "project-panel" },
    h("p", { class: "label" }, "Project"),
    h("h2", { class: "chip-title project" }, `+${project.name}`),
    group("Open tasks", taskList(ctx, project.tasks, "No open task.")),
    group(
      "Notes",
      project.notes.length === 0
        ? h("p", { class: "muted" }, `No note has the tag ${project.name}.`)
        : h(
            "ul",
            { class: "plain" },
            project.notes.map((note) =>
              h("li", {}, h("a", { class: "note-link", href: `#/notes?note=${encodeURIComponent(note.path)}` }, note.title)),
            ),
          ),
    ),
  );
}

export async function projectsView(ctx: Context): Promise<void> {
  const selected = ctx.route.rest[0];
  const [projects, detail] = await Promise.all([
    getProjects(),
    selected === undefined ? Promise.resolve(null) : getProject(selected),
  ]);
  if (!ctx.current()) {
    return;
  }
  replace(
    ctx.shell.main,
    heading("Projects", projects.length),
    projects.length === 0
      ? empty("No project has an open task. A task belongs to a project with a word such as +kitchen.")
      : h(
          "ul",
          { class: "rows" },
          projects.map((project) =>
            h(
              "li",
              { class: `row${project.name === selected ? " selected" : ""}` },
              h(
                "a",
                { class: "row-main", href: `#/projects/${encodeURIComponent(project.name)}` },
                h("span", { class: "line" }, h("span", { class: "chip project" }, `+${project.name}`)),
                h("span", { class: "row-meta" }, `${project.open} open, ${project.next} next`),
              ),
            ),
          ),
        ),
  );
  ctx.shell.showDetail(detail === null ? null : projectPanel(ctx, detail));
}
