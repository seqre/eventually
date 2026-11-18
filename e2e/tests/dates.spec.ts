import { expect, test, type Page } from "@playwright/test";
import { createUser, logIn } from "./helpers";

// Dates and lists: a soft deadline in a month picked from a list or written in quick-add (T9,
// A5), Next up keeping the tasks due more than two months away under a line of their own (P7),
// and a day that ends after midnight (S8).

/** The first day of the month `ahead` months from now, as `YYYY-MM-DD`. */
function firstOfMonth(ahead: number): string {
  const date = new Date();
  return new Date(date.getFullYear(), date.getMonth() + ahead, 1).toLocaleDateString("sv-SE");
}

/** The day `ahead` days from now, as `YYYY-MM-DD`. */
function daysAhead(ahead: number): string {
  return new Date(Date.now() + ahead * 86_400_000).toLocaleDateString("sv-SE");
}

async function addTask(page: Page, data: object): Promise<number> {
  const created = await page.request.post("/api/v1/tasks", { data });
  expect(created.status()).toBe(201);
  return ((await created.json()) as { id: number }).id;
}

async function deadlineOf(page: Page, id: number) {
  const task = (await (await page.request.get(`/api/v1/tasks/${id}`)).json()) as { deadline: object | null };
  return task.deadline;
}

test("a soft deadline in a month further out", async ({ page }) => {
  const username = await createUser(page.request, "month");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const month = firstOfMonth(4);

  await test.step("quick-add understands in and a month's name", async () => {
    const name = new Date(`${month}T12:00:00`).toLocaleDateString("en-GB", { month: "long" });
    const quickAdd = page.getByPlaceholder("Add a task to Inbox…");
    await quickAdd.fill(`Book the flights in ${name.toLowerCase()}`);
    await quickAdd.press("Enter");
    const row = page.locator(".task-list-row").filter({ hasText: "Book the flights" });
    await expect(row).toContainText(`in ${name}`);
  });

  await test.step("the task page picks a month from a list", async () => {
    const id = await addTask(page, { title: "Renew the passport" });
    await page.goto(`/tasks/${id}`);
    await expect(page.getByRole("heading", { level: 1, name: "Renew the passport" })).toBeVisible();
    await page.getByRole("radio", { name: "Soft" }).check();
    await page.getByRole("radio", { name: "in a month…" }).check();
    const select = page.getByRole("combobox", { name: "Month" });
    // the first month on offer is the one after next
    await expect(select).toHaveValue(firstOfMonth(2));
    await select.selectOption(month);
    await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
    await expect.poll(() => deadlineOf(page, id)).toEqual({ type: "soft", window: "month", start: month });
    await page.screenshot({ path: test.info().outputPath(`month-${test.info().project.name}.png`) });

    // the saved month is picked again when the page opens
    await page.reload();
    await expect(page.getByRole("radio", { name: "in a month…" })).toBeChecked();
    await expect(page.getByRole("combobox", { name: "Month" })).toHaveValue(month);
  });
});

test("Next up keeps the tasks due later under a line of their own", async ({ page }) => {
  const username = await createUser(page.request, "later");
  await logIn(page, username);
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
  const hard = (date: string) => ({ type: "hard", date });
  await addTask(page, { title: "Hand in the essay", effort: 3, deadline: hard(daysAhead(10)) });
  await addTask(page, { title: "Fix the roof", effort: 10, deadline: hard(daysAhead(100)) });
  await addTask(page, { title: "Build a shed", effort: 20, deadline: hard(daysAhead(130)) });
  await page.reload();

  const rows = page.locator(".task-list-row");
  const toggle = page.getByRole("button", { name: "Due later (2)" });
  await expect(rows.filter({ hasText: "Hand in the essay" })).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(rows.filter({ hasText: "Fix the roof" })).toHaveCount(0);

  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  const later = page.getByRole("region", { name: "Due later" });
  await expect(later.locator(".task-list-row")).toHaveCount(2);
  // ranked by pressure as everywhere: 20 h in 130 days before 10 h in 100
  await expect(later.locator(".task-list-row").first()).toContainText("Build a shed");
  await expect(later.locator(".task-list-row").last()).toContainText("Fix the roof");
  // numbered on from the list above
  await expect(later.locator(".task-list-rank").first()).toHaveText("2");
  await page.screenshot({ path: test.info().outputPath(`due-later-${test.info().project.name}.png`) });

  await toggle.click();
  await expect(later).toHaveCount(0);
});

test("the day can end after midnight", async ({ page }) => {
  const username = await createUser(page.request, "day-end");
  await logIn(page, username, "/settings");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();

  const field = page.getByLabel("Your day ends at");
  await expect(field).toHaveValue("0");
  await field.selectOption("3");
  await expect(page.getByRole("status").filter({ hasText: "Saved." })).toContainText(/and end at 0?3:00/);
  const me = (await (await page.request.get("/api/v1/me")).json()) as { day_end: number };
  expect(me.day_end).toBe(3);
  await page.screenshot({ path: test.info().outputPath(`day-end-${test.info().project.name}.png`) });

  await page.reload();
  await expect(page.getByLabel("Your day ends at")).toHaveValue("3");
});
