import { expect, test, type Page } from "@playwright/test";
import { createUser, logIn } from "./helpers";

// A task's description (T17): written on its page in Markdown, read there as formatted text with
// nothing in it able to run, marked on its row, found by search, and given when a task is added.

const row = (page: Page, title: string) => page.locator(".task-list-row").filter({ hasText: title });

/** The description of the Inbox task called `title`, as the server has it. */
async function descriptionOf(page: Page, title: string): Promise<string | null> {
  const categories = (await (await page.request.get("/api/v1/categories")).json()) as { id: number; is_inbox: boolean }[];
  const inbox = categories.find((category) => category.is_inbox)!;
  const tasks = (await (await page.request.get(`/api/v1/categories/${inbox.id}/tasks`)).json()) as { title: string; description: string | null }[];
  return tasks.find((task) => task.title === title)?.description ?? null;
}

const notes = [
  "Buy **two tins** first. Ask Ben about the [ladder](https://example.com/ladder).",
  "",
  "## Steps",
  "",
  "- [x] tape",
  "- [ ] matte white",
  "",
  "<b onclick=\"alert(1)\">not bold</b> and [a trap](javascript:alert(1))",
].join("\n");

test("a description is written on the task page and read as Markdown", async ({ page }) => {
  const username = await createUser(page.request, "description");
  await logIn(page, username, "/inbox");
  await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  const created = await page.request.post("/api/v1/tasks", { data: { title: "Paint the hall" } });
  const { id } = (await created.json()) as { id: number };
  const section = page.locator(".description");
  const text = section.locator(".description-text");

  await test.step("written in a box that saves itself", async () => {
    await page.goto(`/tasks/${id}`);
    await page.getByRole("button", { name: "Add a description" }).click();
    const box = page.getByRole("textbox", { name: "Description" });
    await expect(box).toBeFocused();
    await box.fill(notes);
    await expect(section.getByRole("status")).toHaveText("Saved.");
    await section.getByRole("button", { name: "Done" }).click();
    await expect(section.getByRole("button", { name: "Edit" })).toBeFocused();
  });

  await test.step("read as Markdown, with nothing in it able to run", async () => {
    await expect(text.locator("strong")).toHaveText("two tins");
    await expect(text.getByRole("heading", { name: "Steps" })).toBeVisible();
    await expect(text.getByRole("checkbox")).toHaveCount(2);
    const ladder = text.getByRole("link", { name: "ladder" });
    await expect(ladder).toHaveAttribute("href", "https://example.com/ladder");
    await expect(ladder).toHaveAttribute("target", "_blank");
    await expect(text).toContainText('<b onclick="alert(1)">not bold</b>');
    await expect(text.locator("b")).toHaveCount(0);
    await expect(text.getByRole("link", { name: "a trap" })).toHaveCount(0);
    await page.screenshot({ path: test.info().outputPath(`description-${test.info().project.name}.png`), fullPage: true });
  });

  await test.step("kept after a reload, and edited again with Escape to finish", async () => {
    await page.reload();
    await expect(text.locator("strong")).toHaveText("two tins");
    await section.getByRole("button", { name: "Edit" }).click();
    const box = page.getByRole("textbox", { name: "Description" });
    await expect(box).toHaveValue(notes);
    await box.fill("Gloss, one tin.");
    await box.press("Escape");
    await expect(text).toHaveText("Gloss, one tin.");
    await expect
      .poll(async () => ((await (await page.request.get(`/api/v1/tasks/${id}`)).json()) as { description: string }).description)
      .toBe("Gloss, one tin.");
  });

  await test.step("the history says it changed, without the text", async () => {
    const history = page.locator(".history").last();
    await expect(history).toContainText("Description");
    await expect(history).toContainText("added");
  });

  await test.step("its row is marked, and search finds its words", async () => {
    await page.goto("/inbox");
    const mark = row(page, "Paint the hall").locator(".description-mark");
    await expect(mark).toContainText("Has a description");
    // its start shows while the pointer is over the mark, and a click still selects the row
    await mark.hover();
    await expect(page.locator(".description-peek")).toHaveText("Gloss, one tin.");
    await page.screenshot({ path: test.info().outputPath(`peek-${test.info().project.name}.png`) });
    // the pointer can move onto it to read it, and Escape closes it where the pointer is (WCAG 1.4.13)
    const peek = page.locator(".description-peek");
    await peek.hover();
    await page.waitForTimeout(500);
    await expect(peek).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(peek).toHaveCount(0);
    await page.mouse.move(0, 0);
    await mark.hover();
    await expect(peek).toBeVisible();
    await page.mouse.move(0, 0);
    await expect(page.locator(".description-peek")).toHaveCount(0);
    await mark.click();
    await expect(page.getByRole("radio", { name: "Select Paint the hall" })).toBeChecked();
    await page.goto("/search?q=gloss");
    await expect(page.locator(".search-row")).toHaveText([/Paint the hall/]);
  });

  await test.step("removed by emptying the box", async () => {
    await page.goto(`/tasks/${id}`);
    await section.getByRole("button", { name: "Edit" }).click();
    await page.getByRole("textbox", { name: "Description" }).fill("");
    await expect(section.getByRole("status")).toHaveText("Saved.");
    await section.getByRole("button", { name: "Done" }).click();
    await expect(page.getByRole("button", { name: "Add a description" })).toBeFocused();
  });
});

test("a task is added with its description", async ({ page }) => {
  const username = await createUser(page.request, "description-add");
  await logIn(page, username, "/tasks/new");
  await expect(page.getByRole("heading", { level: 1, name: "Add a task" })).toBeVisible();

  await test.step("on the full form", async () => {
    await page.getByLabel("Title").fill("Renew the passport");
    await page.getByRole("textbox", { name: "Description" }).fill("Bring **two photos**.");
    await page.getByRole("button", { name: "Add task" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
    await expect(row(page, "Renew the passport").locator(".description-mark")).toBeVisible();
    expect(await descriptionOf(page, "Renew the passport")).toBe("Bring **two photos**.");
  });

  await test.step("on the Add screen, with the next line added", async () => {
    await page.goto("/add");
    await page.getByRole("main").getByRole("textbox", { name: "Description" }).fill("The 8:15 one");
    const line = page.getByRole("main").getByRole("textbox", { name: "Add to the Inbox…" });
    await line.fill("Catch the train");
    await line.press("Enter");
    await expect(page.locator(".added-row")).toHaveCount(1);
    await expect(page.getByRole("textbox", { name: "Description" })).toHaveValue("");
    expect(await descriptionOf(page, "Catch the train")).toBe("The 8:15 one");
  });
});
