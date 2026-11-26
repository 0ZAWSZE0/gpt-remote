import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const screenshotDirectory = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  "__screenshots__"
);

export function isGoldenUpdateInvocation(): boolean {
  return process.argv.includes("--update-snapshots=all");
}

export function goldenPath(name: string): string {
  return path.join(screenshotDirectory, name);
}

export function requireGoldenBaseline(name: string): void {
  if (isGoldenUpdateInvocation()) return;
  const baseline = goldenPath(name);
  if (!existsSync(baseline)) {
    throw new Error(
      `Missing committed Golden baseline: ${baseline}. Run pnpm test:e2e:update explicitly.`
    );
  }
}
