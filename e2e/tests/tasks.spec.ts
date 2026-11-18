import { expect, test } from "@playwright/test";

import { createUser, firstOfNextMonth, logIn, nextMonday, openCategories, openCategory, selectTask } from "./helpers";

// M1b: the M1a scenario, in the browser only. The user creates "University → Course X", adds
// tasks with and without a deadline, completes one, rejects one and sees both as closed, edits
// and moves a task, then deletes University and moves its tasks to the Inbox (K7).

test("a user keeps a task list in the browser", async ({ page, request }, testInfo) => {
  const phone = testInfo.project.name === "phone";
  const username = await createUser(request, "scenario");

  await test.step("log in", async () => {
    await logIn(page, username, "/inbox");
    await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
    await expect(page.getByText("Inbox zero.")).toBeVisible();
  });

  await test.step("set the time zone", async () => {
    await page.getByRole("link", { name: "Settings" }).click();
    await expect(page.getByLabel("Time zone")).toHaveValue("Europe/Warsaw");
    await page.getByLabel("Time zone").selectOption("America/New_York");
    await expect(page.getByText("Saved. Your days now follow America/New_York.")).toBeVisible();
    await page.reload();
    await expect(page.getByLabel("Time zone")).toHaveValue("America/New_York");
  });

  await test.step("create University → Course X", async () => {
    await openCategories(page);
    await page.getByLabel("Name").fill("University");
    await page.getByRole("button", { name: "Add category" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Added University." })).toBeVisible();

    await page.getByLabel("Name").fill("Course X");
    await page.getByLabel("Inside").selectOption({ label: "University" });
    await page.getByRole("button", { name: "Add category" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Added Course X." })).toBeVisible();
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
      // on a phone, the tab bar's Add opens the Add screen, and the full form is a link away, both
      // set to the category on screen
      await page.getByRole("link", { name: "Add", exact: true }).click();
      await expect(page.getByRole("heading", { level: 1, name: "Add a task" })).toBeVisible();
      await page.getByRole("link", { name: "Open the full form" }).click();
      await expect(page).toHaveURL(/\/tasks\/new\?category=\d+$/);
      await expect(page.getByLabel("Category")).toHaveValue(/\d+/);
      await page.getByLabel("Title").fill("Write the essay");
      await page.getByRole("radio", { name: "Date" }).check();
      await page.getByLabel("Deadline date").fill("2026-12-04");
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
    await expect(page.getByRole("heading", { level: 1, name: "Problem set 4" })).toBeVisible();
    await page.getByRole("radio", { name: "Date" }).check();
    await page.getByLabel("Deadline date").fill("2026-11-02");
    await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
    await page.getByRole("link", { name: "Back to Course X" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Course X" })).toBeVisible();
    const row = page.getByRole("listitem").filter({ hasText: "Problem set 4" });
    await expect(row).toContainText(/Mon,? 2 Nov/);
  });

  await test.step("complete one task and reject another", async () => {
    await selectTask(page, "Read chapter 1");
    await page.getByRole("button", { name: "Complete", exact: true }).click();
    await expect(page.getByRole("status").filter({ hasText: "Completed Read chapter 1." })).toBeVisible();

    await selectTask(page, "Write the essay");
    await page.getByRole("button", { name: "Reject" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Rejected Write the essay." })).toBeVisible();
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
    await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
    await page.getByRole("link", { name: "Back to University" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "University" })).toBeVisible();
    await expect(page.getByRole("radio", { name: "Select Problem set 4, late" })).toBeAttached();
  });

  await test.step("delete University and move its tasks to the Inbox", async () => {
    await page.getByRole("link", { name: "Edit category" }).click();
    await expect(page.getByText("Its 1 sub-category goes with it.")).toBeVisible();
    await page.getByRole("button", { name: "Delete category…" }).click();
    await expect(page.getByRole("group", { name: /University has 3 tasks/ })).toBeVisible();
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
  const ids: Record<string, number> = {};
  for (const [title, deadline, effort] of [
    ["Problem set 4", { type: "hard", date: "2026-10-27" }, 3],
    ["Essay on error analysis", { type: "soft", window: "week", start: nextMonday() }, 10],
    ["Revise for the midterm", { type: "hard", date: "2026-11-13" }, null],
    ["Read chapter 3", null, 0.25],
  ] as const) {
    const task = await request.post("/api/v1/tasks", {
      data: { title, category_id: course.id, deadline, effort },
    });
    ids[title] = (await task.json()).id;
  }
  await request.post("/api/v1/tasks", {
    data: { title: "Start the final project", category_id: course.id, start_date: firstOfNextMonth(), effort: 40 },
  });
  for (const duration of [1, 1]) {
    await request.post(`/api/v1/tasks/${ids["Essay on error analysis"]}/check-ins`, { data: { duration } });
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
  await selectTask(page, "Essay on error analysis");
  await shoot("category");
  await page.getByRole("button", { name: "Worked on it" }).click();
  await shoot("check-in");
  await page.getByPlaceholder("Add a task to Numerical Methods…").fill("Problem set 5 ~3h next week");
  await expect(page.getByText("Enter adds it")).toBeVisible();
  await shoot("quick-add");
  await page.getByRole("button", { name: "Not started yet" }).click();
  await expect(page.getByText("1 task that starts later.")).toBeVisible();
  await selectTask(page, "Start the final project");
  await shoot("upcoming");
  await page.goto(`/tasks/${ids["Essay on error analysis"]}`);
  await expect(page.getByRole("heading", { level: 1, name: "Essay on error analysis" })).toBeVisible();
  await expect(page.getByText("2 times, 2 h")).toBeVisible();
  await shoot("task");
  await openCategories(page);
  await shoot("categories");
  await page.goto(`/categories/${university.id}/edit`);
  await page.getByRole("button", { name: "Delete category…" }).click();
  // the question, not the safety margin's group, which may show up first
  await expect(page.getByRole("group", { name: /has \d+ tasks/ })).toBeVisible();
  await shoot("delete");
});
