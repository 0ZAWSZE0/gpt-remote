import { defineConfig, devices } from "@playwright/test";

const baseURL = process.env.GPT_REMOTE_LIVE_GATEWAY_URL;
if (!baseURL) {
  throw new Error(
    "Run the live smoke through pnpm live:smoke so its prerequisites are checked first."
  );
}

export default defineConfig({
  testDir: "./e2e-live",
  testMatch: "**/*.live.spec.ts",
  fullyParallel: false,
  forbidOnly: true,
  workers: 1,
  retries: 0,
  timeout: 240_000,
  expect: {
    timeout: 120_000,
  },
  outputDir:
    process.env.GPT_REMOTE_LIVE_OUTPUT_DIR ??
    "../../.scratch/live-smoke/results",
  reporter: [["line"]],
  use: {
    ...devices["Desktop Chrome"],
    baseURL,
    locale: "en-US",
    timezoneId: "UTC",
    colorScheme: "dark",
    reducedMotion: "reduce",
    trace: "off",
    video: "off",
    screenshot: "off",
    navigationTimeout: 120_000,
  },
});
