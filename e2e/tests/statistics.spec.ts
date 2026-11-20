import { type Locator, expect, test } from "@playwright/test";

import { createUser, logIn } from "./helpers";

/** Clicks `target` in the middle of the screen, clear of a phone's tab bar. */
async function press(target: Locator) {
  await target.evaluate((element) => element.scrollIntoView({ block: "center" }));
  await target.click();
}

// R1–R9: the Statistics page counts the tasks created and closed in each week or month, completed,
// rejected and skipped told apart, with the tasks open at the end of each; then the time logged
// against the estimate, how long tasks take, deadlines met, the categories, the age of the open
// tasks and the days of the week. Tasks with sub-tasks count by their sub-tasks, and the filters
// stay in the page's address.

/** A date `days` from today in Warsaw, the test users' time zone. */
function inDays(days: number): string {
  const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

test("the Statistics page counts what was created and closed, and what stays open", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "statistics");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const post = async (data: object) => (await request.post("/api/v1/tasks", { data })).json();
  const act = (task: { id: number }, action: string) => request.post(`/api/v1/tasks/${task.id}/${action}`);

  // "Move out" only groups its sub-tasks, so it doesn't count
  const moveOut = await post({ title: "Move out" });
  await post({ title: "Pack", parent_id: moveOut.id });
  await post({ title: "Clean", parent_id: moveOut.id });
  const essay = await post({ title: "Essay" });
  await act(essay, "complete");
  // done more than a week ago, in an earlier week
  await request.post(`/api/v1/tasks/${essay.id}/closed-on`, { data: { on: inDays(-8) } });
  await act(await post({ title: "Call the bank" }), "reject");
  const parsed = await (await request.post("/api/v1/tasks/parse", { data: { text: "vacuum every mon" } })).json();
  await act(await post(parsed), "skip");
  const work = await (await request.post("/api/v1/categories", { data: { name: "Work" } })).json();
  await post({ title: "Plan the quarter", category_id: work.id });

  await logIn(page, username, "/");
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
  if (testInfo.project.name === "phone") {
    await page.getByRole("link", { name: "Settings", exact: true }).click();
    await page.getByRole("link", { name: "Statistics", exact: true }).click();
  } else {
    await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Statistics" }).click();
  }
  await expect(page.getByRole("heading", { level: 1, name: "Statistics" })).toBeVisible();
  const figures = page.getByRole("group", { name: "In this time" });
  const section = page.locator("#statistics-created");
  const chart = section.locator(".statistics-frame:visible");

  await test.step("seven created, three closed and four open", async () => {
    // Pack, Clean, Essay, Call the bank, vacuum and its next occurrence, Plan the quarter
    await expect(figures).toContainText("7created");
    await expect(figures).toContainText("3closed");
    await expect(figures).toContainText("4open now");
    await expect(section.locator(".sr-only")).toContainText(
      "7 created, 1 completed, 1 rejected and 1 skipped. 4 are open now",
    );
    await expect(chart.locator(".statistics-completed")).toHaveCount(1);
    await expect(chart.locator(".statistics-rejected")).toHaveCount(1);
    await expect(chart.locator(".statistics-skipped")).toHaveCount(1);
    await expect(chart.getByRole("heading", { name: "Tasks created and closed" })).toBeVisible();
    await expect(chart.getByRole("heading", { name: "Open at the end of each week" })).toBeVisible();
    // a week's room in each drawing, and a point on the strip for each week
    const weeks = (await chart.locator(".statistics-hit").count()) / 2;
    await expect(chart.locator(".statistics-dot")).toHaveCount(weeks);
    await page.screenshot({ path: testInfo.outputPath(`statistics-${testInfo.project.name}.png`), fullPage: true });
  });

  await test.step("the figures read as a table", async () => {
    const table = section.locator(".statistics-table table");
    await expect(table).toBeHidden();
    await press(section.getByRole("button", { name: "Show as a table" }));
    await expect(table).toBeVisible();
    await expect(table.getByRole("columnheader").first()).toHaveText("Week");
    const thisWeek = table.locator("tbody tr").last();
    await expect(thisWeek.locator("td")).toHaveText(["7", "0", "1", "1", "4"]);
    await press(section.getByRole("button", { name: "Hide the table" }));
    await expect(table).toBeHidden();
  });

  if (testInfo.project.name !== "phone") {
    await test.step("the week under the pointer is named", async () => {
      const last = chart.locator(".statistics-hit").last();
      await last.hover({ position: { x: 10, y: 40 } });
      await expect(chart.locator(".statistics-bucket").last()).toHaveClass(/is-preview/);
      await expect(section.locator(".statistics-pointed")).toContainText(
        "7 created, 0 completed, 1 rejected, 1 skipped, 4 open",
      );
    });
  }

  await test.step("the filters stay in the address", async () => {
    await page.getByLabel("Count by").selectOption("month");
    await expect(page).toHaveURL(/by=month/);
    await page.getByRole("button", { name: "4 weeks" }).click();
    await expect(page).toHaveURL(/period=4w/);
    await expect(page.getByRole("button", { name: "4 weeks" })).toHaveAttribute("aria-pressed", "true");
    await page.getByLabel("Category").selectOption({ label: "Work" });
    await expect(page).toHaveURL(new RegExp(`category=${work.id}`));
    await expect(figures).toContainText("1created");
    await page.getByLabel("Whose tasks").selectOption("mine");
    await expect(page).toHaveURL(/whose=mine/);
    await page.reload();
    await expect(page.getByLabel("Count by")).toHaveValue("month");
    await expect(page.getByLabel("Whose tasks")).toHaveValue("mine");
    await expect(figures).toContainText("1created");
  });
});

test("the Statistics page's other charts: estimates, deadlines, categories, age and weekdays", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "statistics-more");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const post = async (data: object) => (await request.post("/api/v1/tasks", { data })).json();
  const act = (task: { id: number }, action: string) => request.post(`/api/v1/tasks/${task.id}/${action}`);

  // estimated at 2 hours and done in 3
  const report = await post({ title: "Write the report", effort: 2 });
  await request.post(`/api/v1/tasks/${report.id}/check-ins`, { data: { duration: 3 } });
  await act(report, "complete");
  // due yesterday and done today
  await act(await post({ title: "Pay the rent", deadline: { type: "hard", date: inDays(-1) } }), "complete");
  const work = await (await request.post("/api/v1/categories", { data: { name: "Work" } })).json();
  await post({ title: "Plan the quarter", category_id: work.id, effort: 1 });

  await logIn(page, username, "/statistics");
  await expect(page.getByRole("heading", { level: 1, name: "Statistics" })).toBeVisible();
  // beside the page on a wide screen, as links under the filters on a narrow one
  const wide = (page.viewportSize()?.width ?? 0) >= 1280;
  const outline = page.getByRole("navigation", { name: "On this page" });
  const jump = wide ? outline : page.getByRole("navigation", { name: "Charts on this page" });
  await expect(jump).toBeVisible();
  if (wide) {
    await expect(outline.getByRole("link", { name: "Tasks with a deadline completed each week" })).toBeVisible();
  }

  await test.step("the time logged against the first estimate, or the current one", async () => {
    const estimate = page.locator("#statistics-estimate");
    await expect(estimate.getByRole("heading", { level: 2, name: "Time against the estimate" })).toBeVisible();
    await expect(estimate.locator(".statistics-frame:visible .statistics-dot")).toHaveCount(1);
    await press(estimate.getByRole("button", { name: "Show as a table" }));
    await expect(estimate.locator(".statistics-table tbody tr").last().locator("td")).toHaveText(["1", "1", "1.5×"]);
    const inbox = estimate.locator(".statistics-bars tbody tr").filter({ hasText: "Inbox" });
    await expect(inbox).toContainText("1.5×");
    await expect(inbox).toContainText("1 of 1");
    await press(estimate.getByRole("button", { name: "Current estimate" }));
    await expect(page).toHaveURL(/estimate=current/);
    await expect(estimate.getByRole("button", { name: "Current estimate" })).toHaveAttribute("aria-pressed", "true");
  });

  await test.step("deadlines met and missed", async () => {
    await jump.getByRole("link", { name: "Deadlines", exact: true }).click();
    const deadlines = page.locator("#statistics-deadlines");
    await expect(deadlines).toBeInViewport();
    if (wide) {
      await expect(outline.getByRole("link", { name: "Deadlines", exact: true })).toHaveAttribute("aria-current", "location");
    }
    await expect(deadlines.locator(".statistics-frame:visible .statistics-late")).toHaveCount(1);
    await expect(deadlines.locator(".sr-only")).toContainText("Of the 1 tasks with a deadline");
    if (testInfo.project.name !== "phone") {
      await deadlines.locator(".statistics-frame:visible .statistics-hit").last().hover({ position: { x: 10, y: 40 } });
      await expect(deadlines.locator(".statistics-pointed")).toContainText("0 by the deadline, 1 late");
    }
  });

  await test.step("the categories, the age of the open tasks and the days of the week", async () => {
    const categories = page.locator("#statistics-categories tbody tr");
    await expect(categories.filter({ hasText: "Work" })).toContainText("1");
    await expect(categories.filter({ hasText: "Inbox" })).toContainText("2");
    await expect(page.getByRole("group", { name: "Age of the open tasks" })).toContainText("0 daysmedian age");
    const weekdays = page.locator("#statistics-weekdays");
    const today = new Date().toLocaleDateString("en-GB", { weekday: "long", timeZone: "Europe/Warsaw" });
    await press(weekdays.getByRole("button", { name: "Show as a table" }).first());
    await expect(weekdays.locator(".statistics-table").first().locator("tr").filter({ hasText: today }).locator("td")).toHaveText("2");
    await press(weekdays.getByRole("button", { name: "Show as a table" }));
    await expect(weekdays.locator(".statistics-table").last().locator("tr").filter({ hasText: today }).locator("td")).toHaveText("3");
    await page.screenshot({ path: testInfo.outputPath(`statistics-more-${testInfo.project.name}.png`), fullPage: true });
  });
});
