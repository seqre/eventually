import { expect, test } from "@playwright/test";

import { createUser, logIn, openCategories, openCategory, selectTask } from "./helpers";

// M1b: the M1a scenario, in the browser only. The user creates "University → Course X", adds
// tasks with and without a deadline, completes one, rejects one and sees both as closed, edits
// and moves a task, then deletes University and moves its tasks to the Inbox (K7).

test("a user keeps a task list in the browser", async ({ page, request }, testInfo) => {
  const phone = testInfo.project.name === "phone";
  const username = await createUser(request, "scenario");

  await test.step("log in", async () => {
    await logIn(page, username);
    await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
    await expect(page.getByText("Inbox zero.")).toBeVisible();
  });

  await test.step("set the time zone", async () => {
    await page.getByRole("link", { name: "Settings" }).click();
    await expect(page.getByLabel("Time zone")).toHaveValue("Europe/Warsaw");
    await page.getByLabel("Time zone").selectOption("America/New_York");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("status")).toHaveText("Saved. Your days now follow America/New_York.");
    await page.reload();
    await expect(page.getByLabel("Time zone")).toHaveValue("America/New_York");
  });

  await test.step("create University → Course X", async () => {
    await openCategories(page);
    await page.getByLabel("Name").fill("University");
    await page.getByRole("button", { name: "Add category" }).click();
    await expect(page.getByRole("status")).toHaveText("Added University.");

    await page.getByLabel("Name").fill("Course X");
    await page.getByLabel("Inside").selectOption({ label: "University" });
    await page.getByRole("button", { name: "Add category" }).click();
    await expect(page.getByRole("status")).toHaveText("Added Course X.");
    await expect(page.getByRole("main").getByRole("link", { name: "Course X", exact: true })).toBeVisible();
  });

  await test.step("add tasks with and without a deadline", async () => {
    await openCategory(page, "Course X");
    await expect(page.getByText("In University.")).toBeVisible();

    const quickAdd = page.getByPlaceholder("Add a task to Course X…");
    await quickAdd.fill("Read chapter 1");
    await quickAdd.press("Enter");
    await expect(page.getByText("1 open task.")).toBeVisible();
    await quickAdd.fill("Problem set 4");
    await quickAdd.press("Enter");
    await expect(page.getByText("2 open tasks.")).toBeVisible();

    if (phone) {
      // on a phone, the tab bar's Add opens the full form, set to the category on screen
      await page.getByRole("link", { name: "Add" }).click();
      await expect(page.getByRole("heading", { level: 1, name: "Add a task" })).toBeVisible();
      await expect(page.getByLabel("Category")).toHaveValue(/\d+/);
      await page.getByLabel("Title").fill("Write the essay");
      await page.getByLabel("Hard deadline").fill("2026-12-04");
      await page.getByRole("button", { name: "Add task" }).click();
      await expect(page.getByRole("heading", { level: 1, name: "Course X" })).toBeVisible();
    } else {
      await quickAdd.fill("Write the essay");
      await quickAdd.press("Enter");
    }
    await expect(page.getByText("3 open tasks.")).toBeVisible();

    // a deadline for one added without
    await selectTask(page, "Problem set 4");
    await page.getByRole("link", { name: "Edit Problem set 4" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Task" })).toBeVisible();
    await page.getByLabel("Hard deadline").fill("2026-11-02");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Course X" })).toBeVisible();
    const row = page.getByRole("listitem").filter({ hasText: "Problem set 4" });
    await expect(row).toContainText(/Mon,? 2 Nov/);
  });

  await test.step("complete one task and reject another", async () => {
    await selectTask(page, "Read chapter 1");
    await page.getByRole("button", { name: "Complete" }).click();
    await expect(page.getByRole("status")).toHaveText("Completed Read chapter 1.");

    await selectTask(page, "Write the essay");
    await page.getByRole("button", { name: "Reject" }).click();
    await expect(page.getByRole("status")).toContainText("Rejected Write the essay.");
    await expect(page.getByText("1 open task.")).toBeVisible();
  });

  await test.step("see both as closed", async () => {
    await page.getByRole("button", { name: "Closed" }).click();
    await expect(page).toHaveURL(/\?show=closed$/);
    await expect(page.getByText("2 closed tasks.")).toBeVisible();
    await expect(page.getByRole("listitem").filter({ hasText: "Read chapter 1" })).toContainText("completed");
    await expect(page.getByRole("listitem").filter({ hasText: "Write the essay" })).toContainText("rejected");
    await page.getByRole("button", { name: "Open" }).click();
    await expect(page.getByText("1 open task.")).toBeVisible();
  });

  await test.step("rename a task and move it to University", async () => {
    await selectTask(page, "Problem set 4");
    await page.getByRole("link", { name: "Edit Problem set 4" }).click();
    await page.getByLabel("Title").fill("Problem set 4, late");
    await page.getByLabel("Category").selectOption({ label: "University" });
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "University" })).toBeVisible();
    await expect(page.getByRole("radio", { name: "Select Problem set 4, late" })).toBeAttached();
  });

  await test.step("delete University and move its tasks to the Inbox", async () => {
    await page.getByRole("link", { name: "Edit category" }).click();
    await expect(page.getByText("Its 1 sub-category goes with it.")).toBeVisible();
    await page.getByRole("button", { name: "Delete category…" }).click();
    await expect(page.getByRole("group")).toContainText("University has 3 tasks");
    await expect(page.getByRole("radio", { name: "Move them to" })).toBeChecked();
    await expect(page.getByLabel("Category to move the tasks to")).toHaveValue(/\d+/);
    await page.getByRole("button", { name: "Delete University" }).click();

    await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
    await expect(page.getByText("1 open task.")).toBeVisible();
    await expect(page.getByRole("radio", { name: "Select Problem set 4, late" })).toBeAttached();
    await page.getByRole("button", { name: "Closed" }).click();
    await expect(page.getByText("2 closed tasks.")).toBeVisible();

    await openCategories(page);
    await expect(page.getByRole("main").getByRole("link", { name: "University", exact: true })).toHaveCount(0);
  });

  await test.step("log out", async () => {
    await page.getByRole("link", { name: "Settings" }).click();
    await page.getByRole("button", { name: "Log out" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Log in" })).toBeVisible();
    await page.goto("/");
    await expect(page).toHaveURL(/\/login/);
  });
});

test("screenshots for review", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "screens");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const university = await (await request.post("/api/v1/categories", { data: { name: "University" } })).json();
  const course = await (
    await request.post("/api/v1/categories", { data: { name: "Numerical Methods", parent_id: university.id } })
  ).json();
  await request.post("/api/v1/categories", { data: { name: "House" } });
  for (const [title, date] of [
    ["Problem set 4", "2026-10-27"],
    ["Revise for the midterm", "2026-11-13"],
    ["Read chapter 3", null],
  ] as const) {
    await request.post("/api/v1/tasks", {
      data: { title, category_id: course.id, deadline: date && { type: "hard", date } },
    });
  }

  const shoot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage: true });
  };

  await page.goto("/login");
  await expect(page.getByRole("heading", { level: 1, name: "Log in" })).toBeVisible();
  await shoot("login");
  await logIn(page, username, `/categories/${course.id}`);
  await expect(page.getByRole("heading", { level: 1, name: "Numerical Methods" })).toBeVisible();
  await selectTask(page, "Problem set 4");
  await shoot("category");
  await openCategories(page);
  await shoot("categories");
  await page.goto(`/categories/${university.id}/edit`);
  await page.getByRole("button", { name: "Delete category…" }).click();
  await expect(page.getByRole("group")).toBeVisible();
  await shoot("delete");
});
