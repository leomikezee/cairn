// The frame of the app: the top bar, the navigation, the list pane, and the
// details pane. The layout is the same in every theme. On a narrow screen,
// a bar at the bottom replaces the navigation, and the details open as a
// sheet over the list.

import type { OpenList, Project, Status } from "./api";
import { addDays, shortDate, weekStart } from "./dates";
import { busy, h, icon, replace, type IconName } from "./dom";
import { syntaxHint } from "./tasks";

/** What the frame needs from the app. */
export interface ShellOptions {
  /** The date of the server, for the date buttons of the capture sheet. */
  today: string;
  /** Adds a task. Returns the error, or `null` when the task is in the list. */
  capture: (text: string, list: OpenList) => Promise<string | null>;
  /** The chip of the timer for the top bar. */
  timerChip: HTMLElement;
  /** The bar of the timer above the tabs of a phone. */
  timerStrip: HTMLElement;
}

/** How long a message stays, in milliseconds. */
const MESSAGE_TIME = 3500;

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
  private readonly captureSheet: HTMLDialogElement;
  private readonly toasts: HTMLElement;
  private readonly options: ShellOptions;
  /** The mark that says whether the live updates reach this browser. */
  private readonly live = h("span", { class: "live", title: "Live updates" });

  constructor(root: HTMLElement, status: Status, options: ShellOptions) {
    this.options = options;
    this.toasts = h("div", { class: "toasts", role: "status", "aria-live": "polite" });
    this.captureSheet = this.captureDialog();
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
      h(
        "div",
        { class: "rail-footer" },
        this.navLink({ name: "done", label: "Archive", icon: "check" }, "rail-link", false),
        this.navLink({ name: "settings", label: "Settings", icon: "settings" }, "rail-link", false),
      ),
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
        h("img", { class: "brand-mark", src: "/icons/icon-128.png", width: 32, height: 32, alt: "" }),
        h("span", { class: "brand-text" }, h("strong", {}, "Cairn"), h("span", { class: "muted mono" }, status.vault)),
      ),
      this.captureBar(),
      h("div", { class: "topbar-end" }, options.timerChip, this.live),
    );
    const fab = h(
      "button",
      { type: "button", class: "fab", "aria-label": "Capture a task", onclick: () => this.openCapture() },
      icon("plus", 26),
    );
    this.frame = h(
      "div",
      { class: "frame" },
      top,
      rail,
      h("main", { class: "content" }, this.main, this.detail),
      options.timerStrip,
      tabs,
      fab,
      this.more,
      this.captureSheet,
      this.toasts,
    );
    replace(root, this.frame);
  }

  /** A link to a view, in the rail or in the bar at the bottom. */
  private navLink(view: ViewEntry, kind: "rail-link" | "tab", counted = true): HTMLElement {
    const count = h("span", { class: "count" });
    const link = h(
      "a",
      { class: kind, href: `#/${view.name}` },
      icon(view.icon, kind === "tab" ? 22 : 18),
      h("span", { class: `${kind}-label` }, view.label),
      kind === "rail-link" && counted ? count : null,
    );
    if (kind === "rail-link" && counted) {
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
        h("a", { class: "more-link", href: "#/settings", onclick: close }, icon("settings"), "Settings"),
      ),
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

  /** True while the details pane shows something. */
  hasDetail(): boolean {
    return this.frame.classList.contains("has-detail");
  }

  /** Shows content in the details pane, or empties it with `null`. */
  showDetail(content: Node | null): void {
    const opening = content !== null && !this.hasDetail();
    replace(this.detailBody, content);
    this.frame.classList.toggle("has-detail", content !== null);
    if (content === null) {
      for (const row of this.main.querySelectorAll(".row.selected")) {
        row.classList.remove("selected");
        row.querySelector(".row-main")?.setAttribute("aria-pressed", "false");
      }
    }
    // Where the details cover the list as a sheet, the focus goes into the
    // sheet, so a keyboard or a screen reader starts there.
    if (opening && window.matchMedia("(max-width: 1100px)").matches) {
      this.detail.querySelector<HTMLElement>(".sheet-close")?.focus();
    }
  }

  /**
   * Shows whether the live updates reach this browser. Without them, the
   * views still work, but a change from another device shows only after a
   * reload.
   */
  setLive(online: boolean): void {
    this.live.className = `live${online ? " on" : " off"}`;
    replace(this.live, online ? "Live" : "Reconnecting…");
    this.live.title = online
      ? "Changes from other devices show here at once."
      : "Lost the live connection to cairn serve. Trying again; changes from other devices show once it is back.";
  }

  /** Shows a short message, or an error, for a few seconds, with an optional action such as Undo. */
  notify(message: string, error = false, action: { label: string; run: () => void } | null = null): void {
    const toast = h(
      "div",
      { class: `toast${error ? " error" : ""}`, role: error ? "alert" : null },
      h("span", {}, message),
      action === null
        ? null
        : h(
            "button",
            {
              type: "button",
              class: "toast-action",
              onclick: () => {
                toast.remove();
                action.run();
              },
            },
            action.label,
          ),
    );
    this.toasts.appendChild(toast);
    // A message with an action stays longer, so there is time to press it.
    const time = error || action !== null ? MESSAGE_TIME * 2 : MESSAGE_TIME;
    window.setTimeout(() => toast.remove(), time);
  }

  /** Opens the capture: the field of the top bar, or the sheet on a narrow screen. */
  openCapture(): void {
    const field = this.frame.querySelector<HTMLInputElement>(".capture-bar input");
    if (field !== null && field.offsetParent !== null) {
      field.focus();
      return;
    }
    this.captureSheet.showModal();
    this.captureSheet.querySelector<HTMLInputElement>("input")?.focus();
  }

  /** The capture field of the top bar. Enter adds the task to the inbox. */
  private captureBar(): HTMLElement {
    const input = h("input", {
      type: "text",
      name: "task",
      placeholder: `Capture to inbox, e.g. Call Bob +kitchen @phone due:${addDays(this.options.today, 1)}`,
      "aria-label": "Capture a task to the inbox",
      autocomplete: "off",
    });
    const form: HTMLFormElement = h(
      "form",
      {
        class: "capture-bar",
        onsubmit: (event: Event) => {
          event.preventDefault();
          const text = input.value.trim();
          if (text === "") {
            return;
          }
          void busy(form, async () => {
            const error = await this.options.capture(text, "inbox");
            if (error === null) {
              input.value = "";
            } else {
              this.notify(error, true);
            }
          });
        },
      },
      icon("plus", 18),
      input,
      h("kbd", { class: "key", title: "Press a to capture" }, "a"),
    );
    return form;
  }

  /** The capture sheet of a narrow screen, with buttons for the due date and the list. */
  private captureDialog(): HTMLDialogElement {
    const today = this.options.today;
    const input = h("input", {
      type: "text",
      name: "task",
      class: "field",
      placeholder: "Call Bob about the tiles +kitchen @phone",
      autocomplete: "off",
    });
    const problem = h("p", { class: "error", role: "alert" });
    let list: OpenList = "inbox";
    const listButtons = (["inbox", "todo"] as const).map((name) =>
      h(
        "button",
        {
          type: "button",
          class: `segment${name === list ? " on" : ""}`,
          "aria-pressed": String(name === list),
          onclick: () => {
            list = name;
            for (const button of listButtons) {
              const on = button.textContent === (name === "inbox" ? "Inbox" : "Todo");
              button.classList.toggle("on", on);
              button.setAttribute("aria-pressed", String(on));
            }
          },
        },
        name === "inbox" ? "Inbox" : "Todo",
      ),
    );
    // A due date as the format writes it. The buttons only write the date
    // into the text, so the person sees the whole line before adding it.
    const nextMonday = addDays(weekStart(today), 7);
    const dates: [string, string][] = [
      ["Today", today],
      ["Tomorrow", addDays(today, 1)],
      [shortDate(nextMonday), nextMonday],
    ];
    const dateButtons = dates.map(([label, date]) =>
      h(
        "button",
        {
          type: "button",
          class: "filter",
          onclick: () => {
            const text = input.value.replace(/\s*\bdue:\S*/g, "").trimEnd();
            input.value = `${text}${text === "" ? "" : " "}due:${date}`;
            input.focus();
          },
        },
        label,
      ),
    );
    const close = (): void => dialog.close();
    const dialog: HTMLDialogElement = h(
      "dialog",
      { class: "sheet capture-sheet", "aria-label": "Capture" },
      h(
        "form",
        {
          class: "capture-form",
          onsubmit: (event: Event) => {
            event.preventDefault();
            const form = event.currentTarget as HTMLFormElement;
            const text = input.value.trim();
            if (text === "") {
              return;
            }
            void busy(form, async () => {
              const error = await this.options.capture(text, list);
              if (error === null) {
                input.value = "";
                replace(problem);
                close();
              } else {
                // A message under the open sheet would be hidden, so the error shows in the sheet.
                replace(problem, error);
              }
            });
          },
        },
        h("h2", {}, "Capture"),
        h("label", { class: "stack-field" }, h("span", { class: "label" }, "Task"), input),
        syntaxHint(today),
        problem,
        h("p", { class: "label", id: "capture-due" }, "Due"),
        h("div", { class: "chips", role: "group", "aria-labelledby": "capture-due" }, dateButtons),
        h(
          "div",
          { class: "button-row" },
          h("div", { class: "segmented", role: "group", "aria-label": "Add to" }, listButtons),
          h("button", { type: "button", class: "button text", onclick: close }, "Cancel"),
          h("button", { type: "submit", class: "button filled" }, "Add"),
        ),
      ),
    );
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) {
        close();
      }
    });
    return dialog;
  }
}
