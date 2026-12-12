import { expect, test } from "@playwright/test";

import { createUser, logIn, selectTask } from "./helpers";

// M6b: the M6a scenario in the browser. With "≥ 40 h → 20%" set on the settings page and 4 h a
// day of free time, an 80 h task shows its real deadline and the user's own date 4 days before
// it; a vacation just before the deadline moves that date earlier; and an exam that needs more
// hours a day than are free shows up in Next up as over, with the profile of the next 14 days.

/** A date `days` from today in Warsaw, the test users' time zone. */
function inDays(days: number): Date {
  const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date;
}
const iso = (date: Date) => date.toISOString().slice(0, 10);
/** A date as the app writes it next to a task, such as "Mon 14 Dec", or "Sun, 17 Jan 2027" when it isn't this year's. */
function shown(date: Date): string {
  const sameYear = date.getUTCFullYear() === inDays(0).getUTCFullYear();
  const text = date.toLocaleDateString("en-GB", {
    weekday: "short", day: "numeric", month: "short", timeZone: "UTC", ...(sameYear ? {} : { year: "numeric" }),
  });
  return sameYear ? text.replace(",", "") : text;
}

test("the safety margin moves your own dates, and pacing says when it doesn't fit", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "pacing");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const week = { type: "every_day", hours: 4 };
  await request.put("/api/v1/me/free-time", { data: { week, overrides: [] } });
  const university = await (await request.post("/api/v1/categories", { data: { name: "University" } })).json();
  const due = inDays(40);
  const thesis = await (
    await request.post("/api/v1/tasks", {
      data: { title: "Thesis", effort: 80, deadline: { type: "hard", date: iso(due) }, category_id: university.id },
    })
  ).json();
  const shoot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage: true });
  };

  await test.step("set the margin in the settings", async () => {
    await logIn(page, username, "/settings");
    await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
    const margin = page.locator("#margin");
    await expect(margin).toContainText("No margin.");
    await margin.getByRole("button", { name: "Add a range" }).click();
    await margin.getByRole("textbox", { name: "Remaining effort it starts at, in hours" }).fill("40");
    await margin.getByRole("textbox", { name: "Share of what’s left, in percent" }).fill("20");
    await expect(margin).toContainText("Below 40 h: no margin.");
    await expect(margin.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
    await shoot("settings");
  });

  await test.step("the task shows both dates", async () => {
    await page.goto(`/tasks/${thesis.id}`);
    // 20% of 80 h is 16 h: four days of 4 h
    const lede = page.locator(".page-head-lede");
    await expect(lede).toContainText(`Due ${shown(inDays(36))}, officially ${shown(due)}.`);
    await expect(page.locator(".pacing")).toContainText("On pace. Carry on.");
    await expect(page.locator(".pacing")).toContainText("Your safety margin moves it to");
  });

  await test.step("a vacation just before the deadline moves it earlier", async () => {
    const vacation = { first: iso(inDays(37)), last: iso(inDays(39)), hours: 0 };
    await page.request.put("/api/v1/me/free-time", { data: { week, overrides: [vacation] } });
    await page.reload();
    await expect(page.locator(".page-head-lede")).toContainText(`Due ${shown(inDays(33))}, officially`);
    await shoot("task");
  });

  await test.step("an exam that needs more than the free time shows up as over", async () => {
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
    // before it, the thesis alone could wait: its hours today only get you ahead
    await expect(page.locator(".page-head-lede")).toContainText("Today: nothing has to be done to stay on time");
    // 30 h in the 6 days through the deadline, 4 h free in each
    await page.request.post("/api/v1/tasks", {
      data: { title: "Exam", effort: 30, deadline: { type: "hard", date: iso(inDays(5)) }, category_id: university.id },
    });
    await page.reload();
    await expect(page.locator(".page-head-lede")).toContainText("Over.");
    // the exam can't wait: none of today's 5 h could move to a later day
    await expect(page.locator(".page-head-lede")).toContainText("Today: 5 h to stay on time.");
    const attention = page.locator(".attention");
    await expect(attention).toContainText("Exam needs 5 h a day with 4 h free, for 6 days.");
    await expect(attention.locator(".pace-mark")).toHaveText("over");
    await expect(page.locator(".pace-figures")).toContainText("30 h");
    await expect(page.locator(".profile svg:visible")).toBeVisible();
    // what must be done is solid, what could wait striped, and the key says which is which
    await expect(page.locator(".profile svg:visible .profile-band.is-wait").first()).toBeVisible();
    await expect(page.locator(".profile-key")).toContainText("to stay on time");
    await expect(page.locator(".profile-key-wait")).toHaveText("could wait");
    // the row: its mark, its hours a day, and the thesis's official deadline under its own date
    const exam = page.locator(".task-list-row", { hasText: "Exam" });
    await expect(exam.locator(".pace-mark")).toHaveText("over");
    await expect(exam.locator(".task-list-perday")).toContainText("5 h");
    const thesisDue = page.locator(".task-list-row", { hasText: "Thesis" }).locator(".task-list-due");
    await expect(thesisDue.locator(".due-yours")).toHaveText(shown(inDays(33)));
    await expect(thesisDue.locator(".due-official")).toContainText(`official ${shown(due)}`);
    // Show it selects the row, whose note says why first
    await attention.getByRole("button", { name: "Show it" }).click();
    await expect(page.getByRole("radio", { name: "Select Exam" })).toBeChecked();
    await expect(exam.locator(".pace-reason")).toContainText("Needs 5 h a day and you have 4 h, for 6 days.");
    await expect(page.locator(".profile-key-selected")).toHaveText("Exam");
    await shoot("next-up");
    await selectTask(page, "Thesis");
    await expect(page.locator(".profile-key-selected")).toHaveText("Thesis");
  });
});
