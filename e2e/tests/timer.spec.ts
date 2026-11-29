import { expect, test, type Page } from "@playwright/test";
import { createUser, logIn, selectTask } from "./helpers";

// The timer for the work on a task (T5): started from a task's actions, shown beside its title
// and in the sidebar (under the top bar on a phone), paused and resumed, and logged through the
// chooser once it stops, with what it measured to correct.

const row = (page: Page, title: string) => page.locator(".task-list-row").filter({ hasText: title });
const panel = (page: Page) => page.getByRole("region", { name: "Timer" });

async function addTasks(page: Page, ...tasks: object[]): Promise<number[]> {
  const ids = [];
  for (const data of tasks) {
    const created = await page.request.post("/api/v1/tasks", { data });
    ids.push(((await created.json()) as { id: number }).id);
  }
  await page.reload();
  return ids;
}

async function timer(page: Page) {
  const response = await page.request.get("/api/v1/me/timer");
  return (await response.json()) as { task_id: number; running: boolean } | null;
}

async function checkIns(page: Page, id: number) {
  const response = await page.request.get(`/api/v1/tasks/${id}/check-ins`);
  return (await response.json()) as { duration: number | null }[];
}

test("a timer is started on a task, paused, and logged as corrected", async ({ page }) => {
  const username = await createUser(page.request, "timer");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const [essay] = await addTasks(page, { title: "Write the essay", effort: 4 });

  await test.step("Start timer puts its time beside the title and on every page", async () => {
    await selectTask(page, "Write the essay");
    await page.getByRole("button", { name: "Start timer" }).click();
    await expect(row(page, "Write the essay").locator(".timer-mark")).toContainText(/0:00:0\d/);
    await expect(panel(page)).toContainText("Write the essay");
    await expect(panel(page).getByRole("timer")).toContainText(/0:00:\d\d/);
    expect(await timer(page)).toMatchObject({ task_id: essay, running: true });
    await page.screenshot({ path: test.info().outputPath(`running-${test.info().project.name}.png`) });
  });

  await test.step("Pause and Resume, from the timer itself", async () => {
    await panel(page).getByRole("button", { name: "Pause" }).click();
    await expect(panel(page)).toContainText("paused");
    await expect(row(page, "Write the essay").locator(".timer-mark")).toContainText("paused");
    expect(await timer(page)).toMatchObject({ running: false });
    await panel(page).getByRole("button", { name: "Resume" }).click();
    await expect(panel(page)).not.toContainText("paused");
  });

  await test.step("Stop opens the chooser with what it measured, to correct and log", async () => {
    const note = row(page, "Write the essay");
    await note.getByRole("button", { name: "Stop" }).click();
    const field = note.getByLabel("Time worked");
    await expect(field).toHaveValue("1m");
    await expect(note.getByRole("button", { name: "30 min", exact: true })).toHaveCount(0);
    await page.screenshot({ path: test.info().outputPath(`stopping-${test.info().project.name}.png`) });
    await field.fill("45m");
    await field.press("Enter");
    await expect(note).toContainText("Logged 45 min.");
    await expect(panel(page)).toHaveCount(0);
    await expect(note.locator(".timer-mark")).toHaveCount(0);
    expect(await timer(page)).toBeNull();
    const [latest] = await checkIns(page, essay);
    expect(latest.duration).toBe(0.75);
  });
});

test("starting a timer on another task ends the one that's on first", async ({ page }) => {
  const username = await createUser(page.request, "timer-switch");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const [slides, report] = await addTasks(page, { title: "Make the slides" }, { title: "Send the report" });
  await selectTask(page, "Make the slides");
  await page.getByRole("button", { name: "Start timer" }).click();
  await expect(panel(page)).toContainText("Make the slides");

  await selectTask(page, "Send the report");
  await row(page, "Send the report").getByRole("button", { name: "Start timer" }).click();
  const question = page.getByRole("group", { name: "The timer is on another task" });
  await expect(question).toContainText("The timer is on Make the slides, 1 min.");
  await question.getByRole("button", { name: "Log it and start" }).click();
  await expect(panel(page)).toContainText("Send the report");
  expect(await timer(page)).toMatchObject({ task_id: report, running: true });
  const [logged] = await checkIns(page, slides);
  expect(logged.duration).toBeCloseTo(1 / 60);

  await test.step("the timer's own Stop can discard it", async () => {
    await panel(page).getByRole("button", { name: "Stop" }).click();
    await panel(page).getByRole("button", { name: "Discard" }).click();
    await expect(panel(page)).toHaveCount(0);
    expect(await timer(page)).toBeNull();
    expect(await checkIns(page, report)).toEqual([]);
  });
});

test("completing the task the timer is on offers what it measured", async ({ page }) => {
  const username = await createUser(page.request, "timer-done");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const [errand] = await addTasks(page, { title: "Post the letter" });
  await selectTask(page, "Post the letter");
  await page.getByRole("button", { name: "Start timer" }).click();
  await expect(panel(page)).toContainText("Post the letter");

  await row(page, "Post the letter").getByRole("button", { name: "Complete", exact: true }).click();
  const line = page.locator(".closed-line");
  await expect(line).toContainText("Post the letter");
  await expect(line.getByLabel("Time worked")).toHaveValue("1m");
  // completing paused it, and it can only be logged or discarded now
  await expect(panel(page)).toContainText("paused");
  await expect(panel(page).getByRole("button", { name: "Resume" })).toHaveCount(0);
  await line.getByLabel("Time worked").fill("20m");
  await line.getByRole("button", { name: "Log it" }).click();
  await expect(line).toContainText("Logged 20 min");
  await expect(panel(page)).toHaveCount(0);
  const [logged] = await checkIns(page, errand);
  expect(logged.duration).toBeCloseTo(20 / 60);
});

/** A day `back` days ago in the test users' time zone, as `YYYY-MM-DD`. */
function daysAgo(back: number): string {
  return new Date(Date.now() - back * 86_400_000).toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
}

/** The day `at` falls on in the test users' time zone. */
function dayOf(at: string): string {
  return new Date(at).toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
}

async function task(page: Page, id: number) {
  const response = await page.request.get(`/api/v1/tasks/${id}`);
  return (await response.json()) as { state: string; closed: string | null };
}

test("the timer's work is logged and its task completed in one go, and Undo takes both back", async ({ page }) => {
  const username = await createUser(page.request, "timer-complete");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const [essay] = await addTasks(page, { title: "Write the essay", effort: 2 });
  await selectTask(page, "Write the essay");
  await page.getByRole("button", { name: "Start timer" }).click();
  await expect(panel(page)).toContainText("Write the essay");
  const line = page.locator(".closed-line");

  await test.step("Log it and complete, for yesterday, from the timer itself", async () => {
    await panel(page).getByRole("button", { name: "Stop" }).click();
    await panel(page).getByRole("group", { name: "The day the work was done" }).getByRole("button", { name: "Yesterday" }).click();
    await panel(page).getByLabel("Time worked").fill("1h20m");
    await page.screenshot({ path: test.info().outputPath(`log-and-complete-${test.info().project.name}.png`) });
    await panel(page).getByRole("button", { name: "Log it and complete" }).click();
    await expect(line).toContainText("Completed Write the essay.");
    await expect(line).toContainText("It counts for yesterday.");
    await expect(line).toContainText("Logged 1 h 20 min.");
    // the time is logged, so the line doesn't ask how long it took
    await expect(line.getByLabel("Time worked")).toHaveCount(0);
    await expect(panel(page)).toHaveCount(0);
    await expect(row(page, "Write the essay")).toHaveCount(0);
    expect(await timer(page)).toBeNull();
    const closed = await task(page, essay);
    expect(closed.state).toBe("completed");
    expect(dayOf(closed.closed!)).toBe(daysAgo(1));
    const checkInsNow = (await (await page.request.get(`/api/v1/tasks/${essay}/check-ins`)).json()) as { at: string; duration: number }[];
    expect(checkInsNow).toHaveLength(1);
    expect(checkInsNow[0].duration).toBeCloseTo(80 / 60);
    expect(dayOf(checkInsNow[0].at)).toBe(daysAgo(1));
  });

  await test.step("Undo reopens the task and takes the work back with it", async () => {
    await line.getByRole("button", { name: "Undo" }).click();
    await expect(line).toContainText("Write the essay is open again.");
    await expect(row(page, "Write the essay")).toBeVisible();
    expect((await task(page, essay)).state).toBe("open");
    expect(await checkIns(page, essay)).toEqual([]);
  });
});

test("Log it and complete on the task page goes back to its list", async ({ page }) => {
  const username = await createUser(page.request, "timer-complete-page");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const [letter] = await addTasks(page, { title: "Post the letter" });
  await page.goto(`/tasks/${letter}`);
  await expect(page.getByRole("heading", { level: 1, name: "Post the letter" })).toBeVisible();
  await page.getByRole("button", { name: "Start timer" }).click();
  await expect(panel(page)).toContainText("Post the letter");

  const effort = page.locator(".effort-act");
  await effort.getByRole("button", { name: "Stop" }).click();
  await effort.getByLabel("Time worked").fill("25m");
  await effort.getByRole("button", { name: "Log it and complete" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const line = page.locator(".closed-line");
  await expect(line).toContainText("Completed Post the letter.");
  await expect(line).toContainText("Logged 25 min.");
  expect(await timer(page)).toBeNull();
  expect((await task(page, letter)).state).toBe("completed");
  const [logged] = await checkIns(page, letter);
  expect(logged.duration).toBeCloseTo(25 / 60);
});

test("a paused timer on a completed task can't complete it again", async ({ page }) => {
  const username = await createUser(page.request, "timer-complete-closed");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  await addTasks(page, { title: "Water the plants" });
  await selectTask(page, "Water the plants");
  await page.getByRole("button", { name: "Start timer" }).click();
  await expect(panel(page)).toContainText("Water the plants");
  await row(page, "Water the plants").getByRole("button", { name: "Complete", exact: true }).click();
  await expect(panel(page)).toContainText("paused");
  await panel(page).getByRole("button", { name: "Stop" }).click();
  await expect(panel(page).getByLabel("Time worked")).toBeVisible();
  await expect(panel(page).getByRole("button", { name: "Log it and complete" })).toHaveCount(0);
});
