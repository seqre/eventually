import { expect, test } from "@playwright/test";

import { createUser, logIn, selectTask } from "./helpers";

// F8, F9: earlier deadlines get the free time first, so a later task waits for them in the chart
// and says so in its figures, and a small task isn't split below the smallest part.

/** A date `days` from today in Warsaw, the test users' time zone. */
function inDays(days: number): Date {
  const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date;
}
const iso = (date: Date) => date.toISOString().slice(0, 10);

test("the free time goes to the earliest deadlines first", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "deadlines");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const week = { type: "every_day", hours: 2 };
  await request.put("/api/v1/me/free-time", { data: { week, overrides: [] } });
  const post = async (title: string, effort: number, days: number) =>
    (
      await request.post("/api/v1/tasks", {
        data: { title, effort, deadline: { type: "hard", date: iso(inDays(days)) } },
      })
    ).json();
  const report = await post("Report", 10, 13);
  await post("Exam", 6, 2);

  await test.step("the later task waits in the plan and its figures say so", async () => {
    const pacing = await (await request.get("/api/v1/me/pacing")).json();
    const onReport = (day: { tasks: { task_id: number }[] }) => day.tasks.some((task) => task.task_id === report.id);
    expect(pacing.days.slice(0, 3).some(onReport)).toBe(false);
    expect(onReport(pacing.days[3])).toBe(true);

    await logIn(page, username, `/tasks/${report.id}`);
    const section = page.locator(".pacing");
    await expect(section.locator(".why-row").filter({ hasText: "Earlier deadlines take" })).toContainText("6 h");
    await expect(section.locator(".why-row").filter({ hasText: "Left for this task" })).toContainText("22 h");
    await expect(section.locator(".why-row").filter({ hasText: "Your free time in those days" })).toContainText("28 h");
    await page.screenshot({ path: testInfo.outputPath(`task-${testInfo.project.name}.png`), fullPage: true });

    await page.goto("/");
    await expect(page.locator(".profile svg:visible")).toBeVisible();
    await selectTask(page, "Report");
    await expect(page.locator(".profile-key-selected")).toHaveText("Report");
    await page.screenshot({ path: testInfo.outputPath(`next-up-${testInfo.project.name}.png`), fullPage: true });
  });
});

test("a small task keeps to the smallest part, which can be changed", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "parts");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const week = { type: "every_day", hours: 4 };
  await request.put("/api/v1/me/free-time", { data: { week, overrides: [] } });
  await request.post("/api/v1/tasks", {
    data: { title: "Call the bank", effort: 1, deadline: { type: "hard", date: iso(inDays(4)) } },
  });
  await logIn(page, username, "/");

  const row = page.locator(".task-list-row", { hasText: "Call the bank" });
  await expect(row.locator(".task-list-perday")).toContainText("30 min");

  await page.goto("/settings#pacing");
  const section = page.locator("#pacing");
  const box = section.getByRole("textbox", { name: "The smallest part of a task on a day, in minutes" });
  await expect(box).toHaveValue("30");
  await box.fill("0");
  await box.blur();
  await expect(section.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath(`settings-${testInfo.project.name}.png`), fullPage: true });

  await page.goto("/");
  await expect(row.locator(".task-list-perday")).toContainText("10 min");
});
