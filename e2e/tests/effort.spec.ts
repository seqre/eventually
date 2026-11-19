import { expect, test, type Page } from "@playwright/test";

import { createUser, logIn, openCategories, openCategory, selectTask } from "./helpers";

// M2b: the M2a scenario in the browser, with the task typed into the quick-add box. A 10 h task
// with a soft deadline "next week" is quick-added, two 1 h check-ins leave 8 h remaining and 2 h
// spent, and a task with a future start date stays out of the list, under "Not started yet".

/** Logs `duration` on the selected task with "Worked on it". */
async function workedOnIt(page: Page, duration: string) {
  await page.getByRole("button", { name: "Worked on it" }).click();
  await page.getByRole("group", { name: "How long did you work on it?" }).getByRole("button", { name: duration, exact: true }).click();
}

test("a user estimates work and logs it in the browser", async ({ page, request }) => {
  const username = await createUser(request, "effort");
  const row = (title: string) => page.getByRole("listitem").filter({ hasText: title });

  await test.step("log in and create University → Thesis", async () => {
    await logIn(page, username, "/inbox");
    await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
    await openCategories(page);
    await page.getByLabel("Name").fill("University");
    await page.getByRole("button", { name: "Add category" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Added University." })).toBeVisible();
    await page.getByLabel("Name").fill("Thesis");
    await page.getByLabel("Inside").selectOption({ label: "University" });
    await page.getByRole("button", { name: "Add category" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Added Thesis." })).toBeVisible();
  });

  await test.step("quick-add sees what it would add before adding it", async () => {
    await openCategory(page, "Thesis");
    const quickAdd = page.getByPlaceholder("Add a task to Thesis…");
    const preview = page.locator(".category-add .quick-add-preview");

    await quickAdd.fill("Draft chapter 3 #nowhere");
    await expect(preview).toContainText(/no category #nowhere/);
    await quickAdd.press("Enter");
    await expect(page.getByText("Nothing here yet.")).toBeVisible();

    await quickAdd.fill("Draft chapter 3 ~10h next week");
    await expect(preview).toContainText("Draft chapter 3");
    await expect(preview).toContainText("Thesis");
    await expect(preview).toContainText("10 h");
    await expect(preview.locator(".soft")).toHaveText("next week");
    await quickAdd.press("Enter");

    await expect(page.getByText("1 open task. About 10 h of work left.")).toBeVisible();
    await expect(row("Draft chapter 3")).toContainText("next week");
    await expect(row("Draft chapter 3").locator(".soft")).toHaveText("next week");
    await expect(row("Draft chapter 3")).toContainText("10 h");
    await expect(quickAdd).toHaveValue("");
  });

  await test.step("two 1 h check-ins leave 8 h of 10 h, 2 h spent", async () => {
    await selectTask(page, "Draft chapter 3");
    await expect(row("Draft chapter 3")).toContainText("10 h left of 10 h, nothing logged yet.");

    await workedOnIt(page, "1 h");
    await expect(row("Draft chapter 3").getByRole("status")).toHaveText(/Logged 1 h\. 9 h left\./);
    await expect(row("Draft chapter 3").getByRole("button", { name: "Undo" })).toBeFocused();

    await workedOnIt(page, "1 h");
    await expect(row("Draft chapter 3").getByRole("status")).toHaveText(/Logged 1 h\. 8 h left\./);
    await expect(page.getByText("About 8 h of work left.")).toBeVisible();
  });

  await test.step("the task page shows the figures and the log", async () => {
    await page.getByRole("link", { name: "Edit Draft chapter 3" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Draft chapter 3" })).toBeVisible();
    const figures = page.locator(".effort-figures");
    await expect(figures).toContainText("8 hleft");
    await expect(figures).toContainText("2 hspent");
    await expect(figures).toContainText("10 hestimated");
    await expect(page.getByText("2 times, 2 h")).toBeVisible();
    await expect(page.getByRole("button", { name: /^Undo the check-in/ })).toHaveCount(1);
    await expect(page.getByRole("radio", { name: "next week" })).toBeChecked();

    // undoing the latest gives its hour back; logging it again here takes it off again
    await page.getByRole("button", { name: /^Undo the check-in/ }).click();
    await expect(figures).toContainText("9 hleft");
    await expect(page.getByText("1 time, 1 h")).toBeVisible();
    await workedOnIt(page, "1 h");
    await expect(page.getByRole("status").filter({ hasText: /Logged 1 h\. 8 h left\./ })).toBeVisible();
    await expect(figures).toContainText("8 hleft");
    await expect(page.getByText("2 times, 2 h")).toBeVisible();
  });

  await test.step("the estimate and what's left can be changed", async () => {
    await page.getByLabel("Left in hours").fill("6");
    await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
    await page.getByRole("link", { name: "Back to Thesis" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Thesis" })).toBeVisible();
    await expect(row("Draft chapter 3")).toContainText("6 h");
  });

  await test.step("a task that starts later waits under Not started yet", async () => {
    const later = page.getByRole("region", { name: "Not started yet" });
    const quickAdd = page.getByPlaceholder("Add a task to Thesis…");
    await quickAdd.fill("Plan the defence ~2h from next month");
    await expect(page.locator(".category-add .quick-add-preview")).toContainText("Starts");
    await quickAdd.press("Enter");
    await expect(later.getByRole("listitem").filter({ hasText: "Plan the defence" })).toContainText("starts");
    await expect(page.locator("main .task-list:not(.is-section) .task-list-row", { hasText: "Plan the defence" })).toHaveCount(0);
    await expect(page.getByText("1 open task.")).toBeVisible();

    // and on its own too
    await page.getByRole("button", { name: "Not started yet" }).click();
    await expect(page).toHaveURL(/\?show=upcoming$/);
    await expect(page.getByText("1 task that starts later.")).toBeVisible();
    await expect(row("Plan the defence")).toContainText("starts");
    await page.getByRole("link", { name: "Back to the open tasks" }).click();
    await expect(page.getByText("1 open task.")).toBeVisible();
  });

  await test.step("an unestimated task is marked", async () => {
    await page.getByPlaceholder("Add a task to Thesis…").fill("Email the supervisor");
    await expect(page.locator(".category-add .quick-add-preview")).toContainText("no estimate");
    await page.getByPlaceholder("Add a task to Thesis…").press("Enter");
    await expect(row("Email the supervisor").locator(".tag")).toHaveText("no estimate");
    await expect(page.getByText("2 open tasks. About 6 h of work left. One has no estimate.")).toBeVisible();
  });

  await test.step("a soft deadline can be picked on the task page", async () => {
    await selectTask(page, "Email the supervisor");
    await page.getByRole("link", { name: "Edit Email the supervisor" }).click();
    await page.getByRole("radio", { name: "Soft" }).check();
    await page.getByRole("radio", { name: "tomorrow" }).check();
    await expect(page.locator(".form-resolved")).toContainText("tomorrow");
    await page.getByRole("radio", { name: "30 min" }).check();
    await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
    await page.getByRole("link", { name: "Back to Thesis" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Thesis" })).toBeVisible();
    await expect(row("Email the supervisor").locator(".soft")).toHaveText("tomorrow");
    await expect(row("Email the supervisor")).toContainText("30 min");
  });
});

test("the time worked can be written the way quick-add writes an effort", async ({ page, request }) => {
  const username = await createUser(request, "other-time");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  await request.post("/api/v1/tasks", { data: { title: "Read the paper", effort: 10 } });
  const row = page.getByRole("listitem").filter({ hasText: "Read the paper" });
  await logIn(page, username, "/inbox");
  await selectTask(page, "Read the paper");
  await page.getByRole("button", { name: "Worked on it" }).click();
  await page.getByRole("button", { name: "Other…" }).click();
  const field = page.getByRole("textbox", { name: "Time worked" });
  await expect(field).toBeFocused();
  await expect(field).toHaveAttribute("placeholder", "1h30m");

  await test.step("text it can't read says how to write it", async () => {
    await field.fill("soon");
    await field.press("Enter");
    await expect(page.getByRole("alert")).toHaveText("Write the time like 45m or 1h30m, or as hours, like 1.5.");
    await expect(field).toHaveAttribute("aria-invalid", "true");
  });

  await test.step("1h30m is logged as an hour and a half", async () => {
    await field.fill("1h30m");
    await field.press("Enter");
    await expect(row.getByRole("status")).toHaveText(/Logged 1 h 30 min\. 8 h 30 min left\./);
  });

  await test.step("45m and bare hours work too", async () => {
    for (const [typed, logged, left] of [["45m", "45 min", "7 h 45 min"], ["0.25", "15 min", "7 h 30 min"]]) {
      await page.getByRole("button", { name: "Worked on it" }).click();
      await page.getByRole("button", { name: "Other…" }).click();
      await field.fill(typed);
      await page.getByRole("button", { name: "Log it" }).click();
      await expect(row.getByRole("status")).toHaveText(new RegExp(`Logged ${logged}\\. ${left} left\\.`));
    }
  });
});
