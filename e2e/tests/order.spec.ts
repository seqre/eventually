import { expect, test, type Locator, type Page } from "@playwright/test";

import { createUser, logIn, selectTask } from "./helpers";

// M3b: a user drags tasks into an order and ties two of them, and the order is the same after a
// reload and in another browser. Dragging is done with the grip, through pointer events; the same
// moves are also in a selected task's note, without dragging.

const section = (page: Page, name: "deadline" | "ordered" | "unranked") => page.locator(`[data-section="${name}"]`);
/** What the list's live region last read out about the order. */
const news = (page: Page) => page.locator(".task-list-status .sr-only");
const row = (page: Page, title: string) =>
  page.locator(".task-list-row").filter({ has: page.locator(".task-list-title").getByText(title, { exact: true }) });

/** The order as text, one entry per place, tied tasks joined by " = ". */
async function order(page: Page): Promise<string[]> {
  return section(page, "ordered")
    .locator(".task-list-rows > li")
    .evaluateAll((places) =>
      places.map((place) => [...place.querySelectorAll(".task-list-title")].map((title) => title.textContent).join(" = ")),
    );
}

/** Brings the order and Unranked into view, under the sticky top bar on a phone. */
async function showOrder(page: Page) {
  await page.evaluate(() => {
    const top = document.querySelector('[data-section="ordered"]')!.getBoundingClientRect().top;
    window.scrollBy(0, top - 80);
  });
}

/** Picks a task up by its grip and moves it `at` of the way down `target`, still holding it. */
async function pickUp(page: Page, title: string, target: Locator, at: number) {
  await showOrder(page);
  const grip = (await page.getByRole("button", { name: `Move ${title}` }).boundingBox())!;
  const [x, y] = [grip.x + grip.width / 2, grip.y + grip.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x, y + 12, { steps: 3 });
  const box = (await target.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height * at, { steps: 8 });
}

async function drag(page: Page, title: string, target: Locator, at = 0.5) {
  await pickUp(page, title, target, at);
  await page.mouse.up();
}

test("a user drags tasks into an order and ties two of them", async ({ page, request, browser }, testInfo) => {
  const username = await createUser(request, "order");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const house = await (await request.post("/api/v1/categories", { data: { name: "House" } })).json();
  for (const [title, effort, deadline] of [
    ["Fix the tap", 1, null],
    ["Sort the garage", 6, null],
    ["Clean the windows", 2, null],
    ["Descale the kettle", 0.25, null],
    ["Pay the bill", 0.25, { type: "hard", date: "2026-10-30" }],
  ] as const) {
    await request.post("/api/v1/tasks", { data: { title, effort, deadline, category_id: house.id } });
  }
  await request.delete("/api/v1/session");
  const path = `/categories/${house.id}`;
  const shoot = async (name: string, fullPage = true) => {
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage });
  };

  await test.step("new tasks wait in Unranked", async () => {
    await logIn(page, username, path);
    await expect(page.getByRole("heading", { level: 1, name: "House" })).toBeVisible();
    await expect(section(page, "deadline")).toContainText("Pay the bill");
    await expect(section(page, "ordered")).toContainText("Nothing in order yet.");
    await expect(section(page, "unranked").locator(".task-list-row")).toHaveCount(4);
    await expect(page.getByRole("button", { name: "Move Pay the bill" })).toHaveCount(0);
  });

  await test.step("drag them into an order, and onto another to tie them", async () => {
    await drag(page, "Fix the tap", section(page, "ordered").locator(".task-list-empty"));
    await expect.poll(() => order(page)).toEqual(["Fix the tap"]);
    await expect(row(page, "Fix the tap").locator(".task-list-moved")).toHaveText("Fix the tap is first.");
    await expect(news(page)).toHaveText("Fix the tap is first.");

    await drag(page, "Sort the garage", row(page, "Fix the tap"), 0.9);
    await expect.poll(() => order(page)).toEqual(["Fix the tap", "Sort the garage"]);

    await pickUp(page, "Clean the windows", row(page, "Fix the tap"), 0.5);
    await expect(page.locator(".task-list-ghost")).toContainText("Tie it with Fix the tap");
    await shoot("order-dragging", false);
    await page.mouse.up();
    await expect.poll(() => order(page)).toEqual(["Fix the tap = Clean the windows", "Sort the garage"]);
    await expect(row(page, "Clean the windows").locator(".task-list-moved")).toHaveText(
      "Clean the windows is tied with Fix the tap.",
    );
  });

  await test.step("or move one without dragging", async () => {
    await selectTask(page, "Descale the kettle");
    await row(page, "Descale the kettle").getByRole("button", { name: "Put first" }).click();
    await expect.poll(() => order(page)).toEqual(["Descale the kettle", "Fix the tap = Clean the windows", "Sort the garage"]);
    await expect(news(page)).toHaveText("Descale the kettle is first, ahead of Fix the tap and Clean the windows.");
    // the keyboard stays with the moves: Move up goes nowhere now, so Move down has the focus
    await expect(row(page, "Descale the kettle").getByRole("button", { name: "Move up" })).toBeDisabled();
    await expect(row(page, "Descale the kettle").getByRole("button", { name: "Move down" })).toBeFocused();
    await expect(section(page, "unranked")).toHaveCount(0);
    await shoot("order");
  });

  const expected = ["Descale the kettle", "Fix the tap = Clean the windows", "Sort the garage"];
  await test.step("the same after a reload and in another browser", async () => {
    await page.reload();
    await expect.poll(() => order(page)).toEqual(expected);
    const other = await browser.newContext({ ...testInfo.project.use });
    const elsewhere = await other.newPage();
    await logIn(elsewhere, username, path);
    await expect.poll(() => order(elsewhere)).toEqual(expected);
    await other.close();
  });

  await test.step("Escape puts the task in hand back", async () => {
    await pickUp(page, "Sort the garage", row(page, "Descale the kettle"), 0.5);
    await expect(page.locator(".task-list-ghost")).toContainText("Tie it with Descale the kettle");
    await page.keyboard.press("Escape");
    await expect(page.locator(".task-list-ghost")).toHaveCount(0);
    await page.mouse.up();
    await expect(news(page)).toHaveText("Left where it was.");
    await expect.poll(() => order(page)).toEqual(expected);
  });

  await test.step("a task dragged back goes to Unranked", async () => {
    await pickUp(page, "Sort the garage", page.locator(".task-list-row").last(), 0.5);
    // Unranked was empty: it opens below the order while a task is in hand
    await expect(section(page, "unranked")).toContainText("Drop it here to take it out of the order.");
    const box = (await section(page, "unranked").locator(".task-list-empty").boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 4 });
    await expect(page.locator(".task-list-ghost")).toContainText("Send it back to Unranked");
    await page.mouse.up();
    await expect.poll(() => order(page)).toEqual(["Descale the kettle", "Fix the tap = Clean the windows"]);
    await expect(section(page, "unranked")).toContainText("Sort the garage");
  });
});
