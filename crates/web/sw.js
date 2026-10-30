// eventually's service worker (docs/STACK.md 2.8): shows a digest pushed by the server as a
// notification, tells the open app about it, and opens the digest when it's clicked. The push
// carries the digest's ID, its slot, how many notices it has and the first few task titles
// (`PushMessage` in crates/api).
"use strict";

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

/** The notification's text: the titles, and how many things there are in all when not all fit. */
function body(message) {
  const { notices, titles } = message;
  if (titles.length === 0) return notices === 1 ? "One thing to look at." : `${notices} things to look at.`;
  const listed = titles.length === 1 ? titles[0] : `${titles.slice(0, -1).join(", ")} and ${titles.at(-1)}`;
  return notices > titles.length ? `${listed}, and more: ${notices} things in all.` : `${listed}.`;
}

self.addEventListener("push", (event) => {
  let message;
  try {
    message = event.data.json();
  } catch {
    return;
  }
  const title = message.slot === "evening" ? "Evening digest" : "Morning digest";
  event.waitUntil(Promise.all([
    self.registration.showNotification(title, {
      body: body(message),
      tag: "digest",
      data: { url: `/notifications#digest-${message.digest_id}` },
    }),
    self.clients.matchAll({ type: "window" }).then((clients) => {
      for (const client of clients) client.postMessage({ type: "digest", digest_id: message.digest_id });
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
