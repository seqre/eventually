import { expect, test } from "@playwright/test";

import { createUser, logIn } from "./helpers";

// R1–R4: the Statistics page counts the tasks created and closed in each week or month, completed,
// rejected and skipped told apart, with the tasks open at the end of each. Tasks with sub-tasks
// count by their sub-tasks, and the filters stay in the page's address.

/** A date `days` from today in Warsaw, the test users' time zone. */
function inDays(days: number): string {
  const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
}

test("the Statistics page counts what was created and closed, and what stays open", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "statistics");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const post = async (data: object) => (await request.post("/api/v1/tasks", { data })).json();
  const act = (task: { id: number }, action: string) => request.post(`/api/v1/tasks/${task.id}/${action}`);

  // "Move out" only groups its sub-tasks, so it doesn't count
  const moveOut = await post({ title: "Move out" });
  await post({ title: "Pack", parent_id: moveOut.id });
  await post({ title: "Clean", parent_id: moveOut.id });
  const essay = await post({ title: "Essay" });
  await act(essay, "complete");
  // done more than a week ago, in an earlier week
  await request.post(`/api/v1/tasks/${essay.id}/closed-on`, { data: { on: inDays(-8) } });
  await act(await post({ title: "Call the bank" }), "reject");
  const parsed = await (await request.post("/api/v1/tasks/parse", { data: { text: "vacuum every mon" } })).json();
  await act(await post(parsed), "skip");
  const work = await (await request.post("/api/v1/categories", { data: { name: "Work" } })).json();
  await post({ title: "Plan the quarter", category_id: work.id });

  await logIn(page, username, "/");
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
  if (testInfo.project.name === "phone") {
    await page.getByRole("link", { name: "Settings", exact: true }).click();
    await page.getByRole("link", { name: "Statistics", exact: true }).click();
  } else {
    await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Statistics" }).click();
  }
  await expect(page.getByRole("heading", { level: 1, name: "Statistics" })).toBeVisible();
  const figures = page.getByRole("group", { name: "In this time" });
  const chart = page.locator(".statistics-frame:visible");

  await test.step("seven created, three closed and four open", async () => {
    // Pack, Clean, Essay, Call the bank, vacuum and its next occurrence, Plan the quarter
    await expect(figures).toContainText("7created");
    await expect(figures).toContainText("3closed");
    await expect(figures).toContainText("4open now");
    await expect(page.locator(".statistics .sr-only")).toContainText(
      "7 created, 1 completed, 1 rejected and 1 skipped. 4 are open now",
    );
    await expect(chart.locator(".statistics-completed")).toHaveCount(1);
    await expect(chart.locator(".statistics-rejected")).toHaveCount(1);
    await expect(chart.locator(".statistics-skipped")).toHaveCount(1);
    await expect(chart.getByRole("heading", { name: "Tasks created and closed" })).toBeVisible();
    await expect(chart.getByRole("heading", { name: "Open at the end of each week" })).toBeVisible();
    // a week's room in each drawing, and a point on the strip for each week
    const weeks = (await chart.locator(".statistics-hit").count()) / 2;
    await expect(chart.locator(".statistics-dot")).toHaveCount(weeks);
    await page.screenshot({ path: testInfo.outputPath(`statistics-${testInfo.project.name}.png`), fullPage: true });
  });

  await test.step("the figures read as a table", async () => {
    const table = page.locator(".statistics-table table");
    await expect(table).toBeHidden();
    await page.getByRole("button", { name: "Show as a table" }).click();
    await expect(table).toBeVisible();
    await expect(table.getByRole("columnheader").first()).toHaveText("Week");
    const thisWeek = table.locator("tbody tr").last();
    await expect(thisWeek.locator("td")).toHaveText(["7", "0", "1", "1", "4"]);
    await page.getByRole("button", { name: "Hide the table" }).click();
    await expect(table).toBeHidden();
  });

  if (testInfo.project.name !== "phone") {
    await test.step("the week under the pointer is named", async () => {
      const last = chart.locator(".statistics-hit").last();
      await last.hover({ position: { x: 10, y: 40 } });
      await expect(chart.locator(".statistics-bucket").last()).toHaveClass(/is-preview/);
      await expect(page.locator(".statistics-pointed")).toContainText(
        "7 created, 0 completed, 1 rejected, 1 skipped, 4 open",
      );
    });
  }

  await test.step("the filters stay in the address", async () => {
    await page.getByLabel("Count by").selectOption("month");
    await expect(page).toHaveURL(/by=month/);
    await page.getByRole("button", { name: "4 weeks" }).click();
    await expect(page).toHaveURL(/period=4w/);
    await expect(page.getByRole("button", { name: "4 weeks" })).toHaveAttribute("aria-pressed", "true");
    await page.getByLabel("Category").selectOption({ label: "Work" });
    await expect(page).toHaveURL(new RegExp(`category=${work.id}`));
    await expect(figures).toContainText("1created");
    await page.getByLabel("Whose tasks").selectOption("mine");
    await expect(page).toHaveURL(/whose=mine/);
    await page.reload();
    await expect(page.getByLabel("Count by")).toHaveValue("month");
    await expect(page.getByLabel("Whose tasks")).toHaveValue("mine");
    await expect(figures).toContainText("1created");
  });
});
