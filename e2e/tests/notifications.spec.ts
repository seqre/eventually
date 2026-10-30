import { expect, test } from "@playwright/test";

import { createUser, logIn } from "./helpers";
import { decrypt, deliver, pushDevice, pushService, shown } from "./push";

// M10b, M11b: the morning digest shows up as a notification on a desktop and on a phone, and in
// the app's notification feed; notifications go to each of a user's devices, which can be renamed,
// removed and sent a test from any of them; the settings for digests and reminders, and a member's choices
// for a shared category, are saved.

// the full Chromium, headless: the bare headless shell can't show notifications
test.use({ channel: "chromium" });

test("the morning digest arrives as a browser notification and in the feed", async ({ page, context, request }, testInfo) => {
  test.setTimeout(240_000);

  const push = await pushService();
  const keys = await pushDevice(context, push.url);

  const user = await createUser(request, "digest");
  await logIn(page, user, "/notifications");
  await expect(page.getByRole("heading", { level: 1, name: "Notifications" })).toBeVisible();
  await expect(page.getByText("Nothing yet.")).toBeVisible();

  await test.step("the feed offers browser notifications once, and turns them on", async () => {
    await page.getByRole("button", { name: "Turn them on" }).click();
    await expect(page.getByText("Browser notifications are on.")).toBeVisible();
    await page.goto("/settings");
    await expect(page.getByText("On here.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Turn them off here" })).toBeVisible();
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
    message = decrypt(push.pushes[0], keys);
    const pushed = JSON.parse(message);
    expect(pushed.slot).toBe("morning");
    expect(pushed.titles).toContain("Hand in the essay");
    push.server.close();
  });

  await test.step("the service worker shows it as a notification", async () => {
    await page.goto("/");
    await deliver(page, message);
    await expect.poll(() => shown(page)).toEqual([{ title: "Morning digest", body: expect.stringContaining("Hand in the essay") }]);
  });

  await test.step("the feed has the digest, unread until it's marked read", async () => {
    // the sidebar's count on a desktop, the bell's on a phone
    const unread = page.getByRole("link", { name: /^Notifications ?, 1 unread$/ });
    await expect(unread).toBeVisible();
    await unread.click();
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

test("devices are named, renamed, removed and sent a test from any of them", async ({ browser, page, context, request }, testInfo) => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, baseURL } = testInfo.project.use;
  const user = await createUser(request, "devices");
  const firstPush = await pushService();
  const firstKeys = await pushDevice(context, firstPush.url);
  const other = await browser.newContext({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, baseURL });
  const secondPush = await pushService();
  const secondKeys = await pushDevice(other, secondPush.url);
  const second = await other.newPage();
  const name = /^(Chrome · Android|Chrome · Windows)/;

  await test.step("on the first device, notifications are turned on here", async () => {
    await logIn(page, user, "/settings");
    await expect(page.getByText("Notifications are off: no device gets your digests.")).toBeVisible();
    await page.getByRole("button", { name: "Turn them on here" }).click();
    await expect(page.getByText("On here.")).toBeVisible();
    const row = page.locator(".devices .people-row");
    await expect(row).toHaveCount(1);
    await expect(row.locator(".people-name")).toHaveText(name);
    await expect(row).toContainText("This device");
  });

  const rows = second.locator(".devices .people-row");
  const first = rows.filter({ hasNotText: "This device" });
  await test.step("on the second, they go to the first, and are turned on here too", async () => {
    await logIn(second, user, "/settings");
    await expect(second.getByText("Not on this device.")).toBeVisible();
    await second.getByRole("button", { name: "Turn them on here too" }).click();
    await expect(second.getByText("and to the others below")).toBeVisible();
    await expect(rows).toHaveCount(2);
    await expect(first).toHaveCount(1);
  });

  await test.step("the first device is renamed from the second", async () => {
    await first.getByRole("button", { name: "Rename" }).click();
    const box = second.getByRole("textbox", { name: /^New name for/ });
    await box.fill("Work laptop");
    await second.getByRole("button", { name: "Save", exact: true }).click();
    await expect(first.locator(".people-name")).toHaveText("Work laptop");
    await second.screenshot({ path: testInfo.outputPath(`devices-${testInfo.project.name}.png`), fullPage: true });
  });

  await test.step("a test reaches both, under each one's name", async () => {
    await second.getByRole("button", { name: "Send a test notification" }).click();
    await expect(second.getByText("Sent to 2 devices.")).toBeVisible();
    await expect.poll(() => firstPush.pushes.length + secondPush.pushes.length, { timeout: 30_000 }).toBe(2);
    const firstMessage = decrypt(firstPush.pushes[0], firstKeys);
    expect(JSON.parse(firstMessage)).toEqual({ type: "test", device: "Work laptop" });
    expect(JSON.parse(decrypt(secondPush.pushes[0], secondKeys))).toEqual({ type: "test", device: expect.stringMatching(name) });
    await deliver(page, firstMessage);
    await expect.poll(() => shown(page)).toEqual([
      { title: "Test notification", body: "Your digests will show up like this on Work laptop." },
    ]);
  });

  await test.step("the first device is removed from the second", async () => {
    await first.getByRole("button", { name: "Remove" }).click();
    await expect(second.getByText("Removed Work laptop.")).toBeVisible();
    await expect(rows).toHaveCount(1);
    await expect(second.getByText("On here.")).toBeVisible();
    await page.reload();
    await expect(page.getByText("Not on this device.")).toBeVisible();
  });

  await test.step("logging out stops them on the device logged out of", async () => {
    await second.getByRole("button", { name: "Log out" }).click();
    await expect(second.getByRole("heading", { level: 1, name: "Log in" })).toBeVisible();
    expect(await (await page.request.get("/api/v1/me/push-devices")).json()).toEqual([]);
  });

  firstPush.server.close();
  secondPush.server.close();
  await other.close();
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
