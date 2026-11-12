import { expect, test, type Page } from "@playwright/test";
import { createUser, logIn, selectTask } from "./helpers";

// Work and closes on an earlier day: "Worked on it" can say the work was done yesterday or on
// another day (T5), and the line after closing a task can move it to the day it was really closed,
// with the time logged in it (K9).

/** A day `back` days ago in the test users' time zone, as `YYYY-MM-DD`. */
function daysAgo(back: number): string {
  return new Date(Date.now() - back * 86_400_000).toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
}

/** The day `at` falls on in the test users' time zone. */
function dayOf(at: string): string {
  return new Date(at).toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
}

const row = (page: Page, title: string) => page.locator(".task-list-row").filter({ hasText: title });

async function addTasks(page: Page, ...tasks: object[]): Promise<number[]> {
  const ids = [];
  for (const data of tasks) {
    const created = await page.request.post("/api/v1/tasks", { data });
    ids.push(((await created.json()) as { id: number }).id);
  }
  await page.reload();
  return ids;
}

async function checkIns(page: Page, id: number) {
  const response = await page.request.get(`/api/v1/tasks/${id}/check-ins`);
  return (await response.json()) as { at: string; duration: number | null }[];
}

test("work logged for yesterday or another day counts for that day", async ({ page }) => {
  const username = await createUser(page.request, "earlier");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const [essay] = await addTasks(page, { title: "Write the essay", effort: 4 });
  const days = page.getByRole("group", { name: "The day the work was done" });

  await test.step("Today is picked until another day is", async () => {
    await selectTask(page, "Write the essay");
    await page.getByRole("button", { name: "Worked on it" }).click();
    await expect(days.getByRole("button", { name: "Today" })).toHaveAttribute("aria-pressed", "true");
    await page.screenshot({ path: test.info().outputPath(`day-row-${test.info().project.name}.png`) });
  });

  await test.step("yesterday's work is logged for yesterday", async () => {
    await days.getByRole("button", { name: "Yesterday" }).click();
    await expect(days.getByRole("button", { name: "Yesterday" })).toHaveAttribute("aria-pressed", "true");
    await page.getByRole("group", { name: "How long did you work on it?" }).getByRole("button", { name: "2 h", exact: true }).click();
    await expect(row(page, "Write the essay")).toContainText("Logged 2 h.");
    await expect(row(page, "Write the essay")).toContainText("It counts for yesterday.");
    const [latest] = await checkIns(page, essay);
    expect(dayOf(latest.at)).toBe(daysAgo(1));
  });

  await test.step("another day is picked in a date field", async () => {
    await page.getByRole("button", { name: "Worked on it" }).click();
    await days.getByRole("button", { name: "Other day…" }).click();
    await days.getByLabel("The day").fill(daysAgo(3));
    await page.getByRole("group", { name: "How long did you work on it?" }).getByRole("button", { name: "30 min", exact: true }).click();
    await expect(row(page, "Write the essay")).toContainText("Logged 30 min.");
    await expect(row(page, "Write the essay")).toContainText("It counts for");
    const [latest] = await checkIns(page, essay);
    expect(dayOf(latest.at)).toBe(daysAgo(3));
  });
});

test("the line after closing moves the task to the day it was closed", async ({ page }) => {
  const username = await createUser(page.request, "earlier-close");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const [report] = await addTasks(page, { title: "Send the report", effort: 2 });
  const line = page.locator(".closed-line");
  const days = line.getByRole("group", { name: "The day it was closed" });
  const closedDay = async () => {
    const task = (await (await page.request.get(`/api/v1/tasks/${report}`)).json()) as { closed: string };
    return dayOf(task.closed);
  };

  await test.step("closed today, it asks whether it was earlier", async () => {
    await page.getByRole("button", { name: "Complete Send the report" }).click();
    await expect(line).toContainText("Completed Send the report.");
    await expect(days.getByRole("button", { name: "Today" })).toHaveCount(0);
    await page.screenshot({ path: test.info().outputPath(`closed-day-${test.info().project.name}.png`) });
  });

  await test.step("Yesterday moves it, and how long it took goes on that day too", async () => {
    await days.getByRole("button", { name: "Yesterday" }).click();
    await expect(line).toContainText("It counts for yesterday.");
    expect(await closedDay()).toBe(daysAgo(1));
    await line.getByRole("button", { name: "1 h", exact: true }).click();
    await expect(line).toContainText("Logged 1 h.");
    const [logged] = await checkIns(page, report);
    expect(dayOf(logged.at)).toBe(daysAgo(1));
  });

  await test.step("Today takes it back, with the time logged", async () => {
    await days.getByRole("button", { name: "Today" }).click();
    await expect(line).not.toContainText("It counts for");
    await expect(line).toContainText("Logged 1 h.");
    expect(await closedDay()).toBe(daysAgo(0));
    const logged = await checkIns(page, report);
    expect(logged).toHaveLength(1);
    expect(dayOf(logged[0].at)).toBe(daysAgo(0));
  });

  await test.step("the history says the day was moved", async () => {
    await days.getByRole("button", { name: "Yesterday" }).click();
    await expect(line).toContainText("It counts for yesterday.");
    await page.goto(`/tasks/${report}`);
    // the time logged in the line moved with it, so it was logged again after
    const entry = page
      .locator(".task-history .history-entry")
      .filter({ hasText: "You moved the day Send the report was closed." })
      .first();
    await expect(entry).toContainText("Closed");
  });
});
