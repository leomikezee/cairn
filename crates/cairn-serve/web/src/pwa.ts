// The parts of the PWA: the service worker, the prompt to install the app,
// and the notifications of the system.
//
// A browser installs a PWA and runs a service worker only from HTTPS or from
// localhost. Over plain HTTP from another address, the app still works in
// the browser, and the settings page says why the browser cannot install it.

/** The path of the service worker, which the server serves at the root. */
const WORKER_PATH = "/sw.js";

/** The event that a browser sends when it can install the app. Not every browser has it. */
interface InstallPrompt extends Event {
  prompt(): Promise<void>;
  userChoice: Promise<{ outcome: "accepted" | "dismissed" }>;
}

let installPrompt: InstallPrompt | null = null;
const listeners: (() => void)[] = [];

/** Calls the function each time the state of the install changes. */
export function onInstallChange(listener: () => void): void {
  listeners.push(listener);
}

function changed(): void {
  for (const listener of listeners) {
    listener();
  }
}

/** Registers the service worker and listens for the prompt to install. */
export function start(): void {
  if ("serviceWorker" in navigator && window.isSecureContext) {
    navigator.serviceWorker.register(WORKER_PATH).catch(() => {
      // Without the service worker, the app works online as before.
    });
  }
  window.addEventListener("beforeinstallprompt", (event) => {
    // The app shows its own button on the settings page.
    event.preventDefault();
    installPrompt = event as InstallPrompt;
    changed();
  });
  window.addEventListener("appinstalled", () => {
    installPrompt = null;
    changed();
  });
}

/** True if the app runs as an installed app, in its own window. */
export function installed(): boolean {
  return window.matchMedia("(display-mode: standalone)").matches || ("standalone" in navigator && navigator.standalone === true);
}

/** True if the browser offered to install the app, so the button can install it. */
export function canInstall(): boolean {
  return installPrompt !== null;
}

/** True if the page can have a service worker. The page needs HTTPS or localhost. */
export function secure(): boolean {
  return window.isSecureContext;
}

/** Asks the browser to install the app. */
export async function install(): Promise<void> {
  if (installPrompt === null) {
    return;
  }
  const prompt = installPrompt;
  installPrompt = null;
  await prompt.prompt();
  await prompt.userChoice;
  changed();
}

/** The permission for notifications: `granted`, `denied`, `default`, or `none` without the feature. */
export function notificationPermission(): NotificationPermission | "none" {
  return "Notification" in window ? Notification.permission : "none";
}

/** Asks for the permission to show notifications, once. */
export async function askForNotifications(): Promise<void> {
  if ("Notification" in window && Notification.permission === "default") {
    await Notification.requestPermission();
  }
}

/**
 * Shows a notification of the system, if the person allowed it. A phone
 * browser shows a notification only through the service worker, so the
 * app asks the service worker first.
 */
export async function showNotification(title: string, body: string | null): Promise<void> {
  if (notificationPermission() !== "granted") {
    return;
  }
  const options: NotificationOptions = body === null ? {} : { body };
  try {
    const registration = "serviceWorker" in navigator ? await navigator.serviceWorker.getRegistration() : undefined;
    if (registration !== undefined) {
      await registration.showNotification(title, { ...options, icon: "/icons/icon-256.png" });
      return;
    }
    new Notification(title, options);
  } catch {
    // The toast of the app already said it.
  }
}

declare global {
  interface Navigator {
    /** True in an app that iOS added to the home screen. */
    standalone?: boolean;
  }
}
