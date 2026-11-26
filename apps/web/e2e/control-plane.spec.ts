import { expect, test, type Page } from "@playwright/test";

const password = process.env.GPT_REMOTE_E2E_PASSWORD;
const seededThreadId = process.env.GPT_REMOTE_E2E_THREAD_ID;

async function signIn(page: Page): Promise<void> {
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Password" }).fill(password ?? "");
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.waitForURL("/");
  await expect(page.locator(".connection-pill.connected")).toBeVisible();
}

async function openSeededThread(page: Page): Promise<void> {
  if (!seededThreadId) throw new Error("GPT_REMOTE_E2E_THREAD_ID is required");
  await page.goto(`/thread/${encodeURIComponent(seededThreadId)}`);
  await expect(page.locator(".thread-title")).toBeVisible();
  await expect(page.locator(".assistant-message").first()).toBeVisible();
}

function collectBrowserErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error" || message.type() === "warning") {
      errors.push(`console.${message.type()}: ${message.text()}`);
    }
  });
  page.on("pageerror", (error) => errors.push(`pageerror: ${error.message}`));
  page.on("response", (response) => {
    if (response.status() >= 400) errors.push(`http.${response.status()}: ${response.url()}`);
  });
  return errors;
}

test.describe("real Web Control Plane", () => {
  test.skip(!password, "GPT_REMOTE_E2E_PASSWORD is required for real Gateway authentication");

  test("desktop Thread remains visually stable and free of browser errors", async ({ page }) => {
    const errors = collectBrowserErrors(page);
    await page.setViewportSize({ width: 1440, height: 900 });
    await signIn(page);
    await openSeededThread(page);
    await expect(page.locator(".thread-row").first()).toBeVisible();
    await page.getByRole("textbox", { name: "Search threads" }).fill(process.env.GPT_REMOTE_E2E_THREAD_SEARCH ?? "hello from remote");
    await expect(page.locator(".thread-row-title", { hasText: process.env.GPT_REMOTE_E2E_THREAD_SEARCH ?? "hello from remote" })).toBeVisible();
    await page.addStyleTag({ content: ".thread-row-time { visibility: hidden; }" });
    await page.getByRole("button", { name: "Toggle activity panel" }).click();
    await expect(page.getByRole("tab", { name: "Changes" })).toBeVisible();
    await expect(page.locator(".activity-panel")).toBeVisible();
    await page.waitForTimeout(300);
    await expect(page).toHaveScreenshot("thread-desktop-dark-1440x900.png");
    expect(errors).toEqual([]);
  });

  test("system light theme follows the OS preference", async ({ page }) => {
    await page.emulateMedia({ colorScheme: "light" });
    await page.setViewportSize({ width: 1440, height: 900 });
    await signIn(page);
    await openSeededThread(page);
    await expect(page.locator(".thread-row").first()).toBeVisible();
    const search = process.env.GPT_REMOTE_E2E_THREAD_SEARCH ?? "hello from remote";
    await page.getByRole("textbox", { name: "Search threads" }).fill(search);
    await expect(page.locator(".thread-row-title", { hasText: search })).toBeVisible();
    await page.addStyleTag({ content: ".thread-row-time { visibility: hidden; }" });
    await expect(page.getByRole("button", { name: "Toggle activity panel" })).toBeVisible();
    await page.waitForTimeout(300);
    await expect(page).toHaveScreenshot("thread-desktop-light-1440x900.png");
  });
  test("phone Thread uses the single-column layout, drawer, and bottom sheets", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await signIn(page);
    await openSeededThread(page);
    await expect(page.locator(".sidebar")).not.toHaveClass(/open/);
    await expect(page.locator(".composer")).toBeVisible();
    await page.waitForTimeout(300);
    await expect(page).toHaveScreenshot("thread-phone-dark-390x844.png");

    await page.locator(".view-topbar").getByRole("button", { name: "Open navigation" }).click();
    await expect(page.locator(".sidebar")).toBeVisible();
    await page.getByRole("button", { name: "Close navigation" }).click();
    await expect(page.locator(".sidebar")).not.toHaveClass(/open/);

    await page.getByRole("button", { name: /deepseek-flash|Model/i }).click();
    await expect(page.locator(".settings-popover")).toBeVisible();
    await page.getByRole("button", { name: "Close settings" }).click();
    await expect(page.locator(".settings-popover")).not.toBeVisible();

    await page.addStyleTag({ content: ".thread-row-time { visibility: hidden; }" });
    await page.getByRole("button", { name: "Toggle activity panel" }).click();
    await expect(page.getByRole("tab", { name: "Changes" })).toBeVisible();
    await page.getByRole("button", { name: "Close activity panel" }).click();
    await expect(page.locator(".activity-panel")).not.toBeVisible();
  });

  test("login page has no failed requests or form warnings", async ({ page }) => {
    const errors = collectBrowserErrors(page);
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/login");
    await expect(page.getByRole("heading", { name: "Welcome back" })).toBeVisible();
    const rootResponse = await page.request.get("/");
    expect(rootResponse.status()).toBe(200);
    expect(await rootResponse.text()).toContain("GPT Remote");
    await page.waitForTimeout(300);
    expect(errors).toEqual([]);
  });

  test("a prompt reaches a real Codex Host and streams a response", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await signIn(page);
    const projectSelect = page.getByRole("combobox").first();
    await expect(projectSelect).toBeVisible();
    await projectSelect.selectOption({ label: "gpt-remote" });
    const marker = `remote-e2e-${Date.now()}`;
    await page.getByRole("textbox", { name: "Message Codex" }).fill(`Reply with exactly: ${marker}`);
    await page.getByRole("button", { name: "Send message" }).click();
    await page.waitForURL(/\/thread\//, { timeout: 120_000 });
    await expect(page.locator(".user-message").last()).toContainText(marker);
    const completionToast = page.getByText("Codex finished a turn.").waitFor({ state: "visible", timeout: 120_000 });
    await expect(page.locator(".assistant-message").last()).toContainText(marker, { timeout: 120_000 });
    await completionToast;
  });
});