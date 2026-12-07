// The notes: the folders, the notes of a folder or of a search, and the
// note that is selected, with its links, its backlinks, its projects, and
// its tasks. The editor page is in note-editor.ts, and the templates are in
// templates.ts.
//
// The server reads the notes: it sends the lines of a note as parts, with
// each wikilink as a link, and it says which folders hold notes and where a
// new note can go. This module only gives each part its look.

import { run } from "../actions";
import {
  createFolder,
  createNote,
  deleteNote,
  getFolder,
  getNote,
  getTemplateFiles,
  previewNote,
  saveNote,
  searchNotes,
  type BodyPart,
  type Folder,
  type NoteDetail,
  type NoteSummary,
} from "../api";
import { field, formDialog, openSheet } from "../dialogs";
import { button, empty, h, icon, replace } from "../dom";
import { type Context, group, heading, taskList } from "./common";
import { fileActions, openEditor } from "./note-editor";
import { TEMPLATES_PARAM, TEMPLATE_PARAM, templatesHref, templatesView } from "./templates";

/** The mark of a code block in markdown, at the start of its first and its last line. */
const FENCE = "```";

/** Returns the count of a folder, such as `3 notes`, or `3 journals` in a folder of journal notes. */
function countOf(folder: Folder): string {
  const count = folder.notes.length;
  return `${count} ${folder.journal ? "journal" : "note"}${count === 1 ? "" : "s"}`;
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

function folderHref(path: string): string {
  return `#/notes?path=${encodeURIComponent(path)}`;
}

/** The look of one part of a line: text, a link to a note, or a broken link. */
function bodyPart(part: BodyPart, params: URLSearchParams): Node {
  if (part.kind === "link" && part.path !== null) {
    return h("a", { class: "wikilink", href: noteHref(part.path, params) }, part.text);
  }
  if (part.kind === "broken") {
    return h("span", { class: "wikilink broken", title: "No note has this name" }, part.text);
  }
  return document.createTextNode(part.text);
}

/**
 * The text of a note, line by line, from the parts that the server sends.
 * A heading line gets the look of a heading, and a code block the look of
 * code.
 */
function noteBody(lines: BodyPart[][], params: URLSearchParams): HTMLElement {
  let fenced = false;
  return h(
    "div",
    { class: "note-body" },
    lines.map((parts) => {
      const text = parts.map((part) => part.text).join("");
      if (text.trimStart().startsWith(FENCE)) {
        fenced = !fenced;
        return h("div", { class: "note-line code" }, text);
      }
      if (fenced) {
        return h("div", { class: "note-line code" }, text);
      }
      const level = /^(#{1,6})\s/.exec(text)?.[1]?.length;
      return h(
        "div",
        { class: level === undefined ? "note-line" : `note-line heading h${level}` },
        parts.length === 0 ? " " : parts.map((part) => bodyPart(part, params)),
      );
    }),
  );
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
          h("span", { class: "line" }, note.label),
          h("span", { class: "row-meta mono" }, note.journal ?? note.id),
        ),
      ),
    ),
  );
}

/** The details of a note: its actions, its text, and the things that belong to it. */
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
  const edit = (): void =>
    void openEditor(ctx, {
      kind: "note",
      title: note.title,
      path: note.path,
      text: note.text,
      save: async (text) => {
        await saveNote(note.path, note.text, text);
      },
      preview: async (text) => noteBody((await previewNote(text)).lines, params),
    });
  const remove = (): Promise<void> =>
    run(
      ctx,
      () => deleteNote(note.path, note.text),
      () => `Deleted ${note.path}`,
      {
        then: () => {
          ctx.shell.showDetail(null);
          const folder = folderHref(folderOf(note.path));
          if (window.location.hash === folder) {
            ctx.refresh();
          } else {
            window.location.hash = folder;
          }
        },
      },
    );
  const body = noteBody(note.lines, params);
  body.title = "Double-click to edit";
  body.addEventListener("dblclick", (event) => {
    // A double click on a link follows the link, not the editor.
    if (!(event.target instanceof Element) || event.target.closest("a") === null) {
      edit();
    }
  });
  return h(
    "article",
    { class: "note-panel" },
    h("div", { class: "panel-head" }, h("h2", { class: "note-title" }, note.title), h("p", { class: "muted mono path" }, note.path)),
    fileActions("note", edit, `Delete ${note.path}? This can't be undone.`, remove),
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
}

function textField(name: string, value = ""): HTMLInputElement {
  return h("input", { type: "text", class: "field", name, value, autocomplete: "off" });
}

/**
 * The form of a new folder, inside the folder that the view shows.
 * `parent` is the folder as the server takes it for a new folder, and
 * `shown` is its vault path, for the help text.
 */
function newFolderDialog(ctx: Context, parent: string, shown: string): HTMLDialogElement {
  const name = textField("name");
  name.required = true;
  return formDialog({
    title: "New folder",
    fields: [field("Name", name, `Inside ${shown}/. Use / to make folders inside it, such as projects/kitchen.`)],
    submitLabel: "Create",
    submit: async () => {
      const text = name.value.trim().replace(/^\/+|\/+$/g, "");
      if (text === "") {
        throw new Error("Enter a name for the folder.");
      }
      const created = await createFolder(parent === "" ? text : `${parent}/${text}`);
      ctx.notify(`Created ${created.path}`);
      window.location.hash = folderHref(created.path);
    },
  });
}

/** The form of a new note: its title, its folder, and an optional template. */
function newNoteDialog(ctx: Context, folder: string): HTMLDialogElement {
  const title = textField("title");
  title.required = true;
  const place = textField("folder", folder);
  const template = h("select", { class: "field", name: "template" }, h("option", { value: "" }, "No template"));
  void getTemplateFiles()
    .then((files) => {
      for (const file of files) {
        template.appendChild(h("option", { value: file.name }, file.name));
      }
    })
    .catch(() => {
      // Without the list, a note starts without a template.
    });
  return formDialog({
    title: "New note",
    fields: [
      field("Title", title),
      field("Folder", place, "A folder of the notes, such as projects/kitchen. Leave it empty for the top folder."),
      field("Template", template),
    ],
    submitLabel: "Create",
    submit: async () => {
      const note = await createNote({
        title: title.value.trim(),
        folder: place.value.trim(),
        template: template.value,
      });
      ctx.notify(`Created ${note.path}`);
      window.location.hash = `#/notes?note=${encodeURIComponent(note.path)}`;
    },
  });
}

/**
 * The chips at the top of the notes: the folders at the top that hold
 * notes, as the server names them, and the templates. `shown` is the folder
 * that shows, or `null` for the templates.
 */
function topChips(roots: string[], shown: string | null): HTMLElement[] {
  return [
    ...roots.map((name) => h("a", { class: `filter${shown === name ? " on" : ""}`, href: folderHref(name) }, name)),
    h("a", { class: `filter${shown === null ? " on" : ""}`, href: templatesHref() }, "templates"),
  ];
}

export async function notesView(ctx: Context): Promise<void> {
  const params = ctx.route.params;
  if (params.has(TEMPLATES_PARAM)) {
    // The first folder of the notes names the folders at the top.
    const chips = getFolder().then((home) => topChips(home.roots, null));
    await templatesView(ctx, params.get(TEMPLATE_PARAM), chips);
    return;
  }
  const query = params.get("q");
  const selected = params.get("note");
  // Without a folder in the address, the view shows the folder of the
  // selected note, or else the first folder of the notes.
  const path = params.get("path") ?? (selected === null ? undefined : folderOf(selected));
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
      onsubmit: (event: SubmitEvent) => {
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
  } else if (folder !== null) {
    listParams.set("path", folder.path);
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
    content = [
      heading(folder.path, countOf(folder)),
      h("div", { class: "chips" }, topChips(folder.roots, folder.path)),
      folder.parent === null
        ? null
        : h("a", { class: "folder up", href: folderHref(folder.parent) }, icon("back", 16), folder.parent),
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
                  { class: "folder", href: folderHref(item.path) },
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
  // A new note or a new folder goes where the server says that the folder
  // of the view takes one. Elsewhere, a new note goes to the top folder.
  const newIn = folder?.new_in ?? null;
  const newNote = button("New note", {
    class: "button filled",
    icon: "plus",
    press: () => openSheet(newNoteDialog(ctx, newIn ?? "")),
  });
  const newFolder =
    folder !== null && newIn !== null
      ? button("New folder", {
          icon: "folder",
          press: () => openSheet(newFolderDialog(ctx, newIn, folder.path)),
        })
      : null;
  replace(ctx.shell.main, h("div", { class: "notes-tools" }, form, newFolder, newNote), content);
  ctx.shell.showDetail(note === null ? null : notePanel(ctx, note, listParams));
}
