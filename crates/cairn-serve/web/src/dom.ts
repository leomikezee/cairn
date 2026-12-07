// Small helpers that build the DOM. Text from the vault always goes into
// text nodes, never into HTML, so a task or a note cannot inject markup.

/** A child of an element. `null`, `undefined`, and `false` add nothing. */
export type Child = Node | string | number | null | undefined | false;

/** A listener of each event of an element, by the name of the event after `on`, such as `onclick`. */
type Listeners = {
  [K in keyof HTMLElementEventMap as `on${K}`]?: ((event: HTMLElementEventMap[K]) => void) | null;
};

/**
 * The attributes of an element. A key that starts with `on` adds a
 * listener, which gets the event of that name, such as a `KeyboardEvent`
 * for `onkeydown`.
 */
type Attrs = Listeners & {
  [name: string]: string | number | boolean | null | undefined | ((event: never) => void);
};

/** Builds an element with attributes and children. */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Attrs = {},
  ...children: (Child | Child[])[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attrs)) {
    if (value === null || value === undefined || value === false) {
      continue;
    }
    if (typeof value === "function") {
      element.addEventListener(name.slice(2), value as unknown as EventListener);
    } else if (value === true) {
      element.setAttribute(name, "");
    } else {
      element.setAttribute(name, String(value));
    }
  }
  append(element, children);
  return element;
}

/** Adds children to a node, in order. */
function append(parent: Node, children: (Child | Child[])[]): void {
  for (const child of children.flat()) {
    if (child === null || child === undefined || child === false) {
      continue;
    }
    parent.appendChild(
      typeof child === "string" || typeof child === "number"
        ? document.createTextNode(String(child))
        : child,
    );
  }
}

/** Replaces the children of a node. */
export function replace(parent: Element, ...children: (Child | Child[])[]): void {
  parent.replaceChildren();
  append(parent, children);
}

/** The stroke icons of the app, as the paths of a 24 by 24 box. */
const ICONS = {
  inbox:
    "M22 12h-6l-2 3h-4l-2-3H2M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z",
  next: "M5 12h14M12 5l7 7-7 7",
  agenda:
    "M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM16 2v4M8 2v4M3 10h18",
  projects: "m12 2 10 5-10 5L2 7zM2 17l10 5 10-5M2 12l10 5 10-5",
  notes: "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6M16 13H8M16 17H8",
  review:
    "M9 2h6v4H9zM16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2M9 14l2 2 4-4",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  back: "M15 18l-6-6 6-6",
  forward: "m9 18 6-6-6-6",
  close: "M18 6 6 18M6 6l12 12",
  repeat: "m17 2 4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3",
  check: "M20 6 9 17l-5-5",
  plus: "M12 5v14M5 12h14",
  timer: "M12 21a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM12 9v4l2 2M10 2h4",
  settings:
    "M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0M14 4v4M8 10v4M16 16v4",
  trash: "M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6",
  search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM21 21l-4.3-4.3",
  grip:
    "M8 6a1 1 0 1 0 2 0a1 1 0 1 0-2 0M14 6a1 1 0 1 0 2 0a1 1 0 1 0-2 0M8 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M14 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M8 18a1 1 0 1 0 2 0a1 1 0 1 0-2 0M14 18a1 1 0 1 0 2 0a1 1 0 1 0-2 0",
  edit: "M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z",
  heading: "M6 4v16M18 4v16M6 12h12",
  bold: "M7 4h6.5a4 4 0 0 1 0 8H7zM7 12h7.5a4 4 0 0 1 0 8H7z",
  italic: "M10 4h9M5 20h9M15 4 9 20",
  list: "M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01",
  task: "M4 4h16v16H4zM8 12l3 3 5-6",
  link: "M10 14a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1 1M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1-1",
  wikilink: "M7 4H4v16h3M11 4H8v16h3M13 4h3v16h-3M17 4h3v16h-3",
  preview: "M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z",
} as const;

export type IconName = keyof typeof ICONS;

const SVG = "http://www.w3.org/2000/svg";

/** Builds an element of a drawing with attributes and children. */
export function svg<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs: Record<string, string | number>,
  ...children: SVGElement[]
): SVGElementTagNameMap[K] {
  const element = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attrs)) {
    element.setAttribute(name, String(value));
  }
  element.append(...children);
  return element;
}

/** Builds a stroke icon. A screen reader skips it. */
export function icon(name: IconName, size = 20): SVGSVGElement {
  return svg(
    "svg",
    {
      width: size,
      height: size,
      viewBox: "0 0 24 24",
      fill: "none",
      stroke: "currentColor",
      "stroke-width": "1.9",
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
      "aria-hidden": "true",
      class: "icon",
    },
    svg("path", { d: ICONS[name] }),
  );
}

/**
 * Runs the request of a control once at a time. Until the request ends,
 * `busy` marks the control busy and disables it, or the submit buttons of a
 * form. A second press then sends nothing.
 */
export async function busy(control: HTMLElement, work: () => Promise<unknown>): Promise<void> {
  if (control.getAttribute("aria-busy") === "true") {
    return;
  }
  const disabled: (HTMLButtonElement | HTMLSelectElement)[] =
    control instanceof HTMLButtonElement || control instanceof HTMLSelectElement
      ? [control]
      : [...control.querySelectorAll<HTMLButtonElement>('button[type="submit"]')];
  control.setAttribute("aria-busy", "true");
  for (const item of disabled) {
    item.disabled = true;
  }
  try {
    await work();
  } finally {
    control.removeAttribute("aria-busy");
    for (const item of disabled) {
      item.disabled = false;
    }
  }
}

/** What a button shows and does, besides its text. */
export interface ButtonOptions {
  /** The classes. Without them, the button is a plain `button`. */
  class?: string;
  icon?: IconName;
  iconSize?: number;
  /** The name of a button that shows only an icon, for its label and its tooltip. */
  name?: string;
  /** `submit` for the button that sends its form. */
  type?: "button" | "submit";
  /**
   * The button calls it on a press. If it returns a promise, the button
   * stays disabled and busy until the promise ends.
   */
  press?: (control: HTMLButtonElement) => unknown;
}

/** Builds a button with an optional icon before its text. */
export function button(text: string | null, options: ButtonOptions = {}): HTMLButtonElement {
  const control = h(
    "button",
    {
      type: options.type ?? "button",
      class: options.class ?? "button",
      "aria-label": options.name,
      title: options.name,
    },
    options.icon === undefined ? null : icon(options.icon, options.iconSize ?? 16),
    text,
  );
  const press = options.press;
  if (press !== undefined) {
    control.addEventListener("click", () => {
      const result = press(control);
      if (result instanceof Promise) {
        void busy(control, () => result);
      }
    });
  }
  return control;
}

/** A message in place of a list that has nothing to show, with an optional next step. */
export function empty(text: string, action: Node | null = null): HTMLElement {
  return h("div", { class: "empty" }, h("p", {}, text), action);
}

/** Returns a text with a capital first letter, such as `In 4 days`. */
export function capitalized(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/**
 * True for the error of a request that never reached the server, such as
 * in an installed app without a connection.
 */
function unreachable(error: unknown): boolean {
  return error instanceof TypeError;
}

const UNREACHABLE = "Can't reach cairn serve.";

/**
 * Returns an error as one sentence for a message. The sentence is the text
 * of the server with a capital first letter, or it says that the request
 * did not reach the server.
 */
export function errorText(error: unknown): string {
  if (unreachable(error)) {
    return `${UNREACHABLE} Check the connection and try again.`;
  }
  return capitalized(error instanceof Error ? error.message : String(error));
}

/** A message for an error of the API, in place of a view. */
export function failure(error: unknown): HTMLElement {
  const text = unreachable(error)
    ? `${UNREACHABLE} This view loads again when the connection is back.`
    : errorText(error);
  return h("p", { class: "failure", role: "alert" }, text);
}
