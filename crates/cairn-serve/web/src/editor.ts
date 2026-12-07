// The markdown editor of a note or a template. It is CodeMirror 6, from
// web/vendor/. The build makes this file its own bundle, editor.js. The app
// loads the bundle only when a person edits a note or a template, so the
// app itself stays small.
//
// The editor knows two parts of the note format besides markdown. It shows
// the YAML front matter at the top as metadata and not as a heading. It
// shows the [[wikilinks]] as links. Its colors come from the CSS variables
// of the theme, so it follows the theme and the mode.

import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { HighlightStyle, indentOnInput, syntaxHighlighting } from "@codemirror/language";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { EditorSelection, EditorState, type ChangeSpec } from "@codemirror/state";
import { EditorView, drawSelection, dropCursor, keymap, placeholder } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import type { BlockContext, InlineContext, Line, MarkdownConfig } from "@lezer/markdown";

/** What the app gets back: the text, and the way to close the editor. */
export interface NoteEditor {
  text(): string;
  focus(): void;
  destroy(): void;
  /** Runs one of the formats of the toolbar on the selection. */
  format(kind: FormatKind): void;
}

export type FormatKind = "heading" | "bold" | "italic" | "list" | "task" | "link" | "wikilink";

export interface EditorOptions {
  /** The editor calls it on Ctrl+S or Cmd+S. */
  save: () => void;
  /** The editor calls it after each change of the text. */
  changed: () => void;
}

const LEFT_BRACKET = 91;
const RIGHT_BRACKET = 93;

/**
 * The YAML front matter. It starts with a `---` line on the first line and
 * ends at the next `---` or `...` line. Without this parser, markdown reads
 * the block as a heading.
 */
const frontMatter: MarkdownConfig = {
  defineNodes: [{ name: "FrontMatter", block: true, style: tags.meta }],
  parseBlock: [
    {
      name: "FrontMatter",
      before: "HorizontalRule",
      parse(cx: BlockContext, line: Line): boolean {
        if (cx.lineStart !== 0 || line.text.trimEnd() !== "---") {
          return false;
        }
        const start = cx.lineStart;
        while (cx.nextLine()) {
          const text = line.text.trimEnd();
          if (text === "---" || text === "...") {
            cx.nextLine();
            break;
          }
        }
        cx.addElement(cx.elt("FrontMatter", start, cx.prevLineEnd()));
        return true;
      },
    },
  ],
};

/** A wikilink, `[[target]]` or `[[target|text]]`, in one line. */
const wikiLinks: MarkdownConfig = {
  defineNodes: [{ name: "WikiLink", style: tags.link }],
  parseInline: [
    {
      name: "WikiLink",
      before: "Link",
      parse(cx: InlineContext, next: number, pos: number): number {
        if (next !== LEFT_BRACKET || cx.char(pos + 1) !== LEFT_BRACKET) {
          return -1;
        }
        for (let at = pos + 2; at + 1 < cx.end; at += 1) {
          if (cx.char(at) === RIGHT_BRACKET && cx.char(at + 1) === RIGHT_BRACKET) {
            return at + 2 > pos + 4 ? cx.addElement(cx.elt("WikiLink", pos, at + 2)) : -1;
          }
        }
        return -1;
      },
    },
  ],
};

/** The colors of the parts of markdown, from the variables of the theme. */
const highlight = HighlightStyle.define([
  { tag: tags.heading1, fontSize: "1.45em", fontWeight: "700" },
  { tag: tags.heading2, fontSize: "1.25em", fontWeight: "700" },
  { tag: tags.heading3, fontSize: "1.1em", fontWeight: "700" },
  { tag: [tags.heading4, tags.heading5, tags.heading6], fontWeight: "700" },
  { tag: tags.strong, fontWeight: "700" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: tags.strikethrough, textDecoration: "line-through" },
  { tag: [tags.link, tags.url], color: "var(--accent)" },
  { tag: tags.monospace, fontFamily: "var(--font-mono)", fontSize: "0.92em" },
  { tag: tags.quote, color: "var(--text-muted)", fontStyle: "italic" },
  { tag: [tags.processingInstruction, tags.contentSeparator, tags.labelName], color: "var(--text-muted)" },
  { tag: tags.meta, color: "var(--text-muted)", fontFamily: "var(--font-mono)", fontSize: "0.9em" },
]);

/** The look of the editor itself. The page sets its size. */
const look = EditorView.theme({
  "&": {
    height: "100%",
    color: "var(--text)",
    backgroundColor: "var(--field)",
    fontSize: "15px",
  },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": {
    fontFamily: "var(--font-sans)",
    lineHeight: "1.65",
    overflow: "auto",
  },
  ".cm-content": {
    maxWidth: "78ch",
    margin: "0 auto",
    padding: "24px 20px 40vh",
    caretColor: "var(--accent)",
  },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--accent)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": {
    backgroundColor: "var(--accent-soft) !important",
  },
  ".cm-selectionMatch": { backgroundColor: "var(--raised)" },
  ".cm-placeholder": { color: "var(--text-muted)" },
  ".cm-panels": { backgroundColor: "var(--pane-detail)", color: "var(--text)" },
  ".cm-panels-bottom": { borderTop: "1px solid var(--line)" },
  ".cm-search input, .cm-search button": { font: "inherit" },
  ".cm-textfield": {
    backgroundColor: "var(--field)",
    color: "var(--text)",
    border: "1px solid var(--line)",
    borderRadius: "var(--radius-s)",
  },
  ".cm-button": {
    backgroundImage: "none",
    backgroundColor: "var(--raised)",
    color: "var(--text)",
    border: "1px solid var(--line)",
    borderRadius: "var(--radius-s)",
  },
});

/** Puts a mark on both sides of each selection, or takes it off. */
function wrap(view: EditorView, mark: string, empty: string): void {
  view.dispatch(
    view.state.changeByRange((range) => {
      const text = view.state.sliceDoc(range.from, range.to);
      const before = view.state.sliceDoc(range.from - mark.length, range.from);
      const after = view.state.sliceDoc(range.to, range.to + mark.length);
      if (before === mark && after === mark) {
        return {
          changes: [
            { from: range.from - mark.length, to: range.from },
            { from: range.to, to: range.to + mark.length },
          ],
          range: EditorSelection.range(range.from - mark.length, range.to - mark.length),
        };
      }
      const inner = text === "" ? empty : text;
      return {
        changes: { from: range.from, to: range.to, insert: `${mark}${inner}${mark}` },
        range: EditorSelection.range(range.from + mark.length, range.from + mark.length + inner.length),
      };
    }),
  );
}

/** Puts a prefix at the start of each line of the selection, or takes it off. */
function prefix(view: EditorView, mark: string): void {
  const state = view.state;
  const changes: ChangeSpec[] = [];
  const seen = new Set<number>();
  for (const range of state.selection.ranges) {
    for (let at = range.from; at <= range.to; ) {
      const line = state.doc.lineAt(at);
      if (!seen.has(line.number)) {
        seen.add(line.number);
        if (line.text.startsWith(mark)) {
          changes.push({ from: line.from, to: line.from + mark.length });
        } else {
          // A heading or a list mark already there gives its place to the new one.
          const old = /^(#{1,6} |[-*+] \[[ xX]\] |[-*+] )/.exec(line.text)?.[0] ?? "";
          changes.push({ from: line.from, to: line.from + old.length, insert: mark });
        }
      }
      at = line.to + 1;
    }
  }
  view.dispatch({ changes });
}

/** Turns the selection into a link: `[text](url)` or `[[note]]`. */
function link(view: EditorView, wiki: boolean): void {
  view.dispatch(
    view.state.changeByRange((range) => {
      const text = view.state.sliceDoc(range.from, range.to);
      if (wiki) {
        const inner = text === "" ? "Note title" : text;
        return {
          changes: { from: range.from, to: range.to, insert: `[[${inner}]]` },
          range: EditorSelection.range(range.from + 2, range.from + 2 + inner.length),
        };
      }
      const shown = text === "" ? "text" : text;
      const start = range.from + shown.length + 3;
      return {
        changes: { from: range.from, to: range.to, insert: `[${shown}](https://)` },
        range: EditorSelection.range(start, start + "https://".length),
      };
    }),
  );
}

/** Makes the editor of a note in `parent`, with the text of the file. */
export function createEditor(parent: HTMLElement, text: string, options: EditorOptions): NoteEditor {
  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc: text,
      extensions: [
        history(),
        drawSelection(),
        dropCursor(),
        indentOnInput(),
        EditorView.lineWrapping,
        // A pasted URL over selected text makes a link of the text.
        markdown({ base: markdownLanguage, extensions: [frontMatter, wikiLinks], pasteURLAsLink: true }),
        syntaxHighlighting(highlight),
        highlightSelectionMatches(),
        search({ top: false }),
        placeholder("Write the note…"),
        keymap.of([
          {
            key: "Mod-s",
            preventDefault: true,
            run: () => {
              options.save();
              return true;
            },
          },
          { key: "Mod-b", run: (target) => (wrap(target, "**", "bold"), true) },
          { key: "Mod-i", run: (target) => (wrap(target, "*", "italic"), true) },
          { key: "Mod-k", run: (target) => (link(target, false), true) },
          ...defaultKeymap,
          ...historyKeymap,
          ...searchKeymap,
          indentWithTab,
        ]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            options.changed();
          }
        }),
        EditorView.contentAttributes.of({ "aria-label": "Text of the note", spellcheck: "true" }),
        look,
      ],
    }),
  });
  return {
    text: () => view.state.doc.toString(),
    focus: () => view.focus(),
    destroy: () => view.destroy(),
    format: (kind) => {
      switch (kind) {
        case "heading":
          prefix(view, "## ");
          break;
        case "bold":
          wrap(view, "**", "bold");
          break;
        case "italic":
          wrap(view, "*", "italic");
          break;
        case "list":
          prefix(view, "- ");
          break;
        case "task":
          prefix(view, "- [ ] ");
          break;
        case "link":
          link(view, false);
          break;
        case "wikilink":
          link(view, true);
          break;
      }
      view.focus();
    },
  };
}
