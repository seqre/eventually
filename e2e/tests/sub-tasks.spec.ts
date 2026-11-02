import { expect, test, type Page } from "@playwright/test";

import { createUser, logIn, selectTask } from "./helpers";

// M5b: the M5a scenario in the browser. "Thesis" is estimated at 20 h and gets two chapters of 6 h
// and 4 h, the parent still has 20 h left, it has no "Worked on it", the chapters follow it in Next
// up, and completing it asks first and then completes them too. On the way, a task becomes a
// sub-task through "Part of", and a sub-task gets one of its own from its row.

/** A date `days` from today in Warsaw, the test users' time zone, as `YYYY-MM-DD`. */
function inDays(days: number): string {
  const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

/** The titles of the list's rows, top to bottom, sub-tasks marked by how deep they are. */
const rows = (page: Page) => page.locator("main .task-list-row").evaluateAll((rows) =>
  rows.map((row) => {
    const title = row.querySelector(".task-list-title")?.firstChild?.textContent ?? "";
    const depth = Number((row as HTMLElement).style.getPropertyValue("--depth") || 0);
    return `${"> ".repeat(depth)}${title}`;
  }));

test("sub-tasks split a task and close with it", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "sub-tasks");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const university = await (await request.post("/api/v1/categories", { data: { name: "University" } })).json();
  const thesis = await (
    await request.post("/api/v1/tasks", {
      data: { title: "Thesis", effort: 20, deadline: { type: "hard", date: inDays(23) }, category_id: university.id },
    })
  ).json();
  const abstract = await (
    await request.post("/api/v1/tasks", { data: { title: "Write the abstract", effort: 1, category_id: university.id } })
  ).json();
  await request.delete("/api/v1/session");
  const shoot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage: true });
  };

  await test.step("add two chapters on the task page", async () => {
    await logIn(page, username, `/tasks/${thesis.id}`);
    const add = page.getByRole("textbox", { name: "Add a sub-task…" });
    await add.fill("Chapter 1 ~6h");
    await expect(page.locator(".sub-tasks .quick-add-preview")).toContainText("Part of");
    await add.press("Enter");
    await expect(page.locator(".sub-tasks .task-list-row")).toHaveCount(1);
    await add.fill("Chapter 2 ~4h");
    await add.press("Enter");
    await expect(page.locator(".sub-tasks .task-list-row")).toHaveCount(2);
    // 6 + 4 + the 10 h not split off yet (T6)
    await expect(page.locator(".effort-figure").first()).toContainText("20 h");
    await expect(page.locator(".effort-split")).toContainText("10 h of the estimate is split into sub-tasks");
    await expect(page.getByRole("button", { name: "Worked on it" })).toHaveCount(0);
    await shoot("parent");
  });

  await test.step("a task becomes a sub-task through Part of", async () => {
    await page.goto(`/tasks/${abstract.id}`);
    const partOf = page.getByRole("combobox", { name: "Part of" });
    await partOf.fill("thes");
    await expect(page.getByRole("option", { name: /Thesis/ })).toBeVisible();
    await page.getByRole("option", { name: /Thesis/ }).click();
    await expect(page.getByText("It goes where Thesis is.")).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
    await page.getByRole("link", { name: "Back to University" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "University" })).toBeVisible();
    await expect.poll(() => rows(page)).toEqual(["Thesis", "> Chapter 1", "> Chapter 2", "> Write the abstract"]);
  });

  await test.step("a sub-task gets one of its own from its row", async () => {
    await selectTask(page, "Chapter 2");
    await page.locator(".task-list-row.is-selected").getByRole("button", { name: "Add a sub-task" }).click();
    const field = page.getByRole("textbox", { name: "Add a sub-task to Chapter 2…" });
    await expect(field).toBeFocused();
    await field.fill("Find the sources ~1h");
    await field.press("Enter");
    await expect.poll(() => rows(page)).toEqual([
      "Thesis", "> Chapter 1", "> Chapter 2", "> > Find the sources", "> Write the abstract",
    ]);
    await page.keyboard.press("Escape");
    await shoot("nested");
  });

  await test.step("the chapters follow Thesis in Next up, and fold away", async () => {
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
    await expect.poll(() => rows(page)).toEqual([
      "Thesis", "> Chapter 1", "> Chapter 2", "> > Find the sources", "> Write the abstract",
    ]);
    // only the parent is ranked
    await expect(page.locator(".task-list-rank")).toHaveText(["1"]);
    const fold = page.getByRole("button", { name: "3 sub-tasks" });
    await fold.click();
    await expect(fold).toHaveAttribute("aria-expanded", "false");
    await expect.poll(() => rows(page)).toEqual(["Thesis"]);
    // the browser remembers it
    await page.reload();
    await expect.poll(() => rows(page)).toEqual(["Thesis"]);
    await page.getByRole("button", { name: "3 sub-tasks" }).click();
    await expect.poll(() => rows(page)).toHaveLength(5);
  });

  await test.step("completing Thesis asks first, then completes its sub-tasks too", async () => {
    await selectTask(page, "Thesis");
    const note = page.locator(".task-list-row.is-selected");
    await note.getByRole("button", { name: "Complete", exact: true }).click();
    await expect(note).toContainText("Thesis has 3 open sub-tasks.");
    await shoot("close-question");
    await note.getByRole("button", { name: "Complete them too" }).click();
    await expect(page.getByText("Completed Thesis and its open sub-tasks.")).toBeVisible();
    await expect.poll(() => rows(page)).toEqual([]);
    const response = await page.request.get(`/api/v1/tasks/${thesis.id}/sub-tasks?state=all`);
    const states = (await response.json()).map((task: { state: string }) => task.state);
    expect(states).toEqual(["completed", "completed", "completed", "completed"]);
  });
});
