// Small helpers that build the DOM. Text from the vault always goes into
// text nodes, never into HTML, so a task or a note cannot inject markup.

/** A child of an element. `null`, `undefined`, and `false` add nothing. */
export type Child = Node | string | number | null | undefined | false;

/** The attributes of an element. A key that starts with `on` adds a listener. */
export type Attrs = Record<
  string,
  string | number | boolean | null | undefined | ((event: Event) => void)
>;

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
      element.addEventListener(name.slice(2).toLowerCase(), value);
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
export function append(parent: Node, children: (Child | Child[])[]): void {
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
  cairn:
    "M4 19a8 2.8 0 1 0 16 0a8 2.8 0 1 0-16 0M6.4 12.6a5.6 2.5 0 1 0 11.2 0a5.6 2.5 0 1 0-11.2 0M8.6 7a3.4 2.1 0 1 0 6.8 0a3.4 2.1 0 1 0-6.8 0",
} as const;

export type IconName = keyof typeof ICONS;

const SVG = "http://www.w3.org/2000/svg";

/** Builds a stroke icon. A screen reader skips it. */
export function icon(name: IconName, size = 20): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.9");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", "icon");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", ICONS[name]);
  svg.appendChild(path);
  return svg;
}

/**
 * Runs the request of a control once at a time. The control, and the submit
 * buttons of a form, are disabled and marked busy until the request ends, so
 * a second press does not send it again.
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

/** A message in place of a list that has nothing to show, with an optional next step. */
export function empty(text: string, action: Node | null = null): HTMLElement {
  return h("div", { class: "empty" }, h("p", {}, text), action);
}

/** Returns an error as one sentence for a message: the text of the server, with a capital letter. */
export function errorText(error: unknown): string {
  if (error instanceof TypeError) {
    return "Can't reach cairn serve. Check the connection and try again.";
  }
  const text = error instanceof Error ? error.message : String(error);
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** A message for an error of the API. */
export function failure(error: unknown): HTMLElement {
  // A request that never reached the server fails with a TypeError, such as
  // in an installed app without a connection.
  const text =
    error instanceof TypeError
      ? "Can't reach cairn serve. This view loads again when the connection is back."
      : errorText(error);
  return h("p", { class: "failure", role: "alert" }, text);
}
