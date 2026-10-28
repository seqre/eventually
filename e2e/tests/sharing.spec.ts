import { expect, test, type Page } from "@playwright/test";

import { createUser, logIn, selectTask } from "./helpers";

// M8b: the admin invites a second user from the admin page, that user sets up their account,
// and the M8a scenario works in the browser: two users share "House", reorder it and get the
// same order, and one claims a task from Up for grabs and it moves into their Next up.

const admin = {
  username: process.env.E2E_ADMIN_USERNAME ?? "admin",
  password: process.env.E2E_ADMIN_PASSWORD ?? "admin",
};

/** The order of House's ordered section, by title alone, without who each task is for. */
async function order(page: Page): Promise<string[]> {
  return page
    .locator('[data-section="ordered"] .task-list-title')
    .evaluateAll((titles) => titles.map((title) => title.firstChild?.textContent ?? ""));
}

test("two users share House, reorder it, and one claims a task", async ({ page, request, browser }, testInfo) => {
  const shoot = async (on: Page, name: string) => {
    await on.evaluate(() => document.fonts.ready);
    await on.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage: true });
  };

  // Anna has House with three tasks, none of them in an order yet
  const anna = await createUser(request, "anna");
  await request.post("/api/v1/session", { data: { username: anna, password: "password" } });
  const house = await (await request.post("/api/v1/categories", { data: { name: "House" } })).json();
  for (const [title, deadline] of [
    ["Fix the sink", null],
    ["Paint the fence", null],
    ["Pay the bills", { type: "hard", date: "2026-11-30" }],
  ] as const) {
    await request.post("/api/v1/tasks", { data: { title, deadline, effort: 1, category_id: house.id } });
  }
  await request.delete("/api/v1/session");

  const ben = `ben-${Date.now()}-${Math.floor(Math.random() * 1000)}`;
  let link = "";
  await test.step("the admin makes an invitation on the admin page", async () => {
    await page.goto("/admin/invitations");
    await page.getByLabel("Username").fill(admin.username);
    await page.getByLabel("Password").fill(admin.password);
    await page.getByRole("button", { name: "Log in" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Invitations" })).toBeVisible();
    await page.getByLabel("Who it’s for").fill("Ben");
    await page.getByRole("button", { name: "Make an invitation" }).click();
    await expect(page.locator(".link-box")).toContainText("Send this link to Ben yourself");
    link = await page.getByLabel("Link", { exact: true }).inputValue();
    expect(link).toMatch(/\/join\/[0-9a-f]{64}$/);
    await expect(page.locator(".people-row").first()).toContainText("works until");
    await shoot(page, "sharing-invitation");
  });

  const benContext = await browser.newContext({ ...testInfo.project.use });
  const benPage = await benContext.newPage();
  await test.step("Ben sets up his account with the link", async () => {
    await benPage.goto(link);
    await expect(benPage.getByRole("heading", { level: 1, name: "Set up your account" })).toBeVisible();
    await benPage.getByLabel("Username").fill(ben);
    await benPage.getByLabel("Your name").fill("Ben");
    await benPage.getByLabel("Password").fill("password");
    await shoot(benPage, "sharing-join");
    await benPage.getByRole("button", { name: "Set up my account" }).click();
    await expect(benPage.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
    // the invitation works once
    await page.reload();
    await expect(page.locator(".people-row").filter({ hasText: `used by @${ben}` })).toBeVisible();
    await page.request.delete("/api/v1/session");
  });

  await test.step("Anna shares House with Ben, putting its tasks up for grabs", async () => {
    await logIn(page, anna, `/categories/${house.id}`);
    await page.getByRole("link", { name: "Sharing" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "House" })).toBeVisible();
    await page.getByLabel("Share with").fill(ben);
    await expect(page.getByRole("group", { name: "House has 3 open tasks." })).toBeVisible();
    await page.getByLabel("Put them up for grabs").check();
    await page.getByRole("button", { name: "Share" }).click();
    await expect(page.getByRole("status")).toContainText("Shared with Ben.");
    await expect(page.getByRole("list", { name: "Members" })).toContainText("Editor");
    await shoot(page, "sharing-members");
  });

  await test.step("Ben orders House, and Anna sees the same order", async () => {
    await benPage.goto(`/categories/${house.id}`);
    await expect(benPage.getByRole("heading", { level: 1, name: "House" })).toBeVisible();
    await expect(benPage.locator(".task-list-row").filter({ hasText: "Fix the sink" })).toContainText("up for grabs");
    await selectTask(benPage, "Paint the fence");
    await benPage.getByRole("button", { name: "Put first" }).click();
    await expect.poll(() => order(benPage)).toEqual(["Paint the fence"]);
    await selectTask(benPage, "Fix the sink");
    await benPage.getByRole("button", { name: "Put last" }).click();
    await expect.poll(() => order(benPage)).toEqual(["Paint the fence", "Fix the sink"]);

    await page.goto(`/categories/${house.id}`);
    await expect.poll(() => order(page)).toEqual(["Paint the fence", "Fix the sink"]);
    await shoot(page, "sharing-house");
  });

  await test.step("Ben sees who shares House, and can only leave it", async () => {
    await benPage.getByRole("link", { name: "Sharing" }).click();
    await expect(benPage.getByRole("main")).toContainText(`${anna} shares it with you.`);
    await expect(benPage.getByRole("button", { name: "Leave House" })).toBeVisible();
    await expect(benPage.getByLabel("Share with")).toHaveCount(0);
    await expect(benPage.getByRole("button", { name: /^Remove/ })).toHaveCount(0);
    await benPage.goto(`/categories/${house.id}/edit`);
    await expect(benPage.getByRole("main")).toContainText("Only its owner can rename, move or delete House.");
    await expect(benPage.getByLabel("Name")).toHaveCount(0);
  });

  await test.step("Ben claims a task from Up for grabs, and it is in his Next up", async () => {
    await benPage.goto("/");
    await expect(benPage.locator(".task-list-row").filter({ hasText: "Pay the bills" })).toHaveCount(0);
    // the sidebar on a desktop, the line at the top of Next up on a phone
    await benPage.getByRole("link", { name: /up for grabs/i }).click();
    await expect(benPage.getByRole("heading", { level: 1, name: "Up for grabs" })).toBeVisible();
    await expect(benPage.locator(".grabs-item")).toHaveCount(3);
    await shoot(benPage, "sharing-up-for-grabs");
    await benPage.getByRole("button", { name: "Claim Pay the bills" }).click();
    await expect(benPage.getByRole("status")).toContainText("Pay the bills is yours now, in your Next up.");
    await expect(benPage.locator(".grabs-item")).toHaveCount(2);

    // a task nobody has claimed says so on its page, and can be given to someone there
    await benPage.getByRole("link", { name: "Fix the sink" }).click();
    await expect(benPage.getByRole("main")).toContainText("Nobody has claimed it yet.");
    await expect(benPage.getByLabel("Assigned to")).toHaveValue("");
    await shoot(benPage, "sharing-task");

    await benPage.goto("/");
    await expect(benPage.locator(".task-list-row").filter({ hasText: "Pay the bills" })).toBeVisible();
    // Anna's list says it's Ben's now
    await page.reload();
    await expect(page.locator(".task-list-row").filter({ hasText: "Pay the bills" }).locator(".person")).toHaveText(
      /^B/,
    );
  });

  await benContext.close();
});

test("the admin gives a password link, deactivates an account and sets the weights", async ({ page, request, browser }, testInfo) => {
  const shoot = async (on: Page, name: string) => {
    await on.evaluate(() => document.fonts.ready);
    await on.screenshot({ path: testInfo.outputPath(`${name}-${testInfo.project.name}.png`), fullPage: true });
  };
  const carol = await createUser(request, "carol");

  await page.goto("/admin");
  await page.getByLabel("Username").fill(admin.username);
  await page.getByLabel("Password").fill(admin.password);
  await page.getByRole("button", { name: "Log in" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Accounts" })).toBeVisible();
  const row = page.locator(".people-row").filter({ hasText: `@${carol}` });

  let link = "";
  await test.step("a password link sets a new password", async () => {
    await row.getByRole("button", { name: `Password link: ${carol}` }).click();
    await expect(row.locator(".link-box")).toContainText("logs them out everywhere else");
    link = await row.getByLabel("Link", { exact: true }).inputValue();
    await shoot(page, "admin-accounts");

    const other = await browser.newContext({ ...testInfo.project.use });
    const theirs = await other.newPage();
    await theirs.goto(link);
    await expect(theirs.getByRole("heading", { level: 1, name: "New password" })).toBeVisible();
    await expect(theirs.getByRole("main")).toContainText(`For ${carol}.`);
    await theirs.getByLabel("New password").fill("a new password");
    await theirs.getByRole("button", { name: "Set the password" }).click();
    await expect(theirs.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
    // the link worked once
    await theirs.goto(link);
    await expect(theirs.getByRole("heading", { level: 1, name: "This link was used" })).toBeVisible();
    await other.close();
  });

  await test.step("a deactivated account can't log in", async () => {
    await row.getByRole("button", { name: `Deactivate: ${carol}` }).click();
    await expect(row).toContainText("deactivated: can’t log in");
    const refused = await request.post("/api/v1/session", { data: { username: carol, password: "a new password" } });
    expect(refused.status()).toBe(401);
    await row.getByRole("button", { name: `Reactivate: ${carol}` }).click();
    await expect(row).not.toContainText("deactivated");
  });

  await test.step("the ranking weights", async () => {
    await page.getByRole("link", { name: "Ranking" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Ranking" })).toBeVisible();
    const hard = page.getByLabel("Hard deadline weight");
    await expect(hard).toHaveValue(/\d/);
    await hard.fill("-1");
    await expect(page.getByRole("alert")).toContainText("That isn’t a weight.");
    // saving the usual weights leaves the rankings of the tests running beside this one alone
    await page.getByRole("button", { name: "Back to the usual weights" }).click();
    await expect(hard).toHaveValue("1.5");
    await page.getByRole("button", { name: "Save ranking weights" }).click();
    await expect(page.getByRole("status")).toContainText("Saved.");
    await shoot(page, "admin-ranking");
  });
});
