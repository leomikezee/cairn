// The notes: the folders, the notes of a folder or of a search, and the
// note that is selected, with its links, its backlinks, its projects, and
// its tasks.
//
// The text of a note shows as it is in the file, with each wikilink as a
// link. The server resolves the wikilinks, so this module only finds them
// in the text.

import {
  createNote,
  getFolder,
  getNote,
  getTemplates,
  searchNotes,
  type NoteDetail,
  type NoteSummary,
} from "../api";
import { busy, empty, errorText, h, icon, replace } from "../dom";
import { type Context, group, heading, taskList } from "./common";

/** The folder of the notes, where the view starts. */
const HOME = "notes";
/** The other folder at the top. */
const JOURNAL = "journal";

/** A wikilink in a text: `[[target]]`, `[[target|shown text]]`, or `[[target#heading]]`. */
const WIKILINK = /\[\[([^[\]]+)\]\]/g;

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
  return h(
    "article",
    { class: "note-panel" },
    h("div", { class: "panel-head" }, h("h2", { class: "note-title" }, note.title), h("p", { class: "muted mono path" }, note.path)),
    h(
      "div",
      { class: "chips" },
      h("span", { class: "chip plain mono" }, `id ${note.id}`),
      note.kind === null ? null : h("span", { class: "chip plain" }, note.kind),
      note.tags.map((tag) => h("span", { class: "chip tag" }, `#${tag}`)),
      note.projects.map((name) => h("a", { class: "chip project", href: `#/projects/${encodeURIComponent(name)}` }, `+${name}`)),
    ),
    noteBody(note, params),
    summaries("Links", linked),
    broken.length === 0 ? null : group("Broken links", h("p", { class: "muted" }, broken.join(", "))),
    summaries("Backlinks", note.backlinks),
    note.tasks.length === 0 ? null : group("Tasks", taskList(ctx, note.tasks)),
  );
}

/** Returns the folder of a new note, below `notes/`, for a folder of the view. */
function noteFolder(path: string): string {
  if (path === HOME) {
    return "";
  }
  return path.startsWith(`${HOME}/`) ? path.slice(HOME.length + 1) : "";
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

export async function notesView(ctx: Context): Promise<void> {
  const params = ctx.route.params;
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
    const top = [HOME, JOURNAL].map((name) =>
      h("a", { class: `filter${folder.path === name ? " on" : ""}`, href: `#/notes?path=${name}` }, name),
    );
    content = [
      heading(folder.path, `${folder.notes.length} ${folder.notes.length === 1 ? "note" : "notes"}`),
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
  replace(ctx.shell.main, h("div", { class: "notes-tools" }, form, newNote), content);
  ctx.shell.showDetail(note === null ? null : notePanel(ctx, note, listParams));
}
