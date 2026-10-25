import { defineConfig, devices } from "@playwright/test";

// Runs against a running eventually server, by default the container from compose.yml. The
// browsers come from the flake's dev shell (PLAYWRIGHT_BROWSERS_PATH), so @playwright/test is
// pinned to the same version as nixpkgs' playwright-driver.
export default defineConfig({
  testDir: "./tests",
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  use: {
    baseURL: process.env.BASE_URL ?? "http://127.0.0.1:8000",
    trace: "retain-on-failure",
  },
  projects: [
    { name: "desktop", use: { ...devices["Desktop Chrome"], viewport: { width: 1440, height: 900 } } },
    { name: "phone", use: { ...devices["Pixel 7"] } },
  ],
});
