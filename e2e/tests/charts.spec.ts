import { expect, test } from "@playwright/test";

import { createUser, logIn, selectTask } from "./helpers";

// F4, F10, V3: the charts scroll through time. The Next up chart opens on today, fetches more days
// on the way, and stacks today's plan on the time logged today, which uses up its free time. The
// pointer over a task's share lights up its row in the list and names it in the key.

/** A date `days` from today in Warsaw, the test users' time zone. */
function inDays(days: number): string {
  const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

test("the Next up chart scrolls through time and stacks the plan on what was logged", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "charts");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const week = { type: "every_day", hours: 4 };
  await request.put("/api/v1/me/free-time", { data: { week, overrides: [] } });
  const post = async (title: string, effort: number, days: number) =>
    (
      await request.post("/api/v1/tasks", {
        data: { title, effort, deadline: { type: "hard", date: inDays(days) } },
      })
    ).json();
  const report = await post("Report", 30, 6);
  await post("Thesis", 300, 120);
  await request.post(`/api/v1/tasks/${report.id}/check-ins`, { data: { duration: 3 } });

  await logIn(page, username, "/");
  const chart = page.locator(".profile-scroll");
  const svg = chart.locator("svg:visible");
  await expect(svg).toBeVisible();

  await test.step("today has the time logged, with its plan on top", async () => {
    await expect(svg.locator(".profile-logged")).toHaveCount(1);
    await expect(page.locator(".profile-key-logged")).toHaveText("time logged");
    const logged = await svg.locator(".profile-logged").boundingBox();
    const hatched = await svg.locator(".profile-over").first().boundingBox();
    expect(logged).not.toBeNull();
    expect(hatched).not.toBeNull();
    await selectTask(page, "Report");
    await expect(svg.locator(".profile-logged")).toHaveClass(/is-selected/);
    await page.screenshot({ path: testInfo.outputPath(`next-up-${testInfo.project.name}.png`), fullPage: true });
  });

  await test.step("it opens on today and fetches more days on the way", async () => {
    await expect(page.getByRole("button", { name: "Back to today" })).toBeHidden();
    const scrollable = () => chart.evaluate((element) => element.scrollWidth - element.clientWidth);
    // the 28 days after the first 14 are there straight away
    await expect.poll(scrollable).toBeGreaterThan(0);
    const before = await scrollable();
    await chart.evaluate((element) => {
      element.scrollLeft = element.scrollWidth;
    });
    await expect.poll(scrollable).toBeGreaterThan(before);
    await expect(page.getByRole("button", { name: "Back to today" })).toBeVisible();
    await page.screenshot({ path: testInfo.outputPath(`later-${testInfo.project.name}.png`), fullPage: true });
  });

  await test.step("the way back to today", async () => {
    await page.getByRole("button", { name: "Back to today" }).click();
    await expect.poll(() => chart.evaluate((element) => element.scrollLeft)).toBe(0);
    await expect(page.getByRole("button", { name: "Back to today" })).toBeHidden();
  });

  await test.step("a change to the tasks keeps the chart where it is", async () => {
    await chart.evaluate((element) => {
      element.scrollLeft = 300;
    });
    await expect(page.getByRole("button", { name: "Back to today" })).toBeVisible();
    await page.getByRole("button", { name: "Worked on it" }).click();
    await page.getByRole("group", { name: "How long did you work on it?" }).getByRole("button", { name: "30 min", exact: true }).click();
    await expect(page.getByRole("button", { name: "Back to today" })).toBeVisible();
    await expect.poll(() => chart.evaluate((element) => element.scrollLeft)).toBeGreaterThan(200);
  });
});

test("the pointer over the chart lights up its task in the list and names it", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "chart-hover");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const week = { type: "every_day", hours: 4 };
  await request.put("/api/v1/me/free-time", { data: { week, overrides: [] } });
  const post = async (title: string, effort: number, days: number) =>
    (
      await request.post("/api/v1/tasks", {
        data: { title, effort, deadline: { type: "hard", date: inDays(days) } },
      })
    ).json();
  const report = await post("Report", 30, 6);
  const essay = await post("Essay", 2, 3);
  await request.post(`/api/v1/tasks/${report.id}/check-ins`, { data: { duration: 2 } });
  await request.post(`/api/v1/tasks/${essay.id}/check-ins`, { data: { duration: 1.5 } });
  await request.post(`/api/v1/tasks/${essay.id}/complete`, { data: {} });

  await logIn(page, username, "/");
  const svg = page.locator(".profile-scroll svg:visible");
  const logged = svg.locator(".profile-logged");
  // the report is in Next up, so it comes first from the axis; the essay is closed
  await expect(logged).toHaveCount(2);
  const pointed = page.locator(".profile-key-pointed");
  const lit = page.locator("main .task-list-row.is-previewed");

  await test.step("a share of a task in the list lights up its row", async () => {
    await logged.nth(0).hover();
    await expect(logged.nth(0)).toHaveClass(/is-preview/);
    await expect(lit).toHaveCount(1);
    await expect(lit).toContainText("Report");
    await expect(pointed).toHaveText("Report");
    await page.screenshot({ path: testInfo.outputPath(`hover-${testInfo.project.name}.png`), fullPage: true });
  });

  await test.step("the task under the pointer lights up its deadline too", async () => {
    const marker = svg.locator(".profile-marker");
    const tag = svg.locator(testInfo.project.name === "phone" ? ".profile-pin" : ".profile-label");
    await expect(marker).toHaveCount(1);
    await expect(marker).toHaveClass(/is-preview/);
    await expect(tag).toHaveClass(/is-preview/);
    await page.getByRole("heading", { level: 1, name: "Next up" }).hover();
    await expect(marker).not.toHaveClass(/is-preview/);
    // from its row in the list as well
    await page.locator("main .task-list-row", { hasText: "Report" }).hover();
    await expect(marker).toHaveClass(/is-preview/);
    await expect(tag).toHaveClass(/is-preview/);
    await page.screenshot({ path: testInfo.outputPath(`hover-deadline-${testInfo.project.name}.png`), fullPage: true });
  });

  await test.step("a task closed since is named in the key", async () => {
    await logged.nth(1).hover();
    await expect(pointed).toHaveText("Essay");
    await expect(lit).toHaveCount(0);
  });

  await test.step("off the chart, nothing is lit", async () => {
    await page.getByRole("heading", { level: 1, name: "Next up" }).hover();
    await expect(pointed).toBeHidden();
    await expect(lit).toHaveCount(0);
  });
});

test("the Gantt chart opens by the week on today and scrolls on any screen", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "gantt-scroll");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  await request.post("/api/v1/tasks", {
    data: { title: "Long report", effort: 40, deadline: { type: "hard", date: inDays(200) } },
  });
  await logIn(page, username, "/?view=gantt");

  const scale = page.getByRole("group", { name: "Scale" });
  await expect(scale.getByRole("button", { name: "Weeks" })).toHaveAttribute("aria-pressed", "true");
  const scroller = page.locator(".gantt-scroll");
  const title = page.locator(".gantt-title", { hasText: "Long report" });
  await expect(title).toBeVisible();
  const scrollable = await scroller.evaluate((element) => element.scrollWidth - element.clientWidth);
  expect(scrollable).toBeGreaterThan(1000);

  const left = (await title.boundingBox())?.x;
  await scroller.evaluate((element) => {
    element.scrollLeft = 800;
  });
  await expect.poll(async () => (await title.boundingBox())?.x).toBe(left);
  await page.screenshot({ path: testInfo.outputPath(`gantt-${testInfo.project.name}.png`), fullPage: true });

  await scale.getByRole("button", { name: "Today" }).click();
  await expect.poll(() => scroller.evaluate((element) => element.scrollLeft)).toBeLessThan(100);

  // Fit is still the view of everything at once
  await scale.getByRole("button", { name: "Fit" }).click();
  await expect.poll(() => scroller.evaluate((element) => element.scrollWidth - element.clientWidth)).toBe(0);
  await expect(scale.getByRole("button", { name: "Today" })).toBeHidden();
});
