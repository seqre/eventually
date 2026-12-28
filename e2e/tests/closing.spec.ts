import { expect, test } from "@playwright/test";
import { createUser, logIn, selectTask } from "./helpers";

// Closing a task and taking it back: one click on the tick box completes a task, the line after it
// offers how long it took and Undo, and Undo brings back what closing it brought along.

const row = (page: import("@playwright/test").Page, title: string) =>
  page.locator(".task-list-row").filter({ hasText: title });

test("one click completes a task, and Undo takes it back", async ({ page }) => {
  const username = await createUser(page.request, "closing");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const add = async (data: object) =>
    (await (await page.request.post("/api/v1/tasks", { data })).json()) as { id: number };
  await add({ title: "Water the plants", effort: 2 });
  const parent = await add({ title: "Plan the trip" });
  await add({ title: "Book a hotel", parent_id: parent.id });
  await page.reload();

  await test.step("a second click on a row closes it", async () => {
    const radio = page.getByRole("radio", { name: "Select Water the plants" });
    const note = row(page, "Water the plants").locator(".task-list-note");
    await radio.click({ position: { x: 200, y: 10 } });
    await expect(note).toBeVisible();
    await radio.click({ position: { x: 200, y: 10 } });
    await expect(note).toBeHidden();
    await expect(radio).not.toBeChecked();
    await radio.click({ position: { x: 200, y: 10 } });
    await expect(note).toBeVisible();
    await radio.click({ position: { x: 200, y: 10 } });
  });

  const line = page.locator(".closed-line");

  await test.step("the tick box completes it straight away, with Undo in hand", async () => {
    await page.getByRole("button", { name: "Complete Water the plants" }).click();
    await expect(line).toContainText("Completed Water the plants.");
    await expect(row(page, "Water the plants")).toHaveCount(0);
    await expect(line.getByRole("button", { name: "Undo" })).toBeFocused();
    await page.screenshot({ path: test.info().outputPath(`closed-${test.info().project.name}.png`) });
  });

  await test.step("how long it took is logged on the closed task", async () => {
    await line.getByRole("button", { name: "30 min" }).click();
    await expect(line).toContainText("Logged 30 min.");
    await expect(line.getByRole("button", { name: "30 min" })).toHaveCount(0);
  });

  await test.step("Undo reopens it and takes the time back", async () => {
    await line.getByRole("button", { name: "Undo" }).click();
    await expect(line).toContainText("Water the plants is open again.");
    await expect(row(page, "Water the plants")).toBeVisible();
    await expect(row(page, "Water the plants")).toContainText("2 h");
    await selectTask(page, "Water the plants");
    await expect(row(page, "Water the plants").locator(".task-list-facts")).toContainText("nothing logged yet");
    await line.getByRole("button", { name: "Dismiss" }).click();
    await expect(line).toHaveCount(0);
  });

  await test.step("a task with open sub-tasks asks first", async () => {
    await page.getByRole("button", { name: "Complete Plan the trip" }).click();
    const question = row(page, "Plan the trip").locator(".task-list-question");
    await expect(question).toBeVisible();
    await question.getByRole("button", { name: "Complete it too" }).click();
    await expect(line).toContainText("Completed Plan the trip and its open sub-tasks.");
    // its time comes from its sub-tasks, so there's nothing to ask
    await expect(line.getByRole("button", { name: "30 min" })).toHaveCount(0);
    await line.getByRole("button", { name: "Undo" }).click();
    await expect(line).toContainText("Plan the trip is open again.");
    await expect(row(page, "Book a hotel")).toBeVisible();
  });

  await test.step("a double click completes only the task it was on", async () => {
    await add({ title: "First of two" });
    await add({ title: "Second of two" });
    await page.reload();
    await page.getByRole("button", { name: "Complete First of two" }).dblclick();
    await expect(line).toContainText("Completed First of two.");
    await expect(row(page, "Second of two")).toBeVisible();
    await line.getByRole("button", { name: "Dismiss" }).click();
  });

  await test.step("leaving the page ends the line", async () => {
    await page.getByRole("button", { name: "Complete Water the plants" }).click();
    await expect(line).toContainText("Completed Water the plants.");
    await page.goto("/");
    await expect(line).toHaveCount(0);
  });
});

test("closing from the task page and undoing a skipped occurrence", async ({ page }) => {
  const username = await createUser(page.request, "reopen");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const created = await page.request.post("/api/v1/tasks", {
    data: { title: "Vacuum", recurrence: { schedule: { type: "days", every: 7 } } },
  });
  const vacuum = (await created.json()) as { id: number };

  await page.goto(`/tasks/${vacuum.id}`);
  await page.getByRole("button", { name: "Skip this one" }).click();
  const line = page.locator(".closed-line");
  await expect(line).toContainText("Skipped Vacuum.");
  await expect(line).toContainText("The next one is for");
  await expect(page).not.toHaveURL(new RegExp(`/tasks/${vacuum.id}$`));

  await line.getByRole("button", { name: "Undo" }).click();
  await expect(page).toHaveURL(new RegExp(`/tasks/${vacuum.id}$`));
  await expect(line).toContainText("Vacuum is open again.");
  const tasks = await (await page.request.get(`/api/v1/tasks/${vacuum.id}`)).json();
  expect(tasks.state).toBe("open");
  expect(tasks.recurrence.next_id).toBeNull();
});

test("a task saves as it is edited, and says so", async ({ page }) => {
  const username = await createUser(page.request, "autosave");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const created = await page.request.post("/api/v1/tasks", { data: { title: "Read the paper" } });
  const task = (await created.json()) as { id: number };
  const stored = async () => (await page.request.get(`/api/v1/tasks/${task.id}`)).json();

  await page.goto(`/tasks/${task.id}`);
  const saved = page.getByRole("status").filter({ hasText: "Saved." });
  const title = page.getByLabel("Title");

  await test.step("typing saves when the field is left", async () => {
    await title.fill("Read the long paper");
    await title.blur();
    await expect(saved).toBeVisible();
    expect((await stored()).title).toBe("Read the long paper");
  });

  await test.step("typing saves after a pause too", async () => {
    await title.fill("Read the short paper");
    await expect(saved).toBeHidden();
    await expect(saved).toBeVisible();
    expect((await stored()).title).toBe("Read the short paper");
  });

  await test.step("what can't be saved says why and keeps what was there", async () => {
    await title.fill("");
    await title.blur();
    await expect(page.getByRole("alert")).toContainText("the title can't be empty");
    expect((await stored()).title).toBe("Read the short paper");
    await title.fill("Read the paper again");
    await title.blur();
    await expect(saved).toBeVisible();
    await expect(page.getByRole("alert")).toHaveCount(0);
  });

  await test.step("a choice saves straight away, keeping the focus on the page", async () => {
    await page.getByRole("radio", { name: "30 min" }).check();
    await expect(saved).toBeVisible();
    await expect.poll(async () => (await stored()).effort).toBe(0.5);
    await expect(title).toHaveValue("Read the paper again");
  });

  await test.step("a start date after the deadline isn't sent", async () => {
    await page.getByRole("radio", { name: "Date" }).check();
    await page.getByLabel("Deadline date").fill("2030-01-10");
    await expect.poll(async () => (await stored()).deadline?.date).toBe("2030-01-10");
    await page.getByLabel("Start date").fill("2030-02-01");
    await expect(page.getByRole("alert")).toContainText("after");
    await page.getByLabel("Start date").blur();
    expect((await stored()).start_date).toBeNull();
  });
});

test("a category saves as it is renamed, and the page stays put", async ({ page }) => {
  const username = await createUser(page.request, "rename");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const created = await page.request.post("/api/v1/categories", { data: { name: "Hosue" } });
  const category = (await created.json()) as { id: number };
  const stored = async () => (await page.request.get(`/api/v1/categories/${category.id}`)).json();

  await page.goto(`/categories/${category.id}/edit`);
  const name = page.getByLabel("Name");
  await name.fill("House");
  await name.press("Tab");
  const saved = page.getByRole("status").filter({ hasText: "Saved." });
  await expect(saved).toBeVisible();
  expect((await stored()).name).toBe("House");

  // the sidebar follows, the form isn't replaced, and the way back has the new name
  await expect(page.getByRole("link", { name: "Back to House" })).toBeVisible();
  await expect(saved).toBeVisible();
  await expect(name).toHaveValue("House");

  // saving the safety margin's switch is the reader's own, on the same page
  await page.getByRole("radio", { name: "Off" }).check();
  await expect(saved).toBeVisible();
  await expect
    .poll(async () => {
      const margin = await (await page.request.get("/api/v1/me/margin")).json();
      return margin.categories.find((entry: { category_id: number }) => entry.category_id === category.id);
    })
    .toBeTruthy();

  await page.getByRole("link", { name: "Back to House" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "House" })).toBeVisible();
});

test("closing the last open sub-task asks in a notice of its own whether to close its parent too", async ({ page }) => {
  const username = await createUser(page.request, "last-sub-task");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const add = async (data: object) =>
    (await (await page.request.post("/api/v1/tasks", { data })).json()) as { id: number };
  const state = async (id: number) => (await (await page.request.get(`/api/v1/tasks/${id}`)).json()).state;
  const pack = await add({ title: "Pack" });
  await add({ title: "Socks", parent_id: pack.id });
  await add({ title: "Shoes", parent_id: pack.id });
  await page.reload();
  const lines = page.locator(".closed-line");
  const lineOf = (title: string) => lines.filter({ hasText: title });
  const question = page.getByRole("group", { name: "Close the task it was part of" });

  await test.step("a sub-task with others still open doesn't ask", async () => {
    await page.getByRole("button", { name: "Complete Socks" }).click();
    await expect(lines).toContainText("Completed Socks.");
    await expect(question).toHaveCount(0);
  });

  await test.step("the last one asks under its line, and the parent stays open", async () => {
    await page.getByRole("button", { name: "Complete Shoes" }).click();
    await expect(lines).toHaveCount(1);
    await expect(lines).toContainText("Completed Shoes.");
    await expect(question).toContainText("That was the last open sub-task of Pack. Close it too?");
    await expect(question.getByRole("button", { name: "Skip Pack too" })).toHaveCount(0);
    await expect(lines.getByRole("button", { name: "Undo" })).toBeFocused();
    expect(await state(pack.id)).toBe("open");
    await expect(row(page, "Pack")).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`last-sub-task-${test.info().project.name}.png`) });
    await lines.getByRole("button", { name: "30 min" }).click();
    await expect(lines).toContainText("Logged 30 min.");
    await expect(question).toBeVisible();
  });

  await test.step("dismissing the question leaves the line", async () => {
    await question.getByRole("button", { name: "Dismiss" }).click();
    await expect(question).toHaveCount(0);
    await expect(lines).toContainText("Logged 30 min.");
    expect(await state(pack.id)).toBe("open");
    await lines.getByRole("button", { name: "Dismiss" }).click();
    await expect(lines).toHaveCount(0);
  });

  await test.step("dismissing the line leaves the question, and Undo of the parent's line reopens only it", async () => {
    const hat = await add({ title: "Hat", parent_id: pack.id });
    await page.reload();
    await page.getByRole("button", { name: "Complete Hat" }).click();
    await expect(question).toBeVisible();
    await lineOf("Completed Hat.").getByRole("button", { name: "Dismiss" }).click();
    await expect(lines).toHaveCount(0);
    await expect(question).toBeVisible();
    await question.getByRole("button", { name: "Complete Pack too" }).click();
    await expect(lines).toContainText("Completed Pack.");
    await expect(question).toHaveCount(0);
    await expect(row(page, "Pack")).toHaveCount(0);
    await lines.getByRole("button", { name: "Undo" }).click();
    await expect(lines).toContainText("Pack is open again.");
    expect(await state(pack.id)).toBe("open");
    expect(await state(hat.id)).toBe("completed");
    await lines.getByRole("button", { name: "Dismiss" }).click();
  });

  await test.step("closing the parent keeps the sub-task's line above the parent's", async () => {
    const bag = await add({ title: "Bag", parent_id: pack.id });
    await page.goto(`/tasks/${bag.id}`);
    await page.getByRole("button", { name: "Reject", exact: true }).click();
    await expect(lines).toContainText("Rejected Bag.");
    await expect(page).toHaveURL(/\/inbox$/);
    await question.getByRole("button", { name: "Reject Pack too" }).click();
    await expect(lines).toHaveCount(2);
    await expect(lines.first()).toContainText("Rejected Bag.");
    await expect(lines.last()).toContainText("Rejected Pack.");
    await expect(lines.last().getByRole("button", { name: "Undo" })).toBeFocused();
    expect(await state(pack.id)).toBe("rejected");
    await page.screenshot({ path: test.info().outputPath(`both-lines-${test.info().project.name}.png`) });
    await lineOf("Rejected Pack.").getByRole("button", { name: "Dismiss" }).click();
    await expect(lines).toHaveCount(1);
    await expect(lines).toContainText("Rejected Bag.");
  });

  await test.step("undoing the last sub-task takes its question away", async () => {
    const trip = await add({ title: "Trip" });
    const tickets = await add({ title: "Tickets", parent_id: trip.id });
    await page.goto(`/tasks/${tickets.id}`);
    await page.getByRole("button", { name: "Complete", exact: true }).click();
    await expect(question).toContainText("That was the last open sub-task of Trip.");
    await lineOf("Completed Tickets.").getByRole("button", { name: "Undo" }).click();
    await expect(lines).toContainText("Tickets is open again.");
    await expect(question).toHaveCount(0);
  });

  await test.step("a recurring parent can be skipped, and closing it on its page moves on", async () => {
    const laundry = await add({ title: "Laundry", recurrence: { schedule: { type: "days", every: 7 } } });
    await page.goto(`/tasks/${laundry.id}`);
    await page.getByRole("textbox", { name: "Add a sub-task…" }).fill("Fold");
    await page.getByRole("textbox", { name: "Add a sub-task…" }).press("Enter");
    await page.getByRole("button", { name: "Complete Fold" }).click();
    await expect(question).toContainText("That was the last open sub-task of Laundry.");
    await question.getByRole("button", { name: "Skip Laundry too" }).click();
    await expect(lineOf("Skipped Laundry.")).toContainText("The next one is for");
    await expect(lineOf("Completed Fold.")).toBeVisible();
    await expect(page).not.toHaveURL(new RegExp(`/tasks/${laundry.id}$`));
    expect(await state(laundry.id)).toBe("skipped");
  });
});
