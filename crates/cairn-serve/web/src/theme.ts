// The look of the app. The server sends the default from its config file,
// and this browser can choose another one and keep it. A theme changes only
// the styles. The file app.css has the values of each theme.

export type ThemeName = "cairn" | "material";
export type Mode = "auto" | "light" | "dark";

export const THEMES: readonly { name: ThemeName; label: string }[] = [
  { name: "cairn", label: "Cairn" },
  { name: "material", label: "Material" },
];

export const MODES: readonly { name: Mode; label: string }[] = [
  { name: "auto", label: "Match system" },
  { name: "light", label: "Light" },
  { name: "dark", label: "Dark" },
];

const THEME_KEY = "cairn.theme";
const MODE_KEY = "cairn.mode";

/** Returns what this browser keeps, or `null`. Private windows can refuse. */
function stored(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, value: string | null): void {
  try {
    if (value === null) {
      window.localStorage.removeItem(key);
    } else {
      window.localStorage.setItem(key, value);
    }
  } catch {
    // The choice then lasts until the page closes.
  }
}

function isTheme(value: string | null): value is ThemeName {
  return THEMES.some((theme) => theme.name === value);
}

function isMode(value: string | null): value is Mode {
  return MODES.some((mode) => mode.name === value);
}

/** The defaults of the server. */
let serverTheme: ThemeName = "cairn";
let serverMode: Mode = "auto";

export function theme(): ThemeName {
  const value = stored(THEME_KEY);
  return isTheme(value) ? value : serverTheme;
}

export function mode(): Mode {
  const value = stored(MODE_KEY);
  return isMode(value) ? value : serverMode;
}

/** Shows the look of this browser. */
export function apply(): void {
  const root = document.documentElement;
  root.dataset["theme"] = theme();
  root.dataset["mode"] = mode();
  paintSystemBar();
}

/**
 * Gives the bar of the system, such as the status bar of a phone or the
 * title bar of an installed app, the color of the top bar of the app.
 */
function paintSystemBar(): void {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  if (meta === null) {
    return;
  }
  // The value of the variable names a light color and a dark color, so an
  // element takes it as its color and the browser answers the one that shows.
  const probe = document.createElement("span");
  probe.style.color = "var(--bg-rail)";
  document.documentElement.appendChild(probe);
  const color = getComputedStyle(probe).color;
  probe.remove();
  if (color !== "") {
    meta.content = color;
  }
}

/** Paints the bar of the system again when the system switches between light and dark. */
window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", paintSystemBar);

/** Takes the defaults of the server and shows the look. */
export function start(defaultTheme: string, defaultMode: string): void {
  if (isTheme(defaultTheme)) {
    serverTheme = defaultTheme;
  }
  if (isMode(defaultMode)) {
    serverMode = defaultMode;
  }
  apply();
}

/** Keeps a theme for this browser. The default of the server clears the choice. */
export function chooseTheme(value: ThemeName): void {
  store(THEME_KEY, value === serverTheme ? null : value);
  apply();
}

export function chooseMode(value: Mode): void {
  store(MODE_KEY, value === serverMode ? null : value);
  apply();
}
