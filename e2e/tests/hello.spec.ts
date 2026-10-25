import { expect, test } from "@playwright/test";

// M0: the Leptos page is served from the binary and works on desktop and phone.

test("the hello page shows today's date from the API", async ({ page }) => {
  await page.goto("/");

  await expect(page.getByRole("heading", { level: 1, name: "Hello" })).toBeVisible();
  await expect(page.getByTestId("hello-date")).toHaveText(
    /^(Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday) \d{1,2} [A-Z][a-z]+\.$/,
  );
  await expect(page).toHaveTitle("Hello · eventually");
});

test("the embedded font is loaded", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();

  const loaded = await page.evaluate(async () => {
    await document.fonts.ready;
    return document.fonts.check('800 40px "Encode Sans"');
  });
  expect(loaded).toBe(true);
});

test("the page fits the screen without scrolling sideways", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("hello-date")).toBeVisible();

  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBe(0);
});

test("reloading a client-side route returns the app", async ({ page }) => {
  await page.goto("/somewhere/that/does/not/exist");

  await expect(page.getByRole("heading", { level: 1, name: "Not found" })).toBeVisible();
  await page.getByRole("link", { name: "Back to the start" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Hello" })).toBeVisible();
});

test("screenshots for review", async ({ page }, testInfo) => {
  await page.goto("/");
  await expect(page.getByTestId("hello-date")).toBeVisible();
  await page.evaluate(() => document.fonts.ready);

  await page.screenshot({ path: testInfo.outputPath(`hello-${testInfo.project.name}.png`), fullPage: true });
});
