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
  const browserNow = await page.evaluate(() => Date.now());
  expect(browserNow).toBeGreaterThanOrEqual(hermetic.fixture.now);
  expect(browserNow).toBeLessThan(hermetic.fixture.now + 60_000);
  await expect(page.locator(".thread-row-time").nth(0)).toHaveText("3 分钟前");
  await expect(page.locator(".thread-row-time").nth(1)).toHaveText("2 小时前");
  await expect(page.locator(".assistant-message").first()).toContainText(
    "The Web Control Plane is rendering from a deterministic fixture."
  );
  expect(hermetic.controlPlane.connectionCount()).toBe(1);
});
test("project section expands by clicking anywhere on its header row", async ({
  page,
  hermetic,
}) => {
  await page.goto(`/thread/${hermetic.fixture.thread.id}`);
  const sidebar = page.locator(".sidebar");
  const heading = sidebar.locator(".sidebar-section-heading").first();
  const toggle = sidebar.getByRole("button", { name: "项目", exact: true });

  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator(".project-folder-row")).toHaveCount(0);

  const box = await heading.boundingBox();
  expect(box).not.toBeNull();
  await page.mouse.click(box!.x + box!.width * 0.65, box!.y + box!.height / 2);

  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(".project-folder-row")).toHaveCount(1);
});
test("project folder expands its child Threads without navigating away", async ({
  page,
  hermetic,
}) => {
  await page.goto("/");
  const sidebar = page.locator(".sidebar");
  const project = sidebar.getByRole("button", {
    name: "gpt-remote",
    exact: true,
  });

  await expect(project).toHaveAttribute("aria-expanded", "false");
  await project.click();

  await expect(project).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(".project-child-list .thread-row")).toHaveCount(2);
  await expect(page).toHaveURL(/\/$/);

  await project.click();
  await expect(project).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator(".project-child-list .thread-row")).toHaveCount(0);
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

  await page.getByRole("button", { name: "切换活动面板" }).click();
  await expect(page.getByRole("tab", { name: "文件变更" })).toBeVisible();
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
    page.getByRole("button", { name: "切换活动面板" })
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
    .getByRole("button", { name: "打开导航" })
    .click();
  await expect(page.locator(".sidebar")).toHaveClass(/open/);
  await expect(page.getByPlaceholder("搜索会话")).toBeVisible();
  await page.getByPlaceholder("搜索会话").fill("Hermetic");
  await expect(
    page.locator(".project-child-list .thread-row-title")
  ).toHaveText("Hermetic release fixture");
  await page.getByPlaceholder("搜索会话").fill("");
  await expect(page.locator(".thread-row-title")).toHaveCount(2);
  await page.getByRole("button", { name: /Navigation fixture/ }).click();
  await expect(page).toHaveURL(/\/thread\/thread-fixture-navigation$/);
  await expect(page.locator(".thread-title")).toHaveText("Navigation fixture");
  await expect(page.locator(".assistant-message").last()).toContainText(
    "This fixed Thread proves drawer navigation without contacting a Codex Host."
  );
  await page
    .locator(".view-topbar")
    .getByRole("button", { name: "打开导航" })
    .click();
  await page.getByRole("button", { name: /Hermetic release fixture/ }).click();
  await expect(page).toHaveURL(/\/thread\/thread-fixture-001$/);
  await expect(page.locator(".thread-title")).toHaveText(
    "Hermetic release fixture"
  );
  await expect(page.locator(".sidebar")).not.toHaveClass(/open/);

  await page.locator(".model-pill").click();
  await expect(page.locator(".settings-popover")).toBeVisible();
  await expect(page.locator(".settings-popover")).toContainText("运行设置");
  await page.keyboard.press("Escape");
  await expect(page.locator(".settings-popover")).toHaveCount(0);

  await page.getByRole("button", { name: "切换活动面板" }).click();
  await expect(page.locator(".activity-panel")).toBeVisible();
  await expect(page.getByRole("tab", { name: "文件变更" })).toHaveAttribute(
    "aria-selected",
    "true"
  );
  await expect(page.locator(".activity-panel")).toContainText(
    "playwright.config.ts"
  );
  await page.getByRole("tab", { name: "终端" }).click();
  await expect(page.locator(".activity-panel")).toContainText("pnpm test:e2e");
  await page.getByRole("tab", { name: "测试" }).click();
  await expect(page.locator(".activity-panel")).toContainText("pnpm test:e2e");
  await page.getByRole("tab", { name: "附件" }).click();
  await expect(page.locator(".activity-panel")).toContainText(
    "thread-desktop-dark-1440x900.png"
  );
  await page.getByRole("button", { name: "关闭活动面板" }).click();
  await expect(page.locator(".activity-panel")).toHaveCount(0);
});
test("streamed output and the completion notification are rendered from fixture events", async ({
  page,
  hermetic,
}) => {
  await page.goto(`/thread/${hermetic.fixture.thread.id}`);
  const composer = page.getByRole("textbox", { name: "给 Codex 发消息" });
  await composer.fill("Stream the fixture response.");
  await page.getByRole("button", { name: "发送消息" }).click();
  await expect(page.locator(".typing-row")).toBeVisible();

  hermetic.controlPlane.emitAgentDelta("Release fixture ");
  hermetic.controlPlane.emitAgentDelta("streamed deterministically.");
  await expect(page.locator(".assistant-message").last()).toContainText(
    "Release fixture streamed deterministically."
  );

  hermetic.controlPlane.completeTurn();
  await expect(
    page.getByText("Codex 已完成本轮。", { exact: true })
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
    page.getByText("Codex 正在等待你的批准。", { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "命令执行批准" })
  ).toBeVisible();
  await expect(page.locator(".approval-card")).toContainText("pnpm test:e2e");
  await expect(page.locator(".approval-card")).toContainText(
    "Verify the hermetic browser suite."
  );

  await page.getByRole("button", { name: "批准一次" }).click();
  await expect
    .poll(() => hermetic.controlPlane.approvalResponses().length)
    .toBe(1);
  expect(hermetic.controlPlane.approvalResponses()[0]).toEqual({
    id: "approval-fixture-001",
    result: { decision: "accept" },
  });
  await expect(page.locator(".approval-card")).toHaveCount(0);
});
test("login form stays compatible while setup points to the Operations App", async ({
  page,
  hermetic,
}) => {
  hermetic.controlPlane.setAuthState({
    authenticated: false,
    configured: true,
  });
  await page.goto("/login");
  await expect(page.getByRole("heading", { name: "欢迎回来" })).toBeVisible();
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
  await expect(page.getByRole("button", { name: "登录" })).toBeEnabled();

  hermetic.controlPlane.setAuthState({
    authenticated: false,
    configured: false,
  });
  await page.goto("/setup?token=fixture-token");
  await expect(
    page.getByRole("heading", { name: "请在本机应用设置密码" })
  ).toBeVisible();
  await expect(page.getByText("服务 → 网页登录密码")).toBeVisible();
  await expect(page.locator('form input[type="password"]')).toHaveCount(0);
});
