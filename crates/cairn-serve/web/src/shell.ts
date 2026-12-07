// The frame of the app: the top bar, the navigation, the list pane, and the
// details pane. The layout is the same in every theme. On a narrow screen,
// a bar at the bottom replaces the navigation, and the details open as a
// sheet over the list.

import type { ContextCount, OpenList, Project, Status } from "./api";
import { addDays, shortDate, weekStart } from "./dates";
import { field, sheet } from "./dialogs";
import { busy, button, h, icon, replace, type IconName } from "./dom";
import { LIST_LABELS } from "./labels";
import { syntaxHint } from "./tasks";

/** What the frame needs from the app. */
interface ShellOptions {
  /** The date of the server, for the due dates that the capture offers. */
  today: () => string;
  /** Adds a task. Returns the error, or `null` when the task is in the list. */
  capture: (text: string, list: OpenList) => Promise<string | null>;
  /** The chip of the timer for the top bar. */
  timerChip: HTMLElement;
  /** The bar of the timer above the tabs of a phone. */
  timerStrip: HTMLElement;
}

/** How long a message stays, in milliseconds. */
const MESSAGE_TIME = 3500;

/** The width up to which the details open as a sheet over the list. app.css has the same number. */
const DETAIL_SHEET = "(max-width: 1100px)";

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

interface ViewEntry {
  name: string;
  label: string;
  icon: IconName;
}

/** The six views, in the order of the terminal. The keys 1 to 6 open them. */
export const VIEWS: readonly ViewEntry[] = [
  { name: "inbox", label: LIST_LABELS.inbox, icon: "inbox" },
  { name: "next", label: "Next", icon: "next" },
  { name: "agenda", label: "Agenda", icon: "agenda" },
  { name: "projects", label: "Projects", icon: "projects" },
  { name: "notes", label: "Notes", icon: "notes" },
  { name: "review", label: "Review", icon: "review" },
];

/** The views at the foot of the navigation, after the six. */
const FOOT_VIEWS: readonly ViewEntry[] = [
  { name: "done", label: LIST_LABELS.done, icon: "check" },
  { name: "settings", label: "Settings", icon: "settings" },
];

/** The views of the bar at the bottom of a narrow screen. The others are under More. */
const TAB_VIEWS = ["inbox", "next", "agenda", "projects"];

/** The lists that the capture sheet can add a task to. */
const CAPTURE_LISTS: readonly OpenList[] = ["inbox", "todo"];

/** Returns the name of a view for the title of the page, or `undefined` for an unknown view. */
export function viewLabel(view: string): string | undefined {
  const lists: Record<string, string | undefined> = LIST_LABELS;
  return [...VIEWS, ...FOOT_VIEWS].find((item) => item.name === view)?.label ?? lists[view];
}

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
  private readonly captureInput = h("input", {
    type: "text",
    name: "task",
    class: "field",
    placeholder: "Call Bob about the tiles +kitchen @phone",
    autocomplete: "off",
  });
  /** The words that a task line understands, in the capture sheet. */
  private readonly captureHint = h("div", {});
  /** The buttons of the due dates of the capture sheet. */
  private readonly captureDates = h("div", { class: "chips", role: "group", "aria-labelledby": "capture-due" });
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
      button(null, {
        class: "icon-button sheet-close",
        icon: "close",
        iconSize: 20,
        name: "Close details",
        press: () => this.showDetail(null),
      }),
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
        FOOT_VIEWS.map((view) => this.navLink(view, "rail-link", false)),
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
    const fab = button(null, {
      class: "fab",
      icon: "plus",
      iconSize: 26,
      name: "Capture a task",
      press: () => this.openCapture(),
    });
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
    return sheet(
      "more",
      "More",
      h(
        "nav",
        { class: "more-links" },
        [...VIEWS.filter((view) => !TAB_VIEWS.includes(view.name)), ...FOOT_VIEWS].map((view) =>
          h("a", { class: "more-link", href: `#/${view.name}`, onclick: close }, icon(view.icon), view.label),
        ),
      ),
      button("Close", { press: close }),
    );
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
  setGroups(projects: Project[], contexts: ContextCount[]): void {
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
      contexts.map((context) =>
        h(
          "a",
          { class: "nav-item context", href: `#/next?context=${encodeURIComponent(context.name)}` },
          `@${context.name}`,
          h("span", { class: "count" }, String(context.count)),
        ),
      ),
    );
  }

  /** True while the details pane shows something. */
  hasDetail(): boolean {
    return this.frame.classList.contains("has-detail");
  }

  /** True where the window is so narrow that the details open as a sheet over the list. */
  detailIsSheet(): boolean {
    return window.matchMedia(DETAIL_SHEET).matches;
  }

  /** Marks no row of the view as selected. */
  clearSelection(): void {
    for (const row of this.main.querySelectorAll(".row.selected")) {
      row.classList.remove("selected");
      row.querySelector(".row-main")?.setAttribute("aria-pressed", "false");
    }
  }

  /** Shows content in the details pane, or empties it with `null`. */
  showDetail(content: Node | null): void {
    const opening = content !== null && !this.hasDetail();
    replace(this.detailBody, content);
    this.frame.classList.toggle("has-detail", content !== null);
    if (content === null) {
      this.clearSelection();
    }
    // The focus goes into the sheet, so a keyboard or a screen reader starts there.
    if (opening && this.detailIsSheet()) {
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
    const toast: HTMLElement = h(
      "div",
      { class: `toast${error ? " error" : ""}`, role: error ? "alert" : null },
      h("span", {}, message),
      action === null
        ? null
        : button(action.label, {
            class: "toast-action",
            press: () => {
              toast.remove();
              action.run();
            },
          }),
    );
    this.toasts.appendChild(toast);
    // A message with an action stays longer, so there is time to press it.
    const time = error || action !== null ? MESSAGE_TIME * 2 : MESSAGE_TIME;
    window.setTimeout(() => toast.remove(), time);
  }

  /** Opens the capture: the field of the top bar, or the sheet on a narrow screen. */
  openCapture(): void {
    const bar = this.frame.querySelector<HTMLInputElement>(".capture-bar input");
    if (bar !== null && bar.offsetParent !== null) {
      bar.focus();
      return;
    }
    this.drawCaptureDates();
    this.captureSheet.showModal();
    this.captureInput.focus();
  }

  /** The capture field of the top bar. Enter adds the task to the inbox. */
  private captureBar(): HTMLElement {
    // The example has the date of tomorrow, which changes while the app stays open.
    const example = (): string =>
      `Capture to inbox, e.g. Call Bob +kitchen @phone due:${addDays(this.options.today(), 1)}`;
    const input: HTMLInputElement = h("input", {
      type: "text",
      name: "task",
      placeholder: example(),
      "aria-label": "Capture a task to the inbox",
      autocomplete: "off",
      onfocus: () => {
        input.placeholder = example();
      },
    });
    const form: HTMLFormElement = h(
      "form",
      {
        class: "capture-bar",
        onsubmit: (event: SubmitEvent) => {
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

  /**
   * Draws the parts of the capture sheet that have a date, from the date of
   * the server now. A button only writes its date into the text, as the
   * format writes a due date, so the person sees the whole line before
   * adding it.
   */
  private drawCaptureDates(): void {
    const today = this.options.today();
    const input = this.captureInput;
    const nextMonday = addDays(weekStart(today), 7);
    const dates: [string, string][] = [
      ["Today", today],
      ["Tomorrow", addDays(today, 1)],
      [shortDate(nextMonday), nextMonday],
    ];
    replace(this.captureHint, syntaxHint(today));
    replace(
      this.captureDates,
      dates.map(([label, date]) =>
        button(label, {
          class: "filter",
          press: () => {
            const text = input.value.replace(/\s*\bdue:\S*/g, "").trimEnd();
            input.value = `${text}${text === "" ? "" : " "}due:${date}`;
            input.focus();
          },
        }),
      ),
    );
  }

  /** The capture sheet of a narrow screen, with buttons for the due date and the list. */
  private captureDialog(): HTMLDialogElement {
    const input = this.captureInput;
    const problem = h("p", { class: "error", role: "alert" });
    let list: OpenList = "inbox";
    const listButtons: HTMLButtonElement[] = CAPTURE_LISTS.map((name) =>
      button(LIST_LABELS[name], {
        class: "segment",
        press: () => {
          list = name;
          mark();
        },
      }),
    );
    const mark = (): void => {
      listButtons.forEach((item, index) => {
        const on = CAPTURE_LISTS[index] === list;
        item.classList.toggle("on", on);
        item.setAttribute("aria-pressed", String(on));
      });
    };
    mark();
    const close = (): void => this.captureSheet.close();
    const form: HTMLFormElement = h(
      "form",
      {
        class: "capture-form",
        onsubmit: (event: SubmitEvent) => {
          event.preventDefault();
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
      field("Task", input),
      this.captureHint,
      problem,
      h("p", { class: "label", id: "capture-due" }, "Due"),
      this.captureDates,
      h(
        "div",
        { class: "button-row" },
        h("div", { class: "segmented", role: "group", "aria-label": "Add to" }, listButtons),
        button("Cancel", { class: "button text", press: close }),
        button("Add", { type: "submit", class: "button filled" }),
      ),
    );
    return sheet("capture-sheet", "Capture", form);
  }
}
