// The notes: the folders, the notes of a folder or of a search, and the
// note that is selected, with its links, its backlinks, its projects, and
// its tasks.
//
// The text of a note shows as it is in the file, with each wikilink as a
// link. The server resolves the wikilinks, so this module only finds them
// in the text.

import {
  ApiError,
  createFolder,
  createNote,
  createTemplate,
  deleteNote,
  deleteTemplate,
  getTemplate,
  saveNote,
  saveTemplate,
  type Template,
  getFolder,
  getNote,
  getTemplates,
  searchNotes,
  type NoteDetail,
  type NoteSummary,
} from "../api";
import { busy, empty, errorText, h, icon, replace, type IconName } from "../dom";
import type * as EditorModule from "../editor";
import type { FormatKind } from "../editor";
import { type Context, group, heading, taskList } from "./common";

/** The folder of the notes, where the view starts. */
const HOME = "notes";
/** The other folder at the top. */
const JOURNAL = "journal";

/** A wikilink in a text: `[[target]]`, `[[target|shown text]]`, or `[[target#heading]]`. */
const WIKILINK = /\[\[([^[\]]+)\]\]/g;

/** Returns the count of a folder, such as `3 notes`, or `3 journals` in the journal folder. */
function countOf(path: string, count: number): string {
  const journal = path === JOURNAL || path.startsWith(`${JOURNAL}/`);
  const noun = journal ? "journal" : "note";
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}

/** Returns the folder of a vault path. */
function folderOf(path: string): string {
  const at = path.lastIndexOf("/");
  return at === -1 ? "" : path.slice(0, at);
}

function noteHref(path: string, params: URLSearchParams): string {
  const next = new URLSearchParams(params);
  next.set("note", path);
  return `#/notes?${next.toString()}`;
}

/** Returns one line of a note, with each wikilink as a link or as a broken link. */
function lineWithLinks(line: string, note: NoteDetail, params: URLSearchParams): Node[] {
  const nodes: Node[] = [];
  let last = 0;
  for (const match of line.matchAll(WIKILINK)) {
    const inner = match[1] ?? "";
    const start = match.index ?? 0;
    nodes.push(document.createTextNode(line.slice(last, start)));
    const bar = inner.indexOf("|");
    const shown = bar === -1 ? inner : inner.slice(bar + 1);
    const target = (bar === -1 ? inner : inner.slice(0, bar)).split("#")[0]?.trim() ?? "";
    const link = note.wikilinks.find((item) => item.target.trim() === target);
    nodes.push(
      link?.path
        ? h("a", { class: "wikilink", href: noteHref(link.path, params) }, shown)
        : h("span", { class: "wikilink broken", title: "No note has this name" }, shown),
    );
    last = start + match[0].length;
  }
  nodes.push(document.createTextNode(line.slice(last)));
  return nodes;
}

/** The text of a note, line by line. A heading line gets the look of a heading. */
function noteBody(note: NoteDetail, params: URLSearchParams): HTMLElement {
  let fenced = false;
  const lines = note.body.split("\n").map((text) => {
    if (text.trimStart().startsWith("```")) {
      fenced = !fenced;
      return h("div", { class: "note-line code" }, text);
    }
    if (fenced) {
      return h("div", { class: "note-line code" }, text);
    }
    const heading = /^(#{1,6})\s/.exec(text);
    const level = heading?.[1]?.length;
    return h(
      "div",
      { class: level === undefined ? "note-line" : `note-line heading h${level}` },
      text === "" ? " " : lineWithLinks(text, note, params),
    );
  });
  return h("div", { class: "note-body" }, lines);
}

function noteList(notes: NoteSummary[], selected: string | null, params: URLSearchParams): HTMLElement {
  return h(
    "ul",
    { class: "rows" },
    notes.map((note) =>
      h(
        "li",
        { class: `row${note.path === selected ? " selected" : ""}` },
        h(
          "a",
          { class: "row-main", href: noteHref(note.path, params) },
          h("span", { class: "line" }, note.label === "" ? note.title : note.label),
          h("span", { class: "row-meta mono" }, note.journal ?? note.id),
        ),
      ),
    ),
  );
}

function notePanel(ctx: Context, note: NoteDetail, params: URLSearchParams): HTMLElement {
  const summaries = (title: string, notes: NoteSummary[]): HTMLElement | null =>
    notes.length === 0
      ? null
      : group(
          [title, notes.length],
          h(
            "ul",
            { class: "plain" },
            notes.map((item) => h("li", {}, h("a", { class: "note-link", href: noteHref(item.path, params) }, item.title))),
          ),
        );
  const linked = note.links.flatMap((link) => (link.note === null ? [] : [link.note]));
  const broken = note.links.flatMap((link) => (link.broken === null ? [] : [link.broken]));
  const body = noteBody(note, params);
  const bar = h("div", { class: "actions" });
  const edit = (): void =>
    void openEditor(ctx, {
      kind: "note",
      title: note.title,
      path: note.path,
      text: note.text,
      save: async (text) => {
        await saveNote(note.path, note.text, text);
      },
      preview: (text) => noteBody({ ...note, body: bodyOf(text) }, params),
    });
  const buttons = (): HTMLElement[] => [
    h("button", { type: "button", class: "button", onclick: edit }, icon("edit", 16), "Edit"),
    h(
      "button",
      {
        type: "button",
        class: "icon-button danger",
        "aria-label": "Delete note",
        title: "Delete note",
        onclick: () => replace(bar, deleteNoteConfirm(ctx, note, () => replace(bar, buttons()))),
      },
      icon("trash", 18),
    ),
  ];
  replace(bar, buttons());
  body.title = "Double-click to edit";
  body.addEventListener("dblclick", (event) => {
    // A double click on a link follows the link, not the editor.
    if (!(event.target instanceof Element) || event.target.closest("a") === null) {
      edit();
    }
  });
  const panel = h(
    "article",
    { class: "note-panel" },
    h("div", { class: "panel-head" }, h("h2", { class: "note-title" }, note.title), h("p", { class: "muted mono path" }, note.path)),
    bar,
    h(
      "div",
      { class: "chips" },
      h("span", { class: "chip plain mono" }, `id ${note.id}`),
      note.kind === null ? null : h("span", { class: "chip plain" }, note.kind),
      note.tags.map((tag) => h("span", { class: "chip tag" }, `#${tag}`)),
      note.projects.map((name) => h("a", { class: "chip project", href: `#/projects/${encodeURIComponent(name)}` }, `+${name}`)),
    ),
    body,
    summaries("Links", linked),
    broken.length === 0 ? null : group("Broken links", h("p", { class: "muted" }, broken.join(", "))),
    summaries("Backlinks", note.backlinks),
    note.tasks.length === 0 ? null : group("Tasks", taskList(ctx, note.tasks)),
  );
  return panel;
}

/** The address of the bundle of the editor. A variable, so esbuild leaves the import to the browser. */
const EDITOR_URL = "/editor.js";

/** The buttons of the toolbar of the editor. */
const FORMATS: readonly { kind: FormatKind; label: string; icon: IconName }[] = [
  { kind: "heading", label: "Heading", icon: "heading" },
  { kind: "bold", label: "Bold (Ctrl+B)", icon: "bold" },
  { kind: "italic", label: "Italic (Ctrl+I)", icon: "italic" },
  { kind: "list", label: "List", icon: "list" },
  { kind: "task", label: "Task list", icon: "task" },
  { kind: "link", label: "Link (Ctrl+K)", icon: "link" },
  { kind: "wikilink", label: "Link to a note", icon: "wikilink" },
];

/** Returns the text of a note after its front matter, as the note view shows it. */
function bodyOf(text: string): string {
  const front = /^---\r?\n[\s\S]*?\r?\n(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/.exec(text);
  return (front === null ? text : text.slice(front[0].length)).replace(/^(?:[ \t]*\r?\n)+/, "");
}

/** A file that the editor page edits: a note or a template. */
interface EditedFile {
  /** The word for the file in the messages. */
  kind: "note" | "template";
  title: string;
  path: string;
  /** The text of the file when the app read it. */
  text: string;
  /** Saves the text. The server refuses it if the file changed meanwhile. */
  save: (text: string) => Promise<void>;
  /** Draws the text as the app shows it, or `null` for no preview. */
  preview: ((text: string) => Node) | null;
  /** A line of help under the toolbar. */
  hint?: Node;
}

/**
 * Opens the markdown editor of a note in the whole content area: a toolbar,
 * the editor, and a preview beside it on request. The save sends the text
 * that the app read, so the server refuses it if the file changed in the
 * meantime, and the text in the editor stays.
 */
async function openEditor(ctx: Context, file: EditedFile): Promise<void> {
  ctx.shell.showDetail(null);
  const host = h("div", { class: "editor-host" });
  const preview = h("div", { class: "editor-preview note-body", "aria-label": "Preview", hidden: true });
  const problem = h("p", { class: "error", role: "alert" });
  const save: HTMLButtonElement = h("button", { type: "button", class: "button filled" }, "Save");
  const cancel = h("button", { type: "button", class: "button text" }, "Cancel");
  const previewButton = h(
    "button",
    { type: "button", class: "icon-button", "aria-pressed": "false", "aria-label": "Preview", title: "Preview" },
    icon("preview", 18),
  );
  const toolbar = h("div", { class: "editor-toolbar", role: "toolbar", "aria-label": "Format" });
  const page = h(
    "section",
    { class: "note-editor", "aria-label": `Editing ${file.path}` },
    h(
      "div",
      { class: "editor-head" },
      h("div", { class: "panel-head" }, h("h1", {}, file.title), h("p", { class: "muted mono path" }, file.path)),
      h("div", { class: "button-row" }, cancel, save),
    ),
    h("div", { class: "editor-bar" }, toolbar, file.preview === null ? null : previewButton),
    file.hint ?? null,
    problem,
    h("div", { class: "editor-body" }, host, preview),
  );
  replace(ctx.shell.main, page);
  replace(host, h("p", { class: "loading" }, "Loading the editor…"));

  let editorModule: typeof EditorModule;
  try {
    editorModule = (await import(EDITOR_URL)) as typeof EditorModule;
  } catch {
    replace(host, h("p", { class: "failure", role: "alert" }, "Can't load the editor. Check the connection to cairn serve, then try again."));
    cancel.addEventListener("click", () => ctx.refresh());
    return;
  }
  if (!page.isConnected) {
    return;
  }
  replace(host);

  let previewTimer: number | undefined;
  const drawPreview = (): void => {
    replace(preview, file.preview?.(editor.text()) ?? null);
  };
  const close = (): void => {
    window.removeEventListener("beforeunload", guard);
    editor.destroy();
    ctx.refresh();
  };
  const dirty = (): boolean => editor.text() !== file.text;
  // A reload or a closed tab asks first while the editor has changes. The
  // editor may be gone already, after the person went to another place.
  const guard = (event: BeforeUnloadEvent): void => {
    if (!page.isConnected) {
      window.removeEventListener("beforeunload", guard);
    } else if (dirty()) {
      event.preventDefault();
    }
  };
  const store = (): void =>
    void busy(save, async () => {
      if (!dirty()) {
        close();
        return;
      }
      try {
        await file.save(editor.text());
        page.removeAttribute("data-dirty");
        ctx.notify("Saved");
        close();
      } catch (error) {
        replace(
          problem,
          error instanceof ApiError && error.status === 409
            ? `The ${file.kind} changed on another device since you opened it. Nothing is saved. Copy your text, then open the ${file.kind} again.`
            : errorText(error),
        );
      }
    });
  const editor = editorModule.createEditor(host, file.text, {
    save: store,
    changed: () => {
      page.toggleAttribute("data-dirty", dirty());
      if (!preview.hidden) {
        window.clearTimeout(previewTimer);
        previewTimer = window.setTimeout(drawPreview, 250);
      }
    },
  });
  replace(
    toolbar,
    FORMATS.map((item) =>
      h(
        "button",
        {
          type: "button",
          class: "icon-button",
          "aria-label": item.label,
          title: item.label,
          // The editor keeps its selection while the button is pressed.
          onmousedown: (event: Event) => event.preventDefault(),
          onclick: () => editor.format(item.kind),
        },
        icon(item.icon, 18),
      ),
    ),
  );
  previewButton.addEventListener("click", () => {
    // `hidden` can also be "until-found" in the DOM types; the preview only uses true and false.
    const on = preview.hidden === true;
    preview.hidden = !on;
    previewButton.setAttribute("aria-pressed", String(on));
    page.classList.toggle("with-preview", on);
    if (on) {
      drawPreview();
    } else {
      editor.focus();
    }
  });
  save.addEventListener("click", store);
  cancel.addEventListener("click", () => {
    if (!dirty() || window.confirm(`Discard your changes to this ${file.kind}?`)) {
      close();
    }
  });
  window.addEventListener("beforeunload", guard);
  editor.focus();
}

/** Asks before a note file is deleted, in place of the buttons of the note. */
function deleteNoteConfirm(ctx: Context, note: NoteDetail, cancel: () => void): HTMLElement {
  const remove: HTMLButtonElement = h(
    "button",
    {
      type: "button",
      class: "button danger",
      onclick: () =>
        void busy(remove, async () => {
          try {
            await deleteNote(note.path, note.text);
            ctx.notify(`Deleted ${note.path}`);
            ctx.shell.showDetail(null);
            const folder = `#/notes?path=${encodeURIComponent(folderOf(note.path))}`;
            if (window.location.hash === folder) {
              ctx.refresh();
            } else {
              window.location.hash = folder;
            }
          } catch (error) {
            ctx.notify(errorText(error), true);
            ctx.refresh();
          }
        }),
    },
    icon("trash", 16),
    "Delete",
  );
  queueMicrotask(() => remove.focus());
  return h(
    "div",
    { class: "confirm", role: "group", "aria-label": "Delete note" },
    h("p", {}, `Delete ${note.path}? This can't be undone.`),
    h(
      "div",
      { class: "button-row" },
      h("button", { type: "button", class: "button text", onclick: cancel }, "Cancel"),
      remove,
    ),
  );
}

/** Returns the folder of a new note, below `notes/`, for a folder of the view. */
function noteFolder(path: string): string {
  if (path === HOME) {
    return "";
  }
  return path.startsWith(`${HOME}/`) ? path.slice(HOME.length + 1) : "";
}

/** True for `notes/` and the folders below it, where a new folder can go. */
function inNotes(path: string): boolean {
  return path === HOME || path.startsWith(`${HOME}/`);
}

/** The form of a new folder, inside the folder that the view shows. */
function newFolderDialog(ctx: Context, parent: string): HTMLDialogElement {
  const name = h("input", { type: "text", class: "field", name: "name", required: true, autocomplete: "off" });
  const problem = h("p", { class: "error", role: "alert" });
  const inside = parent === "" ? `${HOME}/` : `${HOME}/${parent}/`;
  const close = (): void => {
    dialog.close();
    dialog.remove();
  };
  const form: HTMLFormElement = h(
    "form",
    {
      class: "stack",
      onsubmit: (event: Event) => {
        event.preventDefault();
        const text = name.value.trim().replace(/^\/+|\/+$/g, "");
        if (text === "") {
          return;
        }
        void busy(form, async () => {
          try {
            const created = await createFolder(parent === "" ? text : `${parent}/${text}`);
            close();
            ctx.notify(`Created ${created.path}`);
            window.location.hash = `#/notes?path=${encodeURIComponent(created.path)}`;
          } catch (error) {
            // A message under the open dialog would be hidden, so the error shows in the form.
            replace(problem, errorText(error));
          }
        });
      },
    },
    h("h2", {}, "New folder"),
    problem,
    h(
      "label",
      { class: "stack-field" },
      h("span", { class: "label" }, "Name"),
      name,
      h("span", { class: "hint" }, `Inside ${inside}. Use / to make folders inside it, such as projects/kitchen.`),
    ),
    h(
      "div",
      { class: "button-row" },
      h("button", { type: "button", class: "button text", onclick: close }, "Cancel"),
      h("button", { type: "submit", class: "button filled" }, "Create"),
    ),
  );
  const dialog: HTMLDialogElement = h("dialog", { class: "sheet form-sheet", "aria-label": "New folder" }, form);
  dialog.addEventListener("close", () => dialog.remove());
  return dialog;
}

/** The form of a new note: its title, its folder, and an optional template. */
function newNoteDialog(ctx: Context, folder: string): HTMLDialogElement {
  const title = h("input", { type: "text", class: "field", name: "title", required: true, autocomplete: "off" });
  const place = h("input", { type: "text", class: "field", name: "folder", value: folder, autocomplete: "off" });
  const template = h("select", { class: "field", name: "template" }, h("option", { value: "" }, "No template"));
  void getTemplates()
    .then((names) => {
      for (const name of names) {
        template.appendChild(h("option", { value: name }, name));
      }
    })
    .catch(() => {
      // Without the list, a note starts without a template.
    });
  const close = (): void => {
    dialog.close();
    dialog.remove();
  };
  const problem = h("p", { class: "error", role: "alert" });
  const dialog: HTMLDialogElement = h(
    "dialog",
    { class: "sheet form-sheet", "aria-label": "New note" },
    h(
      "form",
      {
        class: "stack",
        onsubmit: (event: Event) => {
          event.preventDefault();
          const form = event.currentTarget as HTMLFormElement;
          void busy(form, async () => {
            try {
              const note = await createNote({
                title: title.value.trim(),
                folder: place.value.trim(),
                template: template.value,
              });
              close();
              ctx.notify(`Created ${note.path}`);
              window.location.hash = `#/notes?note=${encodeURIComponent(note.path)}`;
            } catch (error) {
              // A message under the open dialog would be hidden, so the error shows in the form.
              replace(problem, errorText(error));
            }
          });
        },
      },
      h("h2", {}, "New note"),
      problem,
      h("label", { class: "stack-field" }, h("span", { class: "label" }, "Title"), title),
      h(
        "label",
        { class: "stack-field" },
        h("span", { class: "label" }, "Folder"),
        place,
        h("span", { class: "hint" }, "Inside notes/. Leave it empty for notes/ itself."),
      ),
      h("label", { class: "stack-field" }, h("span", { class: "label" }, "Template"), template),
      h(
        "div",
        { class: "button-row" },
        h("button", { type: "button", class: "button text", onclick: close }, "Cancel"),
        h("button", { type: "submit", class: "button filled" }, "Create"),
      ),
    ),
  );
  dialog.addEventListener("close", () => dialog.remove());
  return dialog;
}

/** The parameter of the address that shows the templates, such as `#/notes?templates=1`. */
const TEMPLATES_PARAM = "templates";
/** The parameter of the address that names the selected template. */
const TEMPLATE_PARAM = "template";

/** Returns the address of the templates, with a selected template or none. */
function templatesHref(name: string | null = null): string {
  const params = new URLSearchParams({ [TEMPLATES_PARAM]: "1" });
  if (name !== null) {
    params.set(TEMPLATE_PARAM, name);
  }
  return `#/notes?${params.toString()}`;
}

/** The chips at the top of the notes: the two folders of notes and the templates. */
function topChips(shown: string | null): HTMLElement[] {
  return [
    ...[HOME, JOURNAL].map((name) =>
      h("a", { class: `filter${shown === name ? " on" : ""}`, href: `#/notes?path=${name}` }, name),
    ),
    h("a", { class: `filter${shown === null ? " on" : ""}`, href: templatesHref() }, "templates"),
  ];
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
  const problem = h("p", { class: "error", role: "alert" });
  const close = (): void => {
    dialog.close();
    dialog.remove();
  };
  const form: HTMLFormElement = h(
    "form",
    {
      class: "stack",
      onsubmit: (event: Event) => {
        event.preventDefault();
        const text = name.value.trim();
        if (text === "") {
          return;
        }
        void busy(form, async () => {
          try {
            const template = await createTemplate(text);
            close();
            ctx.notify(`Created ${template.path}`);
            // The address names the template without drawing the view
            // again, so the view shows it after the editor closes.
            window.history.replaceState(null, "", templatesHref(template.name));
            editTemplate(ctx, template);
          } catch (error) {
            // A message under the open dialog would be hidden, so the error shows in the form.
            replace(problem, errorText(error));
          }
        });
      },
    },
    h("h2", {}, "New template"),
    problem,
    h(
      "label",
      { class: "stack-field" },
      h("span", { class: "label" }, "Name"),
      name,
      h("span", { class: "hint" }, `Such as meeting or work/standup. It goes in ${TEMPLATES_FOLDER}/.`),
    ),
    h(
      "div",
      { class: "button-row" },
      h("button", { type: "button", class: "button text", onclick: close }, "Cancel"),
      h("button", { type: "submit", class: "button filled" }, "Create"),
    ),
  );
  const dialog: HTMLDialogElement = h("dialog", { class: "sheet form-sheet", "aria-label": "New template" }, form);
  dialog.addEventListener("close", () => dialog.remove());
  return dialog;
}

/** The folder of the templates, for the help texts. */
const TEMPLATES_FOLDER = `${HOME}/templates`;

/** The details of a template: its text as it is, and its actions. */
function templatePanel(ctx: Context, template: Template): HTMLElement {
  const bar = h("div", { class: "actions" });
  const buttons = (): HTMLElement[] => [
    h("button", { type: "button", class: "button", onclick: () => editTemplate(ctx, template) }, icon("edit", 16), "Edit"),
    h(
      "button",
      {
        type: "button",
        class: "icon-button danger",
        "aria-label": "Delete template",
        title: "Delete template",
        onclick: () => replace(bar, deleteTemplateConfirm(ctx, template, () => replace(bar, buttons()))),
      },
      icon("trash", 18),
    ),
  ];
  replace(bar, buttons());
  const text = h("code", { class: "raw", title: "Double-click to edit" }, template.text);
  text.addEventListener("dblclick", () => editTemplate(ctx, template));
  return h(
    "article",
    { class: "note-panel" },
    h("div", { class: "panel-head" }, h("h2", { class: "note-title" }, template.name), h("p", { class: "muted mono path" }, template.path)),
    bar,
    templateHint(),
    text,
  );
}

/** Asks before a template file is deleted, in place of its buttons. */
function deleteTemplateConfirm(ctx: Context, template: Template, cancel: () => void): HTMLElement {
  const remove: HTMLButtonElement = h(
    "button",
    {
      type: "button",
      class: "button danger",
      onclick: () =>
        void busy(remove, async () => {
          try {
            await deleteTemplate(template.name, template.text);
            ctx.notify(`Deleted ${template.path}`);
            ctx.shell.showDetail(null);
            window.location.hash = templatesHref();
          } catch (error) {
            ctx.notify(errorText(error), true);
            ctx.refresh();
          }
        }),
    },
    icon("trash", 16),
    "Delete",
  );
  queueMicrotask(() => remove.focus());
  return h(
    "div",
    { class: "confirm", role: "group", "aria-label": "Delete template" },
    h("p", {}, `Delete ${template.path}? Notes made from it keep their text. This can't be undone.`),
    h(
      "div",
      { class: "button-row" },
      h("button", { type: "button", class: "button text", onclick: cancel }, "Cancel"),
      remove,
    ),
  );
}

/** The templates of `notes/templates/`, and the template that is selected. */
async function templatesView(ctx: Context, selected: string | null): Promise<void> {
  const [names, template] = await Promise.all([
    getTemplates(),
    selected === null ? Promise.resolve(null) : getTemplate(selected),
  ]);
  if (!ctx.current()) {
    return;
  }
  const open = (): void => {
    const dialog = newTemplateDialog(ctx);
    document.body.appendChild(dialog);
    dialog.showModal();
    dialog.querySelector("input")?.focus();
  };
  const newButton = (): HTMLElement =>
    h("button", { type: "button", class: "button filled", onclick: open }, icon("plus", 16), "New template");
  replace(
    ctx.shell.main,
    h("div", { class: "notes-tools" }, h("span", { class: "push-right" }), newButton()),
    heading("templates", `${names.length} ${names.length === 1 ? "template" : "templates"}`),
    h("div", { class: "chips" }, topChips(null)),
    names.length === 0
      ? empty(
          `No templates yet. A template gives a new note your own layout; the New note form lets you pick one. Templates live in ${TEMPLATES_FOLDER}/.`,
        )
      : h(
          "ul",
          { class: "rows" },
          names.map((name) =>
            h(
              "li",
              { class: `row${name === selected ? " selected" : ""}` },
              h(
                "a",
                { class: "row-main", href: templatesHref(name) },
                h("span", { class: "line" }, name),
                h("span", { class: "row-meta mono" }, `${TEMPLATES_FOLDER}/${name}.md`),
              ),
            ),
          ),
        ),
  );
  ctx.shell.showDetail(template === null ? null : templatePanel(ctx, template));
}

export async function notesView(ctx: Context): Promise<void> {
  const params = ctx.route.params;
  if (params.has(TEMPLATES_PARAM)) {
    await templatesView(ctx, params.get(TEMPLATE_PARAM));
    return;
  }
  const query = params.get("q");
  const selected = params.get("note");
  const path = params.get("path") ?? (selected === null ? HOME : folderOf(selected));
  const [folder, found, note] = await Promise.all([
    query === null ? getFolder(path) : Promise.resolve(null),
    query === null ? Promise.resolve(null) : searchNotes(query),
    selected === null ? Promise.resolve(null) : getNote(selected),
  ]);
  if (!ctx.current()) {
    return;
  }

  const search = h("input", {
    type: "search",
    name: "q",
    placeholder: "Search notes",
    "aria-label": "Search notes",
    value: query ?? "",
  });
  const form = h(
    "form",
    {
      class: "search",
      role: "search",
      onsubmit: (event: Event) => {
        event.preventDefault();
        const words = search.value.trim();
        window.location.hash = words === "" ? "#/notes" : `#/notes?q=${encodeURIComponent(words)}`;
      },
    },
    icon("search", 18),
    search,
  );

  const listParams = new URLSearchParams();
  if (query !== null) {
    listParams.set("q", query);
  } else {
    listParams.set("path", path);
  }

  let content: (Node | null)[];
  if (found !== null) {
    content = [
      heading("Search", `${found.length} ${found.length === 1 ? "note" : "notes"}`),
      found.length === 0
        ? empty("No note contains all of these words.", h("a", { class: "button", href: "#/notes" }, "Clear search"))
        : noteList(found, selected, listParams),
    ];
  } else if (folder !== null) {
    const top = topChips(folder.path);
    content = [
      heading(folder.path, countOf(folder.path, folder.notes.length)),
      h("div", { class: "chips" }, top),
      folder.parent === null
        ? null
        : h("a", { class: "folder up", href: `#/notes?path=${encodeURIComponent(folder.parent)}` }, icon("back", 16), folder.parent),
      folder.folders.length === 0
        ? null
        : h(
            "ul",
            { class: "folders" },
            folder.folders.map((item) =>
              h(
                "li",
                {},
                h(
                  "a",
                  { class: "folder", href: `#/notes?path=${encodeURIComponent(item.path)}` },
                  icon("folder", 18),
                  item.name,
                  h("span", { class: "count" }, String(item.notes)),
                ),
              ),
            ),
          ),
      folder.notes.length === 0
        ? folder.folders.length === 0
          ? empty("This folder has no notes yet.")
          : null
        : noteList(folder.notes, selected, listParams),
    ];
  } else {
    content = [];
  }
  const newNote = h(
    "button",
    {
      type: "button",
      class: "button filled",
      onclick: () => {
        const dialog = newNoteDialog(ctx, noteFolder(folder?.path ?? HOME));
        document.body.appendChild(dialog);
        dialog.showModal();
        dialog.querySelector("input")?.focus();
      },
    },
    icon("plus", 16),
    "New note",
  );
  // A new folder goes inside the folder that shows, below notes/ only:
  // journal/ holds one note for each day.
  const newFolder =
    folder !== null && inNotes(folder.path)
      ? h(
          "button",
          {
            type: "button",
            class: "button",
            onclick: () => {
              const dialog = newFolderDialog(ctx, noteFolder(folder.path));
              document.body.appendChild(dialog);
              dialog.showModal();
              dialog.querySelector("input")?.focus();
            },
          },
          icon("folder", 16),
          "New folder",
        )
      : null;
  replace(ctx.shell.main, h("div", { class: "notes-tools" }, form, newFolder, newNote), content);
  ctx.shell.showDetail(note === null ? null : notePanel(ctx, note, listParams));
}
