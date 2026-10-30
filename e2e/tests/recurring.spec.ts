import { expect, test } from "@playwright/test";

import { createUser, logIn, selectTask } from "./helpers";

// M9b: the M9 done-when in the browser. A user quick-adds "vacuum every mon #house ~30min", sees
// its schedule in the preview and on its row, skips the first occurrence and sees the next one
// land a week later. On the way, a task gets a monthly schedule in the Repeats field, and the
// settings for recurring tasks are saved.

/** Today in Warsaw, the test users' time zone, at noon UTC. */
function today(): Date {
  const day = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  return new Date(`${day}T12:00:00Z`);
}

/** A date as the app shows it, such as "Mon 9 Nov"; with the year when it isn't this year's. */
function shown(date: Date): string {
  const options: Intl.DateTimeFormatOptions = { weekday: "short", day: "numeric", month: "short", timeZone: "UTC" };
  if (date.getUTCFullYear() !== today().getUTCFullYear()) options.year = "numeric";
  return date.toLocaleDateString("en-GB", options).replace(",", "");
}

/** The first Monday from today, today included. */
function firstMonday(): Date {
  const date = today();
  date.setUTCDate(date.getUTCDate() + ((8 - date.getUTCDay()) % 7));
  return date;
}

test("a recurring task is added, skipped and comes back a week later", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "recurring");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const house = await (await request.post("/api/v1/categories", { data: { name: "House" } })).json();
  await request.delete("/api/v1/session");
  const shoot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage: true });
  };
  const monday = firstMonday();
  const nextMonday = new Date(monday);
  nextMonday.setUTCDate(monday.getUTCDate() + 7);
  const waits = monday.getTime() !== today().getTime();

  await test.step("quick add shows the schedule it understood", async () => {
    await logIn(page, username, `/categories/${house.id}`);
    await expect(page.getByRole("heading", { level: 1, name: "House" })).toBeVisible();
    const add = page.getByRole("textbox", { name: "Add a task to House…" });
    await add.fill("vacuum every mon #house ~30min");
    const preview = page.locator("main .quick-add-preview");
    await expect(preview).toContainText("Repeats");
    await expect(preview).toContainText("every Mon");
    await shoot("quick-add");
    await add.press("Enter");
  });

  await test.step("the row shows its schedule", async () => {
    // on any day but Monday, the first one waits for its day
    if (waits) await page.getByRole("link", { name: "Not started yet (1)" }).click();
    const row = page.locator("main .task-list-row", { hasText: "vacuum" });
    await expect(row.locator(".repeat-mark")).toHaveText("every Mon");
    await selectTask(page, "vacuum");
    await shoot("row");
  });

  await test.step("skipping it brings the next one, a week later", async () => {
    await page.locator(".task-list-row.is-selected").getByRole("button", { name: "Skip this one" }).click();
    const status = page.locator("main .task-list-status");
    await expect(status).toContainText("Skipped vacuum.");
    await expect(status).toContainText(`The next one is for ${shown(nextMonday)}.`);
    await shoot("skipped");
    await status.getByRole("link", { name: "Show it" }).click();
    await expect(page.locator(".page-head")).toContainText(`Repeats every Mon; this one is for ${shown(nextMonday)}.`);
    const repeats = page.getByRole("group", { name: "Repeats" });
    await expect(repeats.getByRole("radio", { name: "Weekly" })).toBeChecked();
    await expect(repeats.getByRole("checkbox", { name: "Mon" })).toBeChecked();
    await expect(repeats.locator(".repeats-dates")).toContainText(`This one is for ${shown(nextMonday)}`);
    await shoot("next-one");
  });

  await test.step("the skipped one is in the closed list", async () => {
    await page.goto(`/categories/${house.id}?show=closed`);
    const row = page.locator("main .task-list-row", { hasText: "vacuum" });
    await expect(row).toContainText("skipped");
  });

  await test.step("a task gets a monthly schedule in the Repeats field", async () => {
    await page.goto(`/tasks/new?category=${house.id}`);
    await page.getByLabel("Title").fill("Pay the rent");
    const repeats = page.getByRole("group", { name: "Repeats" });
    await repeats.getByText("Monthly", { exact: true }).click();
    await repeats.getByText("On a weekday", { exact: true }).click();
    await repeats.getByRole("combobox", { name: "Which one in the month" }).selectOption({ label: "last" });
    await repeats.getByRole("combobox", { name: "Weekday" }).selectOption({ label: "Friday" });
    await expect(repeats.locator(".repeats-dates")).toContainText("The first one is for");
    await shoot("monthly");
    await page.getByRole("button", { name: "Add task" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "House" })).toBeVisible();
  });

  await test.step("the settings for recurring tasks are saved", async () => {
    await page.goto("/settings");
    await page.getByRole("checkbox", { name: "Recurring tasks get it too" }).check();
    await page.getByRole("button", { name: "Save safety margin" }).click();
    await expect(page.getByText("Your own dates follow it now.")).toBeVisible();
    const limit = page.getByRole("textbox", { name: "Recurring tasks under this many hours aren’t paced" });
    await limit.fill("2");
    await page.getByRole("button", { name: "Save pacing nudges" }).click();
    await expect(page.getByText("Next up nudges with these now.")).toBeVisible();
    await page.reload();
    await expect(page.getByRole("checkbox", { name: "Recurring tasks get it too" })).toBeChecked();
    await expect(page.getByRole("textbox", { name: "Recurring tasks under this many hours aren’t paced" })).toHaveValue("2");
  });
});
