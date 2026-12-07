// The frame of the app: the top bar, the navigation, the list pane, and the
// details pane. The layout is the same in every theme. On a narrow screen,
// a bar at the bottom replaces the navigation, and the details open as a
// sheet over the list.

import type { Project, Status } from "./api";
import { h, icon, replace, type IconName } from "./dom";
import * as look from "./theme";

/** A place in the app, from the part of the address after `#`. */
export interface Route {
  /** The view, such as `next` or `agenda`. */
  view: string;
  /** The parts of the path after the view, such as the name of a project. */
  rest: string[];
  params: URLSearchParams;
}

export function parseRoute(hash: string): Route {
  const text = hash.replace(/^#\/?/, "");
  const at = text.indexOf("?");
  const path = at === -1 ? text : text.slice(0, at);
  const query = at === -1 ? "" : text.slice(at + 1);
  const parts = path
    .split("/")
    .filter((part) => part !== "")
    .map((part) => decodeURIComponent(part));
  return {
    view: parts[0] ?? DEFAULT_VIEW,
    rest: parts.slice(1),
    params: new URLSearchParams(query),
  };
}

export const DEFAULT_VIEW = "next";

export interface ViewEntry {
  name: string;
  label: string;
  icon: IconName;
}

/** The six views, in the order of the terminal. The keys 1 to 6 open them. */
export const VIEWS: readonly ViewEntry[] = [
  { name: "inbox", label: "Inbox", icon: "inbox" },
  { name: "next", label: "Next", icon: "next" },
  { name: "agenda", label: "Agenda", icon: "agenda" },
  { name: "projects", label: "Projects", icon: "projects" },
  { name: "notes", label: "Notes", icon: "notes" },
  { name: "review", label: "Review", icon: "review" },
];

/** The views of the bar at the bottom of a narrow screen. The others are under More. */
const TAB_VIEWS = ["inbox", "next", "agenda", "projects"];

export class Shell {
  /** The pane of the view. */
  readonly main: HTMLElement;
  private readonly detail: HTMLElement;
  private readonly detailBody: HTMLElement;
  private readonly frame: HTMLElement;
  private readonly navLinks = new Map<string, HTMLElement[]>();
  private readonly counts = new Map<string, HTMLElement>();
  private readonly projectList: HTMLElement;
  private readonly contextList: HTMLElement;
  private readonly more: HTMLDialogElement;

  constructor(root: HTMLElement, status: Status) {
    this.main = h("section", { class: "pane list-pane", "aria-label": "View" });
    this.detailBody = h("div", { class: "detail-body" });
    this.detail = h(
      "aside",
      { class: "pane detail-pane", "aria-label": "Details" },
      h(
        "button",
        { type: "button", class: "icon-button sheet-close", "aria-label": "Close details", onclick: () => this.showDetail(null) },
        icon("close"),
      ),
      this.detailBody,
    );
    this.projectList = h("div", { class: "nav-group" });
    this.contextList = h("div", { class: "nav-group" });
    this.more = this.moreDialog();

    const rail = h(
      "nav",
      { class: "rail", "aria-label": "Views" },
      VIEWS.map((view) => this.navLink(view, "rail-link")),
      this.projectList,
      this.contextList,
      h("div", { class: "rail-footer" }, lookChoosers()),
    );
    const tabs = h(
      "nav",
      { class: "tabbar", "aria-label": "Views" },
      VIEWS.filter((view) => TAB_VIEWS.includes(view.name)).map((view) => this.navLink(view, "tab")),
      h(
        "button",
        { type: "button", class: "tab", onclick: () => this.more.showModal() },
        icon("more", 22),
        h("span", { class: "tab-label" }, "More"),
      ),
    );
    const top = h(
      "header",
      { class: "topbar" },
      h(
        "a",
        { class: "brand", href: `#/${DEFAULT_VIEW}` },
        icon("cairn", 26),
        h("span", { class: "brand-text" }, h("strong", {}, "Cairn"), h("span", { class: "muted mono" }, status.vault)),
      ),
    );
    this.frame = h(
      "div",
      { class: "frame" },
      top,
      rail,
      h("main", { class: "content" }, this.main, this.detail),
      tabs,
      this.more,
    );
    replace(root, this.frame);
  }

  /** A link to a view, in the rail or in the bar at the bottom. */
  private navLink(view: ViewEntry, kind: "rail-link" | "tab"): HTMLElement {
    const count = h("span", { class: "count" });
    const link = h(
      "a",
      { class: kind, href: `#/${view.name}` },
      icon(view.icon, kind === "tab" ? 22 : 18),
      h("span", { class: `${kind}-label` }, view.label),
      kind === "rail-link" ? count : null,
    );
    if (kind === "rail-link") {
      this.counts.set(view.name, count);
    }
    const links = this.navLinks.get(view.name) ?? [];
    links.push(link);
    this.navLinks.set(view.name, links);
    return link;
  }

  /** The menu of the views that the bar at the bottom has no room for. */
  private moreDialog(): HTMLDialogElement {
    const close = (): void => this.more.close();
    const dialog = h(
      "dialog",
      { class: "sheet more", "aria-label": "More" },
      h(
        "nav",
        { class: "more-links" },
        VIEWS.filter((view) => !TAB_VIEWS.includes(view.name)).map((view) =>
          h("a", { class: "more-link", href: `#/${view.name}`, onclick: close }, icon(view.icon), view.label),
        ),
        h("a", { class: "more-link", href: "#/done", onclick: close }, icon("check"), "Archive"),
      ),
      lookChoosers(),
      h("button", { type: "button", class: "button", onclick: close }, "Close"),
    );
    // A press outside the sheet closes it.
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) {
        close();
      }
    });
    return dialog;
  }

  /** Marks the view that shows. */
  setActive(view: string): void {
    for (const [name, links] of this.navLinks) {
      for (const link of links) {
        if (name === view) {
          link.setAttribute("aria-current", "page");
        } else {
          link.removeAttribute("aria-current");
        }
      }
    }
  }

  /** Shows the number of items of a view beside its name. */
  setCount(view: string, count: number | null): void {
    const element = this.counts.get(view);
    if (element !== undefined) {
      element.textContent = count === null ? "" : String(count);
    }
  }

  /** Shows the projects and the contexts in the rail. */
  setGroups(projects: Project[], contexts: [string, number][]): void {
    replace(
      this.projectList,
      projects.length === 0 ? null : h("h3", { class: "nav-title" }, "Projects"),
      projects.map((project) =>
        h(
          "a",
          { class: "nav-item project", href: `#/projects/${encodeURIComponent(project.name)}` },
          `+${project.name}`,
          h("span", { class: "count" }, String(project.open)),
        ),
      ),
    );
    replace(
      this.contextList,
      contexts.length === 0 ? null : h("h3", { class: "nav-title" }, "Contexts"),
      contexts.map(([name, count]) =>
        h(
          "a",
          { class: "nav-item context", href: `#/next?context=${encodeURIComponent(name)}` },
          `@${name}`,
          h("span", { class: "count" }, String(count)),
        ),
      ),
    );
  }

  /** Shows content in the details pane, or empties it with `null`. */
  showDetail(content: Node | null): void {
    replace(this.detailBody, content);
    this.frame.classList.toggle("has-detail", content !== null);
  }
}

/** The choices of the theme and the mode of this browser. */
function lookChoosers(): HTMLElement {
  const themeSelect = h(
    "select",
    { "aria-label": "Theme" },
    look.THEMES.map((item) => h("option", { value: item.name, selected: item.name === look.theme() }, item.label)),
  );
  themeSelect.addEventListener("change", () => {
    look.chooseTheme(themeSelect.value as look.ThemeName);
    syncChoosers();
  });
  const modeSelect = h(
    "select",
    { "aria-label": "Colors" },
    look.MODES.map((item) => h("option", { value: item.name, selected: item.name === look.mode() }, item.label)),
  );
  modeSelect.addEventListener("change", () => {
    look.chooseMode(modeSelect.value as look.Mode);
    syncChoosers();
  });
  return h(
    "div",
    { class: "look" },
    h("label", { class: "look-field" }, h("span", { class: "label" }, "Theme"), themeSelect),
    h("label", { class: "look-field" }, h("span", { class: "label" }, "Colors"), modeSelect),
  );
}

/** Shows the same choice in every chooser, the rail and the More sheet. */
function syncChoosers(): void {
  for (const select of document.querySelectorAll<HTMLSelectElement>(".look select")) {
    select.value = select.getAttribute("aria-label") === "Theme" ? look.theme() : look.mode();
  }
}
