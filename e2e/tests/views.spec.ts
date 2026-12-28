import { expect, test } from "@playwright/test";

import { createUser, logIn, openCategory } from "./helpers";

// M7b: "University" opens as list, table and Gantt, and the Gantt chart shows the thesis chapters
// under the thesis, including one that hasn't started yet. The view stays in the address and the
// page remembers it.

/** A date `days` from today in Warsaw, the test users' time zone. */
function inDays(days: number): Date {
  const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Warsaw" });
  const date = new Date(`${today}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date;
}
const iso = (date: Date) => date.toISOString().slice(0, 10);
/** A date as the app writes it next to a task, such as "Mon 14 Dec", or "Sun, 17 Jan 2027" when it isn't this year's. */
function shown(date: Date): string {
  const sameYear = date.getUTCFullYear() === inDays(0).getUTCFullYear();
  const text = date.toLocaleDateString("en-GB", {
    weekday: "short", day: "numeric", month: "short", timeZone: "UTC", ...(sameYear ? {} : { year: "numeric" }),
  });
  return sameYear ? text.replace(",", "") : text;
}

test("a category opens as list, table and Gantt chart", async ({ page, request }, testInfo) => {
  const username = await createUser(request, "views");
  await request.post("/api/v1/session", { data: { username, password: "password" } });
  const university = await (await request.post("/api/v1/categories", { data: { name: "University" } })).json();
  const thesis = await (
    await request.post("/api/v1/tasks", {
      data: { title: "Thesis", effort: 20, deadline: { type: "hard", date: iso(inDays(40)) }, category_id: university.id },
    })
  ).json();
  await request.post("/api/v1/tasks", {
    data: { title: "Chapter 1", effort: 6, parent_id: thesis.id, deadline: { type: "hard", date: iso(inDays(20)) } },
  });
  await request.post("/api/v1/tasks", {
    data: {
      title: "Chapter 2", effort: 4, parent_id: thesis.id, start_date: iso(inDays(10)),
      deadline: { type: "hard", date: iso(inDays(30)) },
    },
  });
  await request.post("/api/v1/tasks", { data: { title: "Email the supervisor", category_id: university.id } });
  const shoot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage: true });
  };
  const views = page.getByRole("group", { name: "View", exact: true });

  await test.step("the list shows the chapter that hasn't started under the open tasks", async () => {
    await logIn(page, username);
    await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
    await openCategory(page, "University");
    await expect(views.getByRole("button", { name: "List" })).toHaveAttribute("aria-pressed", "true");
    const open = page.locator("main .task-list:not(.is-section)");
    const later = page.getByRole("region", { name: "Not started yet" });
    await expect(open.getByRole("radio", { name: "Select Chapter 1" })).toBeAttached();
    await expect(open.getByRole("radio", { name: "Select Chapter 2" })).not.toBeAttached();
    await expect(later.getByRole("radio", { name: "Select Chapter 2" })).toBeAttached();
    await expect(later.getByRole("listitem").filter({ hasText: "Chapter 2" })).toContainText(shown(inDays(10)));
  });

  await test.step("the table brings it in and sorts by any column", async () => {
    await views.getByRole("button", { name: "Table" }).click();
    await expect(page).toHaveURL(/view=table/);
    const table = page.getByRole("table");
    const titles = table.locator(".task-table-title");
    await expect(titles).toHaveText(["Thesis", "Chapter 1", "Chapter 2", "Email the supervisor"]);
    await expect(table.getByRole("row", { name: /Chapter 2/ })).toContainText(shown(inDays(10)));
    await table.getByRole("button", { name: "Due" }).click();
    await expect(table.getByRole("columnheader", { name: "Due" })).toHaveAttribute("aria-sort", "ascending");
    await expect(page.getByRole("status").filter({ hasText: "Sorted by Due, earliest first." })).toBeVisible();
    await expect(titles).toHaveText(["Chapter 1", "Chapter 2", "Thesis", "Email the supervisor"]);
    await expect(table.getByRole("row", { name: /Chapter 1/ })).toContainText("Part of Thesis");
    await shoot("table");
    await page.getByRole("button", { name: "Back to the list’s order" }).click();
    await expect(titles).toHaveText(["Thesis", "Chapter 1", "Chapter 2", "Email the supervisor"]);
  });

  await test.step("the Gantt chart shows the chapters under the thesis", async () => {
    await views.getByRole("button", { name: "Gantt" }).click();
    await expect(page).toHaveURL(/view=gantt/);
    const rows = page.locator(".gantt-row");
    await expect(rows.locator(".gantt-title")).toHaveText(["Thesis", "Chapter 1", "Chapter 2"]);
    await expect(rows.filter({ hasText: "Chapter 1" })).toHaveClass(/is-sub/);
    const chapter2 = rows.filter({ hasText: "Chapter 2" });
    await expect(chapter2).toHaveClass(/is-sub/);
    await expect(chapter2).toContainText(`starts ${shown(inDays(10))}`);
    await expect(chapter2.locator(".gantt-bar")).toBeVisible();
    // without a deadline: beside the chart, not in it
    await expect(page.getByRole("region", { name: "Without a deadline" })).toContainText("Email the supervisor");
    await page.getByRole("group", { name: "Scale" }).getByRole("button", { name: "Weeks" }).click();
    await expect(page.getByRole("group", { name: "Scale" }).getByRole("button", { name: "Weeks" }))
      .toHaveAttribute("aria-pressed", "true");
    await expect(chapter2.locator(".gantt-bar")).toBeAttached();
    await shoot("gantt");
  });

  await test.step("the page remembers the view, and a bar opens its task", async () => {
    await page.goto(`/categories/${university.id}`);
    await expect(views.getByRole("button", { name: "Gantt" })).toHaveAttribute("aria-pressed", "true");
    await page.locator(".gantt-row", { hasText: "Chapter 1" }).locator(".gantt-track").click();
    await expect(page).toHaveURL(/\/tasks\/\d+$/);
    await expect(page.getByRole("main")).toContainText("Part of Thesis.");
  });

  await test.step("Next up has the same views", async () => {
    await page.goto("/?view=table");
    const table = page.getByRole("table");
    await expect(table.locator(".task-table-title")).toHaveText(["Thesis", "Chapter 1", "Chapter 2"]);
    await expect(table.getByRole("row", { name: /Thesis/ }).locator(".task-table-rank")).toHaveText("1");
  });
});
