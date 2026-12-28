// eventually's service worker (docs/STACK.md 2.8, 3.1): keeps the app shell so the app opens
// without waiting on the network, shows what the server pushes as a notification, tells the open
// app about a digest, and opens the page a notification is about when it's clicked. A push is a
// digest, with its ID, its slot, how many notices it has and the first few task titles, or a test
// (`PushMessage` in crates/api).
"use strict";

/** The app shell: the page, and the scripts, styles, fonts and icons it loads. */
const SHELL = "shell";
/** How long a page load waits on the network before the kept shell is used instead. */
const NETWORK_WAIT = 2000;
/** Files the page doesn't name itself: the fonts its styles load. */
const ALSO = ["/static/web/fonts/encode-sans-latin.woff2", "/static/web/fonts/encode-sans-latin-ext.woff2"];
/** Trunk's hashed file names, such as `tokens-9f8e7d6c5b4a3210.css`; old ones are dropped. */
const HASHED = /-[0-9a-f]{16}(_bg)?\.[a-z0-9]+$/;

self.addEventListener("install", (event) => event.waitUntil(keepShell().catch(() => {}).then(() => self.skipWaiting())));
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));
// a page that loaded while this worker was activating isn't its yet: the page asks for it
self.addEventListener("message", (event) => {
  if (event.data === "claim") event.waitUntil(self.clients.claim());
});

/** Fetches the page and everything it links to, and keeps them; files of older builds go. */
async function keepShell(page) {
  page ??= await fetch("/", { cache: "no-cache" });
  if (!page.ok) return;
  // the release build leaves attributes unquoted, and loads the script from an inline module
  const html = await page.clone().text();
  const files = new Set(
    [...html.matchAll(/\/static\/[^\s"'<>)]+/g), ...ALSO.map((path) => [path])].map(
      ([path]) => new URL(path, self.location.origin).href,
    ),
  );
  const cache = await caches.open(SHELL);
  await cache.put("/", page);
  await Promise.all(
    [...files].map(async (url) => {
      if (!(await cache.match(url))) await cache.add(url);
    }),
  );
  for (const request of await cache.keys()) {
    if (HASHED.test(new URL(request.url).pathname) && !files.has(request.url)) await cache.delete(request);
  }
}

/** A page of the app: the network's, unless it's slow or away; then the kept one. */
async function page(request) {
  const cache = await caches.open(SHELL);
  const network = fetch(request).then((response) => {
    if (response.ok) keepShell(response.clone()).catch(() => {});
    return response;
  });
  const kept = await cache.match("/");
  if (!kept) return network;
  const slow = new Promise((resolve) => setTimeout(() => resolve(kept), NETWORK_WAIT));
  return Promise.race([network.catch(() => kept), slow]);
}

/** A file under /static/: Trunk names its own by their content, so a kept one is still right. */
async function file(request) {
  const cache = await caches.open(SHELL);
  const kept = await cache.match(request);
  if (kept) return kept;
  const response = await fetch(request);
  if (response.ok) cache.put(request, response.clone());
  return response;
}

self.addEventListener("fetch", (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== "GET" || url.origin !== self.location.origin) return;
  // the API is always the network's
  if (url.pathname.startsWith("/api/")) return;
  if (request.mode === "navigate") event.respondWith(page(request));
  else if (url.pathname.startsWith("/static/")) event.respondWith(file(request));
});

/** A digest's text: the titles, and how many things there are in all when not all fit. */
function body(message) {
  const { notices, titles } = message;
  if (titles.length === 0) return notices === 1 ? "One thing to look at." : `${notices} things to look at.`;
  const listed = titles.length === 1 ? titles[0] : `${titles.slice(0, -1).join(", ")} and ${titles.at(-1)}`;
  return notices > titles.length ? `${listed}, and more: ${notices} things in all.` : `${listed}.`;
}

/** What a push shows, and what it tells the open app. */
function notification(message) {
  if (message.type === "test") {
    return {
      title: "Test notification",
      options: {
        body: `Your digests will show up like this on ${message.device}.`,
        tag: "test",
        data: { url: "/settings#notifications" },
      },
    };
  }
  return {
    title: message.slot === "evening" ? "Evening digest" : "Morning digest",
    options: { body: body(message), tag: "digest", data: { url: `/notifications#digest-${message.digest_id}` } },
    told: { type: "digest", digest_id: message.digest_id },
  };
}

self.addEventListener("push", (event) => {
  let message;
  try {
    message = event.data.json();
  } catch {
    return;
  }
  const { title, options, told } = notification(message);
  event.waitUntil(Promise.all([
    self.registration.showNotification(title, { icon: "/static/web/icons/icon-192.png", ...options }),
    told && self.clients.matchAll({ type: "window" }).then((clients) => {
      for (const client of clients) client.postMessage(told);
    }),
  ]));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const url = new URL(event.notification.data?.url ?? "/notifications", self.location.origin).href;
  event.waitUntil(self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((clients) => {
    const open = clients.find((client) => new URL(client.url).origin === self.location.origin);
    if (open) return open.focus().then((client) => client.navigate(url)).catch(() => self.clients.openWindow(url));
    return self.clients.openWindow(url);
  }));
});
