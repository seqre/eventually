import { createDecipheriv, createECDH, createHmac, randomBytes } from "node:crypto";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";

import { expect, test } from "@playwright/test";

import { createUser, logIn } from "./helpers";

// M10b: the morning digest shows up as a desktop browser notification and in the app's
// notification feed; the settings for digests and reminders, and a member's choices for a shared
// category, are saved.

/** A stand-in push service on this machine: it keeps the bodies pushed to it. */
async function pushService(): Promise<{ server: Server; url: string; pushes: Buffer[] }> {
  const pushes: Buffer[] = [];
  const server = createServer((req, res) => {
    const chunks: Buffer[] = [];
    req.on("data", (chunk: Buffer) => chunks.push(chunk));
    req.on("end", () => {
      pushes.push(Buffer.concat(chunks));
      res.writeHead(201).end();
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as AddressInfo;
  return { server, url: `http://127.0.0.1:${port}/push/digests`, pushes };
}

const hmac = (key: Buffer, data: Buffer) => createHmac("sha256", key).update(data).digest();

/** Decrypts a push the way the browser does (RFC 8291, aes128gcm). */
function decrypt(body: Buffer, browserKey: ReturnType<typeof createECDH>, auth: Buffer): string {
  const salt = body.subarray(0, 16);
  const idLength = body[20];
  const serverKey = body.subarray(21, 21 + idLength);
  const content = body.subarray(21 + idLength);
  const shared = browserKey.computeSecret(serverKey);
  const info = Buffer.concat([Buffer.from("WebPush: info\0"), browserKey.getPublicKey(), serverKey, Buffer.from([1])]);
  const ikm = hmac(hmac(auth, shared), info);
  const prk = hmac(salt, ikm);
  const cek = hmac(prk, Buffer.from("Content-Encoding: aes128gcm\0\x01")).subarray(0, 16);
  const nonce = hmac(prk, Buffer.from("Content-Encoding: nonce\0\x01")).subarray(0, 12);
  const decipher = createDecipheriv("aes-128-gcm", cek, nonce);
  decipher.setAuthTag(content.subarray(content.length - 16));
  const padded = Buffer.concat([decipher.update(content.subarray(0, content.length - 16)), decipher.final()]);
  // the record ends with a 2 and any padding zeros
  return padded.subarray(0, padded.lastIndexOf(2)).toString();
}

const b64url = (bytes: Buffer) => bytes.toString("base64url");

// the full Chromium, headless: the bare headless shell can't show notifications
test.use({ channel: "chromium" });

test("the morning digest arrives as a browser notification and in the feed", async ({ page, context, request }, testInfo) => {
  test.skip(testInfo.project.name === "phone", "push to phones comes with the PWA in M11");
  test.setTimeout(240_000);

  const push = await pushService();
  const browserKey = createECDH("prime256v1");
  browserKey.generateKeys();
  const auth = randomBytes(16);
  await context.grantPermissions(["notifications"]);
  // headless Chromium has no push service of its own: subscribing hands out a subscription to the
  // stand-in, with keys this test can decrypt with
  await context.addInitScript(
    ({ endpoint, p256dh, auth }) => {
      // kept across page loads, as the browser keeps a real one
      const stored = "e2e.push-subscription";
      const make = (key: number[]) => {
        const made = Object.create(PushSubscription.prototype);
        Object.defineProperties(made, {
          endpoint: { value: endpoint },
          options: { value: { applicationServerKey: new Uint8Array(key).buffer, userVisibleOnly: true } },
          toJSON: { value: () => ({ endpoint, expirationTime: null, keys: { p256dh, auth } }) },
          unsubscribe: { value: async () => { localStorage.removeItem(stored); return true; } },
        });
        return made as PushSubscription;
      };
      PushManager.prototype.subscribe = async function (options) {
        const key = Array.from(new Uint8Array(options?.applicationServerKey as ArrayBuffer));
        localStorage.setItem(stored, JSON.stringify(key));
        return make(key);
      };
      PushManager.prototype.getSubscription = async function () {
        const key = localStorage.getItem(stored);
        return key ? make(JSON.parse(key)) : null;
      };
    },
    { endpoint: push.url, p256dh: b64url(browserKey.getPublicKey()), auth: b64url(auth) },
  );

  const user = await createUser(request, "digest");
  await logIn(page, user, "/notifications");
  await expect(page.getByRole("heading", { level: 1, name: "Notifications" })).toBeVisible();
  await expect(page.getByText("Nothing yet.")).toBeVisible();

  await test.step("the feed offers browser notifications once, and turns them on", async () => {
    await page.getByRole("button", { name: "Turn them on" }).click();
    await expect(page.getByText("Browser notifications are on.")).toBeVisible();
    await page.goto("/settings");
    await expect(page.getByText("On in this browser.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Turn them off" })).toBeVisible();
  });

  await test.step("a task due tomorrow, and the morning digest in a minute", async () => {
    const tomorrow = new Date(Date.now() + 86_400_000).toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
    const task = await page.request.post("/api/v1/tasks", {
      data: { title: "Hand in the essay", effort: 2, deadline: { type: "hard", date: tomorrow } },
    });
    expect(task.ok()).toBe(true);
    const settings = await (await page.request.get("/api/v1/me/notifications/settings")).json();
    const soon = new Date(Date.now() + 60_000).toLocaleTimeString("en-GB", {
      timeZone: "Europe/Warsaw",
      hour: "2-digit",
      minute: "2-digit",
    });
    const saved = await page.request.put("/api/v1/me/notifications/settings", {
      data: { ...settings, morning_digest: `${soon}:00`, evening_digest: null, quiet_hours: null },
    });
    expect(saved.ok()).toBe(true);
  });

  let message = "";
  await test.step("the server pushes the digest, encrypted for this browser", async () => {
    await expect.poll(() => push.pushes.length, { timeout: 180_000, intervals: [5_000] }).toBeGreaterThan(0);
    message = decrypt(push.pushes[0], browserKey, auth);
    const pushed = JSON.parse(message);
    expect(pushed.slot).toBe("morning");
    expect(pushed.titles).toContain("Hand in the essay");
    push.server.close();
  });

  await test.step("the service worker shows it as a notification", async () => {
    await page.goto("/");
    const cdp = await context.newCDPSession(page);
    const registrations: { registrationId: string; scopeURL: string }[] = [];
    cdp.on("ServiceWorker.workerRegistrationUpdated", ({ registrations: updated }) => registrations.push(...updated));
    await cdp.send("ServiceWorker.enable");
    await expect.poll(() => registrations.length).toBeGreaterThan(0);
    const origin = new URL(page.url()).origin;
    await cdp.send("ServiceWorker.deliverPushMessage", {
      origin,
      registrationId: registrations[0].registrationId,
      data: message,
    });
    const shown = () =>
      page.evaluate(async () => {
        const registration = await navigator.serviceWorker.ready;
        return (await registration.getNotifications()).map((n) => ({ title: n.title, body: n.body }));
      });
    await expect.poll(shown).toEqual([{ title: "Morning digest", body: expect.stringContaining("Hand in the essay") }]);
  });

  await test.step("the feed has the digest, unread until it's marked read", async () => {
    await expect(page.getByRole("link", { name: /^Notifications/ })).toContainText("1");
    await page.getByRole("link", { name: /^Notifications/ }).click();
    await expect(page.getByText("1 digest you haven’t read.")).toBeVisible();
    const digest = page.locator(".digest");
    await expect(digest.locator(".digest-head")).toContainText("Morning");
    await expect(digest).toContainText("Hand in the essay is due tomorrow.");
    await page.screenshot({ path: testInfo.outputPath("feed.png"), fullPage: true });
    await page.getByRole("button", { name: "Mark all read" }).click();
    await expect(page.getByText("All read.")).toBeVisible();
    await expect(digest).not.toHaveClass(/is-unread/);
  });
});

test("digests, reminders and a shared category's choices are saved", async ({ page, request }, testInfo) => {
  const anna = await createUser(request, "anna");
  const ben = await createUser(request, "ben");
  await request.post("/api/v1/session", { data: { username: anna, password: "password" } });
  const house = await (await request.post("/api/v1/categories", { data: { name: "House" } })).json();
  expect((await request.post(`/api/v1/categories/${house.id}/members`, { data: { username: ben } })).ok()).toBe(true);
  await request.delete("/api/v1/session");

  await logIn(page, ben, "/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();

  await test.step("the morning digest has to come before the evening one", async () => {
    const morning = page.getByLabel("Time of the morning digest");
    await expect(morning).toHaveValue("08:00");
    await morning.fill("19:00");
    await expect(page.getByText("The morning digest comes after the evening one.")).toBeVisible();
    await morning.fill("7.30");
    await page.getByRole("checkbox", { name: "Quiet hours" }).uncheck();
    await page.getByRole("button", { name: "Save digests" }).click();
    await expect(page.getByText("The next digest goes by these.")).toBeVisible();
  });

  await test.step("tight reminders come weekly", async () => {
    await page.getByRole("radiogroup", { name: "Tight" }).getByText("Weekly").click();
    await page.getByRole("button", { name: "Save reminders" }).click();
    await expect(page.getByText("Reminders come this often now.")).toBeVisible();
    const settings = await (await page.request.get("/api/v1/me/notifications/settings")).json();
    expect(settings.morning_digest).toBe("07:30:00");
    expect(settings.quiet_hours).toBeNull();
    expect(settings.reminders.tight).toBe("weekly");
  });

  await test.step("Ben mutes House on its sharing page", async () => {
    await page.goto(`/categories/${house.id}/sharing`);
    const section = page.locator("section", { has: page.getByRole("heading", { name: "Your notifications" }) });
    await expect(section).toContainText("These are the usual choices.");
    await expect(section.getByLabel("gives you a task")).toBeChecked();
    await section.getByLabel(/Mute House/).check();
    await expect(section.getByLabel("gives you a task")).toBeDisabled();
    await section.getByRole("button", { name: "Save your notifications" }).click();
    await expect(section).toContainText("Saved. Only for you.");
    await page.screenshot({ path: testInfo.outputPath(`choices-${testInfo.project.name}.png`), fullPage: true });
    await page.reload();
    await expect(section.getByLabel(/Mute House/)).toBeChecked();
    await section.getByRole("button", { name: "Back to the usual choices" }).click();
    await expect(section.getByLabel(/Mute House/)).not.toBeChecked();
    await expect(section).toContainText("These are the usual choices.");
  });
});
