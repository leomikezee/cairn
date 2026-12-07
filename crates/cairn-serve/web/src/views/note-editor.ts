// The editor page of a file of the vault: a note or a template. The page
// takes the whole content area, with a toolbar, the markdown editor, and a
// preview beside it on request. The editor itself is in ../editor.ts, its
// own bundle, which loads when a person first edits a file.

import { ApiError } from "../api";
import { confirmDelete } from "../dialogs";
import { busy, button, errorText, h, icon, replace, type IconName } from "../dom";
import type * as EditorModule from "../editor";
import type { FormatKind } from "../editor";
import type { Context } from "./common";

/** The address of the bundle of the editor. The `import` takes it from a constant, so esbuild leaves the import to the browser. */
const EDITOR_URL = "/editor.js";

/** How long the preview waits after a key before it draws the text again, in milliseconds. */
const PREVIEW_DELAY_MS = 250;

/** The answer of the server to a save of a file that changed since the app read it. */
const CONFLICT = 409;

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

/** A file that the editor page edits: a note or a template. */
export interface EditedFile {
  /** The word for the file in the messages. */
  kind: "note" | "template";
  title: string;
  path: string;
  /** The text of the file when the app read it. */
  text: string;
  /** Saves the text. The server refuses it if the file changed meanwhile. */
  save: (text: string) => Promise<void>;
  /** Draws the text as the app shows it, with the help of the server, or `null` for no preview. */
  preview: ((text: string) => Promise<Node>) | null;
  /** A line of help under the toolbar. */
  hint?: Node;
}

/**
 * The actions of a note or a template in its details: Edit, and Delete.
 * The question before the delete takes the place of the buttons.
 */
export function fileActions(
  kind: EditedFile["kind"],
  edit: () => void,
  question: string,
  remove: () => Promise<unknown>,
): HTMLElement {
  const bar = h("div", { class: "actions" });
  const buttons = (): HTMLElement[] => [
    button("Edit", { icon: "edit", press: edit }),
    button(null, {
      class: "icon-button danger",
      icon: "trash",
      iconSize: 18,
      name: `Delete ${kind}`,
      press: () => replace(bar, confirmDelete(`Delete ${kind}`, question, remove, () => replace(bar, buttons()))),
    }),
  ];
  replace(bar, buttons());
  return bar;
}

/**
 * Opens the markdown editor of a file in the whole content area. The save
 * sends the text that the app read, so the server refuses the save if the
 * file changed in the meantime. The text in the editor then stays.
 */
export async function openEditor(ctx: Context, file: EditedFile): Promise<void> {
  ctx.shell.showDetail(null);
  const host = h("div", { class: "editor-host" });
  const preview = h("div", { class: "editor-preview note-body", "aria-label": "Preview", hidden: true });
  const problem = h("p", { class: "error", role: "alert" });
  const save = button("Save", { class: "button filled" });
  const cancel = button("Cancel", { class: "button text" });
  const previewButton = button(null, { class: "icon-button", icon: "preview", iconSize: 18, name: "Preview" });
  previewButton.setAttribute("aria-pressed", "false");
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
  /** The number of the latest preview. An older one that ends late draws nothing. */
  let previewing = 0;
  const drawPreview = async (): Promise<void> => {
    if (file.preview === null) {
      return;
    }
    previewing += 1;
    const mine = previewing;
    try {
      const content = await file.preview(editor.text());
      if (mine === previewing) {
        replace(preview, content);
      }
    } catch (error) {
      // The last preview stays. A preview that has shown nothing yet says why.
      if (mine === previewing && preview.childElementCount === 0) {
        replace(preview, h("p", { class: "muted" }, errorText(error)));
      }
    }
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
          error instanceof ApiError && error.status === CONFLICT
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
        previewTimer = window.setTimeout(() => void drawPreview(), PREVIEW_DELAY_MS);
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
          // The editor keeps its selection while a person presses the button.
          onmousedown: (event: MouseEvent) => event.preventDefault(),
          onclick: () => editor.format(item.kind),
        },
        icon(item.icon, 18),
      ),
    ),
  );
  previewButton.addEventListener("click", () => {
    // `hidden` can also be "until-found" in the DOM types. The preview uses only true and false.
    const on = preview.hidden === true;
    preview.hidden = !on;
    previewButton.setAttribute("aria-pressed", String(on));
    page.classList.toggle("with-preview", on);
    if (on) {
      void drawPreview();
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
