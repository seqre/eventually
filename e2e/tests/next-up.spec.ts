import { expect, test, type Page } from "@playwright/test";

import { createUser, logIn, openCategory, selectTask } from "./helpers";

// M4b: the M4a scenario in the browser. With 2 h a day of free time set in the settings, a 40 h
// task due in a week ranks above a 5 min task due in two days, its explanation says why, and
// "I have 15 min" shows only the task that fits. Whenever, Quick wins and a parent category's
// merged list come along.

/** A date `days` from today in Warsaw, the test users' time zone, as `YYYY-MM-DD`. */
function inDays(days: number): string {
  const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

/** The titles of the list's rows, top to bottom. */
const titles = (page: Page) => page.locator(".task-list-row .task-list-title").evaluateAll((titles) =>
  titles.map((title) => title.firstChild?.textContent ?? ""));

test("Next up ranks by free time and says why", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "next-up");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const university = await (await request.post("/api/v1/categories", { data: { name: "University" } })).json();
  const thesis = await (
    await request.post("/api/v1/categories", { data: { name: "Thesis", parent_id: university.id } })
  ).json();
  for (const data of [
    { title: "Write the thesis", effort: 40, deadline: { type: "hard", date: inDays(7) }, category_id: university.id },
    { title: "Sign up for the exam", effort: 0.0833, deadline: { type: "hard", date: inDays(2) }, category_id: university.id },
    { title: "Read the papers", effort: 6, category_id: university.id },
  ]) {
    await request.post("/api/v1/tasks", { data });
  }
  const figures = await (
    await request.post("/api/v1/tasks", { data: { title: "Make the figures readable", effort: 2, category_id: thesis.id } })
  ).json();
  await request.post(`/api/v1/tasks/${figures.id}/place`, { data: { type: "first" } });
  await request.delete("/api/v1/session");
  const shoot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage: true });
  };

  await test.step("Next up is home, and counts calendar days until free time is set", async () => {
    await logIn(page, username);
    await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
    await expect(page.getByText("Ranked by calendar days until you set your free time.")).toBeVisible();
    await expect.poll(() => titles(page)).toEqual(["Write the thesis", "Sign up for the exam"]);
    await page.getByRole("link", { name: "set your free time" }).click();
  });

  await test.step("set 2 h a day of free time", async () => {
    await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
    await page.getByRole("radio", { name: "Every day" }).check();
    await expect(page.getByRole("textbox", { name: "Hours a day" })).toHaveValue("2");
    await expect(page.getByText("14 h a week.")).toBeVisible();
    await expect(page.getByText("Saved. Next up now ranks by your free time.")).toBeVisible();
    await shoot("free-time");
  });

  await test.step("the 40 h task ranks first, and its math says why", async () => {
    await page.goto("/");
    await expect.poll(() => titles(page)).toEqual(["Write the thesis", "Sign up for the exam"]);
    await expect(page.getByText("Ranked by calendar days")).toHaveCount(0);
    await selectTask(page, "Write the thesis");
    const row = page.locator(".task-list-row.is-selected");
    // the sign-up is due first, and takes its 5 minutes of the 16 h
    await expect(row.locator(".task-list-why")).toContainText("Needs 40 h, and you’re free 15 h 55 min before");
    await row.getByRole("button", { name: "Why first?" }).click();
    const math = row.locator(".why");
    await expect(math).toContainText("How it ranks");
    await expect(math).toContainText("Earlier deadlines take 5 min of that free time.");
    await expect(math.locator(".why-row").filter({ hasText: "Pressure: left ÷ free" })).toContainText("2.5");
    await expect(math.locator(".why-row").filter({ hasText: "Hard deadline" })).toContainText("× 1.5");
    await expect(math.locator(".why-row.is-result")).toContainText("3.75");
    await expect(math).toContainText("First, above Sign up for the exam");
    await row.getByRole("button", { name: "Hide the math" }).click();
    await expect(math).toHaveCount(0);
  });

  await test.step("I have 15 minutes", async () => {
    await page.getByRole("button", { name: "I have 15 min" }).click();
    await expect(page).toHaveURL(/available=15/);
    await expect(page.getByText("Showing what fits in 15 min.")).toBeVisible();
    await expect.poll(() => titles(page)).toEqual(["Sign up for the exam"]);
    await shoot("next-up-15-min");
    await page.getByRole("button", { name: "Any length" }).click();
    await expect.poll(() => titles(page)).toEqual(["Write the thesis", "Sign up for the exam"]);
    await shoot("next-up");
  });

  await test.step("a day off leaves less free time before the deadline", async () => {
    await page.goto("/settings");
    await page.getByLabel("From").fill(inDays(1));
    await page.getByLabel("Hours", { exact: true }).fill("0");
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await expect(page.locator(".free-time-override")).toContainText("off");
    await expect(page.getByText("Saved. Next up now ranks by your free time.")).toBeVisible();
    await page.goto("/");
    await selectTask(page, "Write the thesis");
    await expect(page.locator(".task-list-row.is-selected .task-list-why")).toContainText("you’re free 13 h 55 min before");
  });

  await test.step("Whenever merges the orders, Unranked last", async () => {
    await page.goto("/whenever");
    await expect(page.getByRole("heading", { level: 1, name: "Whenever" })).toBeVisible();
    await expect(page.getByText("1 in an order and 1 waiting in Unranked")).toBeVisible();
    await expect.poll(() => titles(page)).toEqual(["Make the figures readable", "Read the papers"]);
    await selectTask(page, "Make the figures readable");
    await expect(page.locator(".task-list-row.is-selected .task-list-why")).toHaveText("Number 1 in Thesis’s order.");
  });

  await test.step("the rail beside Next up shows the Unranked task under its own label", async () => {
    await page.goto("/");
    const rail = page.locator(".rail:has(#whenever-rail)");
    await expect(rail.locator(".rail-title")).toHaveText(["Make the figures readable", "Read the papers"]);
    await expect(rail.locator(".rail-subheading")).toHaveText("Unranked");
    await expect(rail.locator(".rail-list").last().locator(".rail-title")).toHaveText("Read the papers");
  });

  await test.step("Quick wins, once turned on", async () => {
    await page.goto("/settings");
    await page.getByRole("checkbox", { name: "Show a Quick wins list" }).check();
    await expect(page.getByText("Saved. Quick wins lists tasks up to 30 min.")).toBeVisible();
    await page.goto("/");
    await page.getByRole("main").getByRole("link", { name: "Quick wins" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Quick wins" })).toBeVisible();
    await expect.poll(() => titles(page)).toEqual(["Sign up for the exam"]);
  });

  await test.step("a parent category's merged list", async () => {
    await openCategory(page, "University");
    await page.getByRole("button", { name: "With sub-categories" }).click();
    await expect(page.locator('[data-section="ordered"]')).toContainText("Make the figures readable");
    await expect(page.locator('[data-section="ordered"] .task-list-cat')).toHaveText(["Thesis"]);
    await expect(page.getByRole("button", { name: "Move Make the figures readable" })).toHaveCount(0);
    await selectTask(page, "Make the figures readable");
    await expect(page.getByRole("link", { name: "Change the order in Thesis" })).toBeVisible();
    await shoot("merged");
  });
});

// GitHub #4: the overdue line names how many tasks have a deadline, the figure before the task's
// name filled in rather than left as `{{ count }}`.
test("Next up's line counts the tasks when one is overdue", async ({ page, request }) => {
  const username = await createUser(request, "overdue");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const rent = await (
    await request.post("/api/v1/tasks", { data: { title: "Pay the rent", deadline: { type: "hard", date: inDays(-1) } } })
  ).json();
  await request.post("/api/v1/tasks", { data: { title: "Book the dentist", deadline: { type: "hard", date: inDays(5) } } });
  await logIn(page, username);
  const lede = page.locator(".page-head-lede");

  await expect(lede).toContainText("2 tasks with a deadline. Pay the rent was due yesterday.");
  await expect(lede.locator("b")).toHaveText("Pay the rent");

  await page.request.patch(`/api/v1/tasks/${rent.id}`, { data: { deadline: { type: "hard", date: inDays(-3) } } });
  await page.reload();
  await expect(lede).toContainText("2 tasks with a deadline. Pay the rent was due 3 days ago.");
  await expect(lede).not.toContainText("{{");
});
