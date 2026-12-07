// The templates of the notes: the list, the template that is selected, and
// the forms that make, edit, and delete one. The notes view shows them at
// `#/notes?templates=1`. The server names the file of each template.

import { run } from "../actions";
import {
  createTemplate,
  deleteTemplate,
  getTemplate,
  getTemplateFiles,
  saveTemplate,
  type Template,
} from "../api";
import { field, formDialog, openSheet } from "../dialogs";
import { button, empty, h, replace } from "../dom";
import { type Context, heading } from "./common";
import { fileActions, openEditor } from "./note-editor";

/** The parameter of the address that shows the templates, such as `#/notes?templates=1`. */
export const TEMPLATES_PARAM = "templates";
/** The parameter of the address that names the selected template. */
export const TEMPLATE_PARAM = "template";

/** Returns the address of the templates, with a selected template or none. */
export function templatesHref(name: string | null = null): string {
  const params = new URLSearchParams({ [TEMPLATES_PARAM]: "1" });
  if (name !== null) {
    params.set(TEMPLATE_PARAM, name);
  }
  return `#/notes?${params.toString()}`;
}

/** The variables that a template can use, as `cairn note add` fills them in. */
function templateHint(): HTMLElement {
  const names = ["title", "id", "date", "time", "slug", "type", "tags", "folder"];
  return h(
    "p",
    { class: "hint" },
    "A new note fills in ",
    names.flatMap((name, index) => [index === 0 ? "" : " ", h("code", {}, `{{${name}}}`)]),
    ". In front matter, write ",
    h("code", {}, "title: {{yaml title}}"),
    " so a quote in a title keeps the YAML valid.",
  );
}

/** Opens a template in the editor page. */
function editTemplate(ctx: Context, template: Template): void {
  void openEditor(ctx, {
    kind: "template",
    title: template.name,
    path: template.path,
    text: template.text,
    save: async (text) => {
      await saveTemplate(template.name, template.text, text);
    },
    // A template is Handlebars source, so the text shows as it is.
    preview: null,
    hint: templateHint(),
  });
}

/** The form of a new template. It opens the new template in the editor. */
function newTemplateDialog(ctx: Context): HTMLDialogElement {
  const name = h("input", { type: "text", class: "field", name: "name", required: true, autocomplete: "off" });
  return formDialog({
    title: "New template",
    fields: [field("Name", name, "Such as meeting or work/standup.")],
    submitLabel: "Create",
    submit: async () => {
      const text = name.value.trim();
      if (text === "") {
        throw new Error("Enter a name for the template.");
      }
      const template = await createTemplate(text);
      ctx.notify(`Created ${template.path}`);
      // The address names the template without drawing the view again, so
      // the view shows it after the editor closes.
      window.history.replaceState(null, "", templatesHref(template.name));
      editTemplate(ctx, template);
    },
  });
}

/** The details of a template: its text as it is, and its actions. */
function templatePanel(ctx: Context, template: Template): HTMLElement {
  const edit = (): void => editTemplate(ctx, template);
  const remove = (): Promise<void> =>
    run(
      ctx,
      () => deleteTemplate(template.name, template.text),
      () => `Deleted ${template.path}`,
      {
        then: () => {
          ctx.shell.showDetail(null);
          window.location.hash = templatesHref();
        },
      },
    );
  return h(
    "article",
    { class: "note-panel" },
    h("div", { class: "panel-head" }, h("h2", { class: "note-title" }, template.name), h("p", { class: "muted mono path" }, template.path)),
    fileActions(
      "template",
      edit,
      `Delete ${template.path}? Notes made from it keep their text. This can't be undone.`,
      remove,
    ),
    templateHint(),
    h("code", { class: "raw", title: "Double-click to edit", ondblclick: edit }, template.text),
  );
}

/**
 * The templates, and the template that is selected. `topChips` are the
 * chips at the top of the notes view, which lead to the folders of the
 * notes.
 */
export async function templatesView(
  ctx: Context,
  selected: string | null,
  topChips: Promise<HTMLElement[]>,
): Promise<void> {
  const [files, template, chips] = await Promise.all([
    getTemplateFiles(),
    selected === null ? Promise.resolve(null) : getTemplate(selected),
    topChips,
  ]);
  if (!ctx.current()) {
    return;
  }
  replace(
    ctx.shell.main,
    h(
      "div",
      { class: "notes-tools" },
      h("span", { class: "push-right" }),
      button("New template", { class: "button filled", icon: "plus", press: () => openSheet(newTemplateDialog(ctx)) }),
    ),
    heading("templates", `${files.length} ${files.length === 1 ? "template" : "templates"}`),
    h("div", { class: "chips" }, chips),
    files.length === 0
      ? empty("No templates yet. A template gives a new note your own layout; the New note form lets you pick one.")
      : h(
          "ul",
          { class: "rows" },
          files.map((file) =>
            h(
              "li",
              { class: `row${file.name === selected ? " selected" : ""}` },
              h(
                "a",
                { class: "row-main", href: templatesHref(file.name) },
                h("span", { class: "line" }, file.name),
                h("span", { class: "row-meta mono" }, file.path),
              ),
            ),
          ),
        ),
  );
  ctx.shell.showDetail(template === null ? null : templatePanel(ctx, template));
}
