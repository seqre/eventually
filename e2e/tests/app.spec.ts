import { expect, test } from "@playwright/test";

import { createUser, logIn } from "./helpers";

// The app shell: served from the binary, logging in, and working on desktop and phone.

test("logging in leads back to the page that asked for it", async ({ page, request }) => {
  const username = await createUser(request, "shell");

  await page.goto("/categories");
  await expect(page).toHaveURL(/\/login\?next=%2Fcategories$/);
  await expect(page).toHaveTitle("Log in · eventually");

  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password").fill("not the password");
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page.getByRole("alert")).toContainText("Wrong username or password.");

  await page.getByLabel("Password").fill("password");
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Categories" })).toBeVisible();
  await expect(page).toHaveTitle("Categories · eventually");
});

test("the session survives a reload on a client-side route", async ({ page, request }) => {
  const username = await createUser(request, "reload");
  await logIn(page, username);
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();

  await page.goto("/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await expect(page.getByText(`Logged in as ${username}.`)).toBeVisible();

  await page.goto("/somewhere/that/does/not/exist");
  await expect(page.getByRole("heading", { level: 1, name: "Not found" })).toBeVisible();
  await page.getByRole("link", { name: "Back to the start" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
});

test("the embedded font is loaded", async ({ page }) => {
  await page.goto("/login");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();

  const loaded = await page.evaluate(async () => {
    await document.fonts.ready;
    return document.fonts.check('800 40px "Encode Sans"');
  });
  expect(loaded).toBe(true);
});

test("pages fit the screen without scrolling sideways", async ({ page, request }) => {
  const overflow = () =>
    page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

  await page.goto("/login");
  await expect(page.getByRole("heading", { level: 1, name: "Log in" })).toBeVisible();
  expect(await overflow()).toBe(0);

  const username = await createUser(request, "overflow");
  await logIn(page, username, "/inbox");
  const quickAdd = page.getByPlaceholder("Add a task to Inbox…");
  await quickAdd.fill("A task with a title long enough to wrap over several lines on a phone screen, and then some");
  await quickAdd.press("Enter");
  await expect(page.getByText("1 open task.")).toBeVisible();
  expect(await overflow()).toBe(0);

  for (const path of ["/", "/whenever", "/categories", "/settings", "/tasks/new"]) {
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    expect(await overflow(), path).toBe(0);
  }
});

// GitHub #2: Safari on an iPhone zooms in on a field under 16px as it takes the focus, and stays
// zoomed, cutting off the page's right side; logging in is the first thing an installed app does.
test("a phone doesn't zoom in on a field", async ({ page, request }, testInfo) => {
  test.skip(testInfo.project.name !== "phone", "only a touch screen zooms in");
  const smallest = () =>
    page.locator("input:not([type=checkbox], [type=radio], [type=hidden]), textarea, select").evaluateAll((fields) =>
      Math.min(...fields.map((field) => parseFloat(getComputedStyle(field).fontSize))));

  await page.goto("/login");
  await expect(page.getByRole("heading", { level: 1, name: "Log in" })).toBeVisible();
  expect(await smallest()).toBeGreaterThanOrEqual(16);

  const username = await createUser(request, "zoom");
  await logIn(page, username, "/inbox");
  await expect(page.getByPlaceholder("Add a task to Inbox…")).toBeVisible();
  expect(await smallest(), "/inbox").toBeGreaterThanOrEqual(16);
  for (const path of ["/settings", "/tasks/new", "/search"]) {
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    expect(await smallest(), path).toBeGreaterThanOrEqual(16);
  }
});
