import {
  expect,
  test as base,
  type ConsoleMessage,
  type Page,
} from "@playwright/test";
import {
  installControlPlaneFixture,
  type ControlPlaneFixture,
} from "./control-plane-fixture";
import { FIXTURE, FIXTURE_NOW } from "./fixture-data";

function attachBrowserDiagnostics(page: Page): string[] {
  const errors: string[] = [];

  page.on("console", (message: ConsoleMessage) => {
    if (message.type() === "error" || message.type() === "warning") {
      errors.push(`console.${message.type()}: ${message.text()}`);
    }
  });
  page.on("pageerror", (error) => errors.push(`pageerror: ${error.message}`));
  page.on("response", (response) => {
    if (response.status() >= 400) {
      errors.push(`http.${response.status()}: ${response.url()}`);
    }
  });
  page.on("requestfailed", (request) => {
    const failure = request.failure()?.errorText ?? "unknown failure";
    errors.push(`requestfailed: ${request.url()} (${failure})`);
  });

  return errors;
}

interface HermeticFixtures {
  hermetic: {
    controlPlane: ControlPlaneFixture;
    fixture: typeof FIXTURE;
  };
}

export const test = base.extend<HermeticFixtures>({
  hermetic: async ({ page }, use) => {
    await page.clock.install({ time: FIXTURE_NOW });
    const diagnostics = attachBrowserDiagnostics(page);
    const controlPlane = await installControlPlaneFixture(page);

    await use({ controlPlane, fixture: FIXTURE });

    await controlPlane.dispose();
    expect(
      controlPlane.unexpectedRequests(),
      "unexpected fixture interactions"
    ).toEqual([]);
    expect(diagnostics, "browser diagnostics").toEqual([]);
  },
});

export { expect } from "@playwright/test";
