import { expect, type APIRequestContext, type Page } from "@playwright/test";

// The admin account the server was started with (`just run-prod` and CI use admin/admin).
const admin = {
  username: process.env.E2E_ADMIN_USERNAME ?? "admin",
  password: process.env.E2E_ADMIN_PASSWORD ?? "admin",
};

/** Creates a fresh user through the API, the one step the browser can't do yet (S2). */
export async function createUser(request: APIRequestContext, prefix: string): Promise<string> {
  const username = `${prefix}-${Date.now()}-${Math.floor(Math.random() * 1000)}`;
  const session = await request.post("/api/v1/session", { data: admin });
  expect(session.ok(), "the admin can log in").toBe(true);
  const created = await request.post("/api/v1/users", {
    data: { username, password: "password", time_zone: "Europe/Warsaw" },
  });
  expect(created.status()).toBe(201);
  await request.delete("/api/v1/session");
  return username;
}

/** Logs in through the login page. */
export async function logIn(page: Page, username: string, path = "/") {
  await page.goto(path);
  await expect(page.getByRole("heading", { level: 1, name: "Log in" })).toBeVisible();
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password").fill("password");
  await page.getByRole("button", { name: "Log in" }).click();
}

/** Opens the categories page: from the sidebar on a desktop, from the tab bar on a phone. */
export async function openCategories(page: Page) {
  await page.getByRole("link", { name: /^(Manage categories|Categories)$/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Categories" })).toBeVisible();
}

/** Opens a category's list from the categories page. */
export async function openCategory(page: Page, name: string) {
  await openCategories(page);
  await page.getByRole("main").getByRole("link", { name, exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
}

/** Selects a task's row, which opens its actions. */
export async function selectTask(page: Page, title: string) {
  await page.getByRole("radio", { name: `Select ${title}` }).check();
}

/** Next week's Monday, as `YYYY-MM-DD`, for a soft "next week" deadline. */
export function nextMonday(): string {
  const date = new Date();
  date.setDate(date.getDate() + ((8 - date.getDay()) % 7 || 7));
  return date.toLocaleDateString("sv-SE");
}

/** The first day of next month, as `YYYY-MM-DD`, for a start date that hasn't come yet. */
export function firstOfNextMonth(): string {
  const date = new Date();
  return new Date(date.getFullYear(), date.getMonth() + 1, 1).toLocaleDateString("sv-SE");
}
