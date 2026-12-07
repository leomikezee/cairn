// The service worker of the PWA. It keeps a copy of the files of the app,
// so that the installed app opens without a connection and says that it
// cannot reach `cairn serve`. It never keeps the data of the vault. The
// API and the live updates always go to the server, as the architecture
// says.
//
// The app asks the network first, so a new version shows as soon as the
// server has it. The copy serves only when the network fails.
//
// The server writes its version into VERSION when it serves this file, so
// a new version of the app gets a new cache and the old cache goes away.

declare const self: ServiceWorkerGlobalScope;

/** The version of the files of the app. The server fills it in. */
const VERSION = "__CAIRN_VERSION__";
const CACHE = `cairn-app-${VERSION}`;

/** The files of the app that the copy keeps. */
const APP_FILES = [
  "/",
  "/app.js",
  "/editor.js",
  "/app.css",
  "/manifest.webmanifest",
  "/icons/icon-128.png",
  "/icons/icon-256.png",
  "/icons/icon-512.png",
];

/** The start of every path that the copy never keeps. */
const NEVER_KEPT = ["/api/", "/login", "/logout", "/sw.js"];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(APP_FILES))
      // The new version takes over at once. A new version has the same set
      // of files, so the open pages keep working.
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((names) => Promise.all(names.filter((name) => name !== CACHE).map((name) => caches.delete(name))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const request = event.request;
  const url = new URL(request.url);
  if (request.method !== "GET" || url.origin !== self.location.origin) {
    return;
  }
  if (NEVER_KEPT.some((start) => url.pathname.startsWith(start))) {
    return;
  }
  event.respondWith(networkFirst(request));
});

/** Asks the network, keeps the answer, and falls back to the copy. */
async function networkFirst(request: Request): Promise<Response> {
  const cache = await caches.open(CACHE);
  try {
    const response = await fetch(request);
    // A page that needs the token answers with the login page. Only a
    // full answer of the app goes into the copy.
    if (response.ok && !response.redirected) {
      void cache.put(request, response.clone());
    }
    return response;
  } catch (error) {
    // A navigation to any address of the app opens the page of the app.
    const copy = (await cache.match(request)) ?? (request.mode === "navigate" ? await cache.match("/") : undefined);
    if (copy !== undefined) {
      return copy;
    }
    throw error;
  }
}

/** A press on a notification of the timer opens the app. */
self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(
    self.clients.matchAll({ type: "window" }).then((windows) => {
      const open = windows[0];
      return open !== undefined ? open.focus() : self.clients.openWindow("/");
    }),
  );
});

// This file is a module, so that `self` above names the service worker.
export {};
