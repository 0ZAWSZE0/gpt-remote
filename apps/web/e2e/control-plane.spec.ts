import { expect } from "@playwright/test";
import { test } from "./fixtures";
import { requireGoldenBaseline } from "./goldens";

test("renders the fixed Owner, Host, and Thread without live credentials", async ({
  page,
  hermetic,
}) => {
  await page.goto(`/thread/${hermetic.fixture.thread.id}`);

  await expect(page.locator(".thread-title")).toHaveText(
    "Hermetic release fixture"
  );
  await expect(page.locator(".host-picker-copy strong")).toHaveText(
    "Fixture Codex Host"
  );
  const browserNow = await page.evaluate(() => Date.now());
  expect(browserNow).toBeGreaterThanOrEqual(hermetic.fixture.now);
  expect(browserNow).toBeLessThan(hermetic.fixture.now + 60_000);
  await expect(page.locator(".thread-row-time").nth(0)).toHaveText("3m");
  await expect(page.locator(".thread-row-time").nth(1)).toHaveText("2h");
  await expect(page.locator(".assistant-message").first()).toContainText(
    "The Web Control Plane is rendering from a deterministic fixture."
  );
  expect(hermetic.controlPlane.connectionCount()).toBe(1);
});
test("desktop dark Thread remains visually stable at 1440x900", async ({
  page,
  hermetic,
}) => {
  const baseline = "thread-desktop-dark-1440x900.png";
  requireGoldenBaseline(baseline);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`/thread/${hermetic.fixture.thread.id}`);
  await expect(page.locator(".thread-title")).toHaveText(
    "Hermetic release fixture"
  );
  await expect(page.locator(".thread-row-title")).toHaveCount(2);
  await expect(page.locator(".assistant-message").first()).toContainText(
    "The Web Control Plane is rendering from a deterministic fixture."
  );

  await page.getByRole("button", { name: "Toggle activity panel" }).click();
  await expect(page.getByRole("tab", { name: "Changes" })).toBeVisible();
  await expect(page.locator(".activity-item").first()).toContainText(
    "playwright.config.ts"
  );
  await page.evaluate(() => document.fonts.ready.then(() => undefined));

  await expect(page).toHaveScreenshot(baseline, { fullPage: false });
});
test("desktop light Thread remains visually stable at 1440x900", async ({
  page,
  hermetic,
}) => {
  const baseline = "thread-desktop-light-1440x900.png";
  requireGoldenBaseline(baseline);
  await page.emulateMedia({ colorScheme: "light" });
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`/thread/${hermetic.fixture.thread.id}`);
  await expect(page.locator(".thread-title")).toHaveText(
    "Hermetic release fixture"
  );
  await expect(page.locator(".thread-row-title")).toHaveCount(2);
  await expect(page.locator(".assistant-message").first()).toContainText(
    "The Web Control Plane is rendering from a deterministic fixture."
  );
  await expect(
    page.getByRole("button", { name: "Toggle activity panel" })
  ).toBeVisible();
  await page.evaluate(() => document.fonts.ready.then(() => undefined));

  await expect(page).toHaveScreenshot(baseline, { fullPage: false });
});
test("phone Thread at 390x844 exercises the drawer, settings, and Activity", async ({
  page,
  hermetic,
}) => {
  const baseline = "thread-phone-dark-390x844.png";
  requireGoldenBaseline(baseline);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`/thread/${hermetic.fixture.thread.id}`);
  await expect(page.locator(".thread-title")).toHaveText(
    "Hermetic release fixture"
  );
  await expect(page.locator(".composer")).toBeVisible();
  await expect(page.locator(".thread-row-title")).toHaveCount(2);
  await expect(page.locator(".sidebar")).not.toHaveClass(/open/);
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  await expect(page).toHaveScreenshot(baseline, { fullPage: false });

  await page
    .locator(".view-topbar")
    .getByRole("button", { name: "Open navigation" })
    .click();
  await expect(page.locator(".sidebar")).toHaveClass(/open/);
  await expect(page.getByPlaceholder("Search threads")).toBeVisible();
  await page.getByPlaceholder("Search threads").fill("Hermetic");
  await expect(page.locator(".thread-row-title")).toHaveText(
    "Hermetic release fixture"
  );
  await page.getByPlaceholder("Search threads").fill("");
  await expect(page.locator(".thread-row-title")).toHaveCount(2);
  await page.getByRole("button", { name: /Navigation fixture/ }).click();
  await expect(page).toHaveURL(/\/thread\/thread-fixture-navigation$/);
  await expect(page.locator(".thread-title")).toHaveText("Navigation fixture");
  await expect(page.locator(".assistant-message").last()).toContainText(
    "This fixed Thread proves drawer navigation without contacting a Codex Host."
  );
  await page
    .locator(".view-topbar")
    .getByRole("button", { name: "Open navigation" })
    .click();
  await page.getByRole("button", { name: /Hermetic release fixture/ }).click();
  await expect(page).toHaveURL(/\/thread\/thread-fixture-001$/);
  await expect(page.locator(".thread-title")).toHaveText(
    "Hermetic release fixture"
  );
  await expect(page.locator(".sidebar")).not.toHaveClass(/open/);

  await page.locator(".model-pill").click();
  await expect(page.locator(".settings-popover")).toBeVisible();
  await expect(page.locator(".settings-popover")).toContainText("Run settings");
  await page.getByRole("button", { name: "Close settings" }).click();
  await expect(page.locator(".settings-popover")).toHaveCount(0);

  await page.getByRole("button", { name: "Toggle activity panel" }).click();
  await expect(page.locator(".activity-panel")).toBeVisible();
  await expect(page.getByRole("tab", { name: "Changes" })).toHaveAttribute(
    "aria-selected",
    "true"
  );
  await expect(page.locator(".activity-panel")).toContainText(
    "playwright.config.ts"
  );
  await page.getByRole("tab", { name: "Terminal" }).click();
  await expect(page.locator(".activity-panel")).toContainText("pnpm test:e2e");
  await page.getByRole("tab", { name: "Tests" }).click();
  await expect(page.locator(".activity-panel")).toContainText("pnpm test:e2e");
  await page.getByRole("tab", { name: "Artifacts" }).click();
  await expect(page.locator(".activity-panel")).toContainText(
    "thread-desktop-dark-1440x900.png"
  );
  await page.getByRole("button", { name: "Close activity panel" }).click();
  await expect(page.locator(".activity-panel")).toHaveCount(0);
});
test("streamed output and the completion notification are rendered from fixture events", async ({
  page,
  hermetic,
}) => {
  await page.goto(`/thread/${hermetic.fixture.thread.id}`);
  const composer = page.getByRole("textbox", { name: "Message Codex" });
  await composer.fill("Stream the fixture response.");
  await page.getByRole("button", { name: "Send message" }).click();
  await expect(page.locator(".typing-row")).toBeVisible();

  hermetic.controlPlane.emitAgentDelta("Release fixture ");
  hermetic.controlPlane.emitAgentDelta("streamed deterministically.");
  await expect(page.locator(".assistant-message").last()).toContainText(
    "Release fixture streamed deterministically."
  );

  hermetic.controlPlane.completeTurn();
  await expect(
    page.getByText("Codex finished a turn.", { exact: true })
  ).toBeVisible();
  await expect(page.locator(".typing-row")).toHaveCount(0);
});
test("approval presentation is backed by fixed fixture requests", async ({
  page,
  hermetic,
}) => {
  await page.goto(`/thread/${hermetic.fixture.thread.id}`);
  await expect(page.locator(".assistant-message").first()).toBeVisible();
  hermetic.controlPlane.requestApproval();

  await expect(
    page
      .getByRole("status")
      .filter({ hasText: "Codex is waiting for your approval." })
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Command approval" })
  ).toBeVisible();
  await expect(page.locator(".approval-card")).toContainText("pnpm test:e2e");
  await expect(page.locator(".approval-card")).toContainText(
    "Verify the hermetic browser suite."
  );

  await page.getByRole("button", { name: "Approve once" }).click();
  await expect
    .poll(() => hermetic.controlPlane.approvalResponses().length)
    .toBe(1);
  expect(hermetic.controlPlane.approvalResponses()[0]).toEqual({
    id: "approval-fixture-001",
    result: { decision: "accept" },
  });
  await expect(page.locator(".approval-card")).toHaveCount(0);
});
test("login and setup forms are password-manager compatible without browser warnings", async ({
  page,
  hermetic,
}) => {
  hermetic.controlPlane.setAuthState({
    authenticated: false,
    configured: true,
  });
  await page.goto("/login");
  await expect(
    page.getByRole("heading", { name: "Welcome back" })
  ).toBeVisible();
  const loginForm = page.locator("form");
  await expect(loginForm.locator('input[name="username"]')).toHaveAttribute(
    "autocomplete",
    "username"
  );
  const loginPassword = loginForm.locator('input[type="password"]');
  await expect(loginPassword).toHaveCount(1);
  await expect(loginPassword).toHaveAttribute(
    "autocomplete",
    "current-password"
  );
  await expect(page.getByRole("button", { name: "Sign in" })).toBeEnabled();

  hermetic.controlPlane.setAuthState({
    authenticated: false,
    configured: false,
  });
  await page.goto("/setup?token=fixture-token");
  await expect(
    page.getByRole("heading", { name: "Set the owner password" })
  ).toBeVisible();
  const setupForm = page.locator("form");
  await expect(setupForm.locator('input[name="username"]')).toHaveAttribute(
    "autocomplete",
    "username"
  );
  const setupPasswords = setupForm.locator('input[type="password"]');
  await expect(setupPasswords).toHaveCount(2);
  await expect(setupPasswords.nth(0)).toHaveAttribute(
    "autocomplete",
    "new-password"
  );
  await expect(setupPasswords.nth(1)).toHaveAttribute(
    "autocomplete",
    "new-password"
  );
  await expect(
    page.getByRole("button", { name: "Create Gateway" })
  ).toBeEnabled();
});
