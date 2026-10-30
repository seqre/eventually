import { createHmac } from "node:crypto";
import { createServer, type IncomingHttpHeaders } from "node:http";
import type { AddressInfo } from "node:net";

import { expect, test, type Page } from "@playwright/test";

import { createUser, logIn } from "./helpers";

// M12b: the M12a scenario in the browser. A member reads a shared category's history and sees
// who completed what, a search finds a task that was rejected, and a webhook set up in Settings
// receives an event when a task is created.

/** Logs in as a user for the API calls that set a test up. */
async function apiAs(page: Page, username: string) {
  await page.request.post("/api/v1/session", { data: { username, password: "password" } });
}

test("a member reads who completed what in a shared category's history", async ({ page }) => {
  const anna = await createUser(page.request, "anna");
  const ben = await createUser(page.request, "ben");
  await apiAs(page, anna);
  const house = await (await page.request.post("/api/v1/categories", { data: { name: "House" } })).json();
  await page.request.post(`/api/v1/categories/${house.id}/members`, { data: { username: ben } });
  const gutters = await (
    await page.request.post("/api/v1/tasks", { data: { title: "Clean the gutters", category_id: house.id, effort: 2 } })
  ).json();
  await page.request.delete("/api/v1/session");
  await apiAs(page, ben);
  await page.request.patch(`/api/v1/tasks/${gutters.id}`, { data: { title: "Clean the gutters and drains" } });
  await page.request.post(`/api/v1/tasks/${gutters.id}/complete`);
  await page.request.delete("/api/v1/session");

  await logIn(page, anna, `/categories/${house.id}`);
  await expect(page.getByRole("heading", { level: 1, name: "House" })).toBeVisible();
  await page.getByRole("main").getByRole("link", { name: "History", exact: true }).click();
  await expect(page).toHaveURL(new RegExp(`/categories/${house.id}/history$`));
  const entries = page.locator(".history-entry");
  await expect(entries.first()).toContainText(`${ben} completed Clean the gutters and drains.`);
  await expect(entries.nth(1)).toContainText(`${ben} changed Clean the gutters and drains.`);
  const changes = entries.nth(1).locator(".history-changes");
  await expect(changes.locator("dt")).toHaveText(["Title"]);
  await expect(changes.locator(".was")).toHaveText("Clean the gutters");
  await expect(page.locator(".history")).toContainText("You added Clean the gutters.");
  await expect(page.locator(".history")).toContainText(`You shared House with ${ben}.`);

  // the task's own page has the same story, without the way to itself
  await entries.first().getByRole("link", { name: "Clean the gutters and drains" }).click();
  const history = page.locator(".task-history");
  await expect(history.locator(".history-entry").first()).toContainText(`${ben} completed Clean the gutters and drains.`);
  await expect(history.getByRole("link", { name: "Clean the gutters and drains" })).toHaveCount(0);

  // the feed across categories, narrowed to what Ben did
  await page.goto("/history");
  await expect(page.getByRole("heading", { level: 1, name: "History" })).toBeVisible();
  await page.getByRole("combobox", { name: "By", exact: true }).selectOption({ label: `by ${ben}` });
  await expect(page).toHaveURL(/by=\d+/);
  await expect(page.locator(".history-entry")).toHaveCount(2);
  await expect(page.locator(".history-entry").first()).toContainText("House");
});

test("a search finds a task that was rejected", async ({ page }, testInfo) => {
  const anna = await createUser(page.request, "anna");
  await apiAs(page, anna);
  const inbox = (await (await page.request.get("/api/v1/categories")).json())[0];
  const dentist = await (await page.request.post("/api/v1/tasks", { data: { title: "Book the dentist", category_id: inbox.id } })).json();
  await page.request.post(`/api/v1/tasks/${dentist.id}/reject`);
  await page.request.post("/api/v1/tasks", { data: { title: "Find a dentist nearby", category_id: inbox.id } });
  await page.request.post("/api/v1/tasks", { data: { title: "Renew the gym pass", category_id: inbox.id } });
  await page.request.delete("/api/v1/session");

  await logIn(page, anna);
  await expect(page.getByRole("heading", { level: 1, name: "Next up" })).toBeVisible();
  if (testInfo.project.name === "phone") {
    await page.getByRole("link", { name: "Search", exact: true }).click();
    await page.getByRole("main").getByRole("searchbox", { name: "Search tasks" }).fill("DENT");
  } else {
    // "/" goes to the sidebar's field, and typing there opens the search page
    await page.keyboard.press("/");
    await page.keyboard.type("DENT");
    await page.keyboard.press("Enter");
  }
  await expect(page).toHaveURL(/\/search\?q=DENT/);
  const rows = page.locator(".search-row");
  await expect(rows).toHaveCount(2);
  await expect(rows.first()).toContainText("Find a dentist nearby");
  await expect(rows.nth(1)).toContainText("Book the dentist");
  await expect(rows.nth(1)).toContainText(/rejected/);
  await expect(rows.nth(1).locator("b")).toHaveText("dent");

  await page.getByRole("button", { name: "Closed", exact: true }).click();
  await expect(rows).toHaveCount(1);
  await expect(page).toHaveURL(/state=closed/);
  await page.getByRole("main").getByRole("searchbox", { name: "Search tasks" }).fill("dentsit");
  await expect(page.locator(".search-empty")).toContainText("Nothing has dentsit in its title.");
  await page.getByRole("main").getByRole("searchbox", { name: "Search tasks" }).fill("book dent");
  await rows.first().getByRole("link").click();
  await expect(page.getByRole("heading", { level: 1, name: "Task" })).toBeVisible();
});

/** A receiver for webhooks on this machine, keeping what it gets. */
async function receiver() {
  const received: { headers: IncomingHttpHeaders; body: string }[] = [];
  const server = createServer((request, response) => {
    let body = "";
    request.on("data", (chunk) => (body += chunk));
    request.on("end", () => {
      received.push({ headers: request.headers, body });
      response.writeHead(204).end();
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as AddressInfo;
  return { url: `http://127.0.0.1:${port}/hook`, received, close: () => server.close() };
}

test("a webhook set up in Settings receives an event when a task is created", async ({ page }) => {
  const hook = await receiver();
  try {
    const anna = await createUser(page.request, "anna");
    await logIn(page, anna, "/settings");
    await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
    const section = page.locator("#webhooks");
    await expect(section).toContainText("None yet.");
    await section.getByRole("link", { name: "Add a webhook" }).click();

    await expect(page.getByRole("heading", { level: 1, name: "New webhook" })).toBeVisible();
    await page.getByLabel("Name").fill("Done log");
    await page.getByLabel("Address").fill(hook.url);
    // only some kinds: nothing ticked yet can't be sent
    await page.getByText("Only some", { exact: true }).click();
    await expect(page.getByRole("alert")).toContainText("Nothing to send.");
    await page.getByRole("checkbox", { name: "Added" }).check();
    await page.getByRole("button", { name: "Add webhook" }).click();

    await expect(page.getByRole("heading", { level: 1, name: "Done log" })).toBeVisible();
    const secret = await page.getByLabel("Secret", { exact: true }).inputValue();
    expect(secret).toMatch(/^whsec_/);
    await expect(page.locator(".people-empty")).toContainText("Nothing sent yet.");

    // a task added in the app
    const inbox = (await (await page.request.get("/api/v1/categories")).json())[0];
    await page.request.post("/api/v1/tasks", { data: { title: "Water the plants", category_id: inbox.id } });
    await expect.poll(() => hook.received.length, { timeout: 15_000 }).toBe(1);
    const { headers, body } = hook.received[0];
    const event = JSON.parse(body);
    expect(event.type).toBe("task.created");
    expect(event.data.entry.title).toBe("Water the plants");
    expect(event.data.after.title).toBe("Water the plants");
    // signed the Standard Webhooks way, with the secret shown once
    const signed = `${headers["webhook-id"]}.${headers["webhook-timestamp"]}.${body}`;
    const key = Buffer.from(secret.slice("whsec_".length), "base64");
    const signature = createHmac("sha256", key).update(signed).digest("base64");
    expect(headers["webhook-signature"]).toBe(`v1,${signature}`);

    // the delivery shows on its page, and a test goes out too
    await page.reload();
    await expect(page.getByLabel("Secret", { exact: true })).toHaveCount(0);
    await expect(page.locator(".delivery").first()).toContainText("Delivered");
    await expect(page.locator(".delivery").first()).toContainText("task.created");
    await page.getByRole("button", { name: "Send a test" }).click();
    await expect(page.locator(".push-test")).toContainText("Sent a test.");
    await expect(page.locator(".delivery").first()).toContainText("webhook.test");
    await expect.poll(() => hook.received.length, { timeout: 15_000 }).toBe(2);

    // paused, it sends nothing
    await page.getByText("send nothing for now").click();
    await page.getByRole("button", { name: "Save webhook" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
    await page.request.post("/api/v1/tasks", { data: { title: "Feed the cat", category_id: inbox.id } });

    await page.getByRole("link", { name: "Back to Settings" }).click();
    const row = page.locator("#webhooks .people-row");
    await expect(row).toContainText("Done log");
    await expect(row).toContainText("Paused");
    await expect(row).toContainText("Added");

    // deleting asks first, then it's gone
    await row.getByRole("link", { name: "Open Done log" }).click();
    await page.getByRole("button", { name: "Delete this webhook" }).click();
    await expect(page.locator(".form-confirm").filter({ hasText: "Delete this webhook?" })).toBeVisible();
    await page.getByRole("button", { name: "Delete this webhook" }).click();
    await expect(page.locator("#webhooks")).toContainText("None yet.");
    expect(hook.received.length).toBe(2);

    // the history of Anna's own settings says so
    await page.getByRole("link", { name: "Your history" }).click();
    await expect(page.locator(".history")).toContainText("You deleted the webhook Done log.");
    await expect(page.locator(".history")).toContainText("You added the webhook Done log.");
  } finally {
    hook.close();
  }
});
