#!/usr/bin/env node

import { spawnSync } from "node:child_process";
import path from "node:path";
import process from "node:process";

const repoRoot = path.dirname(import.meta.dirname);
const testPath = path.join(repoRoot, "scripts", "lan-readiness.test.mjs");
const engines = ["powershell.exe", "pwsh.exe"];
let failed = false;

for (const engine of engines) {
  console.log(`[lan-tests] START ${engine}`);
  const result = spawnSync(process.execPath, ["--test", testPath], {
    cwd: repoRoot,
    encoding: "utf8",
    env: {
      ...process.env,
      GPT_REMOTE_LAN_PREFLIGHT_ENGINE: engine,
    },
    windowsHide: true,
  });

  if (result.stdout) process.stdout.write(result.stdout);
  if (result.stderr) process.stderr.write(result.stderr);

  if (result.error || result.status !== 0) {
    failed = true;
    console.error(
      `[lan-tests] FAIL ${engine}: ${result.error?.message ?? `exit ${result.status}`}`
    );
    continue;
  }

  console.log(`[lan-tests] PASS ${engine}`);
}

if (failed) {
  console.error("[lan-tests] FAILED: both PowerShell engines must pass");
  process.exitCode = 1;
} else {
  console.log(`[lan-tests] PASSED: ${engines.join(", ")}`);
}
