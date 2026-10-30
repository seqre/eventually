import { expect, test, type Page } from "@playwright/test";

import { createUser, logIn } from "./helpers";

// M11b: the app can be installed, tasks are added from the Add screen in a few seconds, and the
// app shell opens without a connection. Notifications on each device are in notifications.spec.ts.

test("the app can be installed, with an icon and a shortcut to add a task", async ({ page }) => {
  await page.goto("/login");
  const href = await page.locator('link[rel="manifest"]').getAttribute("href");
  const response = await page.request.get(href!);
  expect(response.headers()["content-type"]).toBe("application/manifest+json");
  const manifest = await response.json();
  expect(manifest).toMatchObject({ name: "eventually", start_url: "/", scope: "/", display: "standalone" });
  expect(manifest.shortcuts).toEqual([expect.objectContaining({ name: "Add a task", url: "/add" })]);
  const base = new URL(href!, page.url());
  for (const icon of manifest.icons) {
    const image = await page.request.get(new URL(icon.src, base).href);
    expect(image.headers()["content-type"], icon.src).toBe("image/png");
  }
  expect(manifest.icons.map((icon: { purpose: string }) => icon.purpose)).toContain("maskable");
});

/** Opens the Add screen: from the tab bar on a phone, at its address on a desktop. */
async function openAdd(page: Page, isPhone: boolean) {
  if (isPhone) await page.getByRole("link", { name: "Add", exact: true }).click();
  else await page.goto("/add");
  await expect(page.getByRole("heading", { level: 1, name: "Add a task" })).toBeVisible();
}

test("tasks are added one after another from the Add screen", async ({ page, request }, testInfo) => {
  const isPhone = testInfo.project.name === "phone";
  const user = await createUser(request, "add");
  await logIn(page, user);
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
  await openAdd(page, isPhone);

  // the sidebar has one too, on a desktop
  const field = page.getByRole("main").getByRole("textbox", { name: "Add to the Inbox…" });
  await test.step("the field is ready to type in, and adds on Enter", async () => {
    await expect(field).toBeFocused();
    const started = Date.now();
    await field.pressSequentially("buy milk");
    await field.press("Enter");
    const row = page.locator(".added-row").first();
    await expect(row).toContainText("buy milk");
    await expect(row).toContainText("In Inbox");
    expect(Date.now() - started, "adding a task takes a few seconds at most").toBeLessThan(5_000);
    await expect(field).toHaveValue("");
    await expect(field).toBeFocused();
  });

  await test.step("the next one follows, newest first", async () => {
    await field.fill("call mum due fri ~15m");
    await expect(page.getByText("Enter adds it")).toBeVisible();
    await field.press("Enter");
    await expect(page.locator(".added-row")).toHaveCount(2);
    await expect(page.locator(".added-row").first()).toContainText("call mum");
    await expect(page.locator(".added-row").first()).toContainText("Fri");
    await page.screenshot({ path: testInfo.outputPath(`add-${testInfo.project.name}.png`), fullPage: true });
  });

  await test.step("each is in the app, and the full form is a link away", async () => {
    await expect(page.getByRole("link", { name: "Open the full form" })).toHaveAttribute("href", "/tasks/new");
    await page.getByRole("link", { name: "Show it" }).last().click();
    await expect(page.getByRole("textbox", { name: "Title" })).toHaveValue("buy milk");
  });
});

test("the Add tab adds to the category it was opened from", async ({ page, request }, testInfo) => {
  test.skip(testInfo.project.name !== "phone", "the tab bar is a phone's");
  const user = await createUser(request, "addhere");
  await logIn(page, user);
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
  const house = await (await page.request.post("/api/v1/categories", { data: { name: "House" } })).json();
  await page.goto(`/categories/${house.id}`);
  await expect(page.getByRole("heading", { level: 1, name: "House" })).toBeVisible();
  await page.getByRole("link", { name: "Add", exact: true }).click();
  await expect(page).toHaveURL(`/add?category=${house.id}`);
  const field = page.getByRole("textbox", { name: "Add a task to House…" });
  await field.fill("water the plants");
  await field.press("Enter");
  await expect(page.locator(".added-row")).toContainText("In House");
});

test("the app shell opens without a connection", async ({ page, context, request }) => {
  const user = await createUser(request, "offline");
  await logIn(page, user);
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();

  await test.step("the service worker keeps the page and what it loads", async () => {
    await expect.poll(() => page.evaluate(() => navigator.serviceWorker.controller !== null)).toBe(true);
    const kept = () =>
      page.evaluate(async () => (await (await caches.open("shell")).keys()).map((request) => new URL(request.url).pathname));
    await expect.poll(kept).toContain("/");
    const files = await kept();
    expect(files.some((path) => path.endsWith("_bg.wasm"))).toBe(true);
    expect(files.some((path) => path.endsWith(".css"))).toBe(true);
    expect(files).toContain("/static/web/fonts/encode-sans-latin.woff2");
  });

  await test.step("offline, the app still opens and says why there's nothing to show", async () => {
    await context.setOffline(true);
    const response = await page.goto("/whenever");
    expect(response?.fromServiceWorker(), "the page comes from the service worker").toBe(true);
    await expect(page.getByText("You’re offline.")).toBeVisible();
    await context.setOffline(false);
  });
});
