#!/usr/bin/env node

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import process from "node:process";
import test from "node:test";

const verifierPath = path.join(import.meta.dirname, "verify.mjs");

function writeFiles(root, files) {
  for (const [relativePath, contents] of Object.entries(files)) {
    const absolutePath = path.join(root, relativePath);
    mkdirSync(path.dirname(absolutePath), { recursive: true });
    writeFileSync(absolutePath, contents);
  }
}

function createFixture() {
  const fixtureRoot = mkdtempSync(
    path.join(tmpdir(), "gpt-remote-verification-")
  );
  const repository = path.join(fixtureRoot, "repository");
  const bin = path.join(fixtureRoot, "bin");
  const log = path.join(fixtureRoot, "commands.jsonl");

  mkdirSync(repository);
  mkdirSync(bin);
  execFileSync("git", ["init", "--quiet"], { cwd: repository });
  writeFiles(repository, {
    ".gitignore": ".scratch/\n",
    "docs/features/release-hardening/spec.md": "# Release Hardening\n",
    "docs/features/release-hardening/map.md": "# Map\n",
    "docs/features/release-hardening/issues/01-fixture.md": "# Fixture\n",
  });
  execFileSync("git", ["-c", "core.autocrlf=false", "add", "--all"], {
    cwd: repository,
  });

  const commandRunner = path.join(bin, "fake-command.mjs");
  writeFileSync(
    commandRunner,
    `#!/usr/bin/env node\n` +
      `import { appendFileSync, writeFileSync } from "node:fs";\n` +
      `import path from "node:path";\n` +
      `const [tool, ...args] = process.argv.slice(2);\n` +
      `appendFileSync(process.env.VERIFY_TEST_LOG, JSON.stringify({ tool, args }) + "\\n");\n` +
      `if (process.env.VERIFY_TEST_FAIL_TOOL === tool) {\n` +
      `  console.error("simulated " + tool + " failure");\n` +
      `  process.exit(23);\n` +
      `}\n` +
      `if (process.env.VERIFY_TEST_FAIL_ARG && args.join(" ").includes(process.env.VERIFY_TEST_FAIL_ARG)) {\n` +
      `  console.error("simulated argument failure: " + process.env.VERIFY_TEST_FAIL_ARG);\n` +
      `  process.exit(24);\n` +
      `}\n` +
      `if (process.env.VERIFY_TEST_CREATE_FILE && tool === "pnpm") {\n` +
      `  writeFileSync(path.join(process.cwd(), process.env.VERIFY_TEST_CREATE_FILE), "unexpected\\n");\n` +
      `}\n`
  );

  for (const tool of ["pnpm", "cargo", "powershell"]) {
    if (process.platform === "win32") {
      writeFileSync(
        path.join(bin, `${tool}.cmd`),
        `@echo off\r\n` +
          `"${process.execPath}" "${commandRunner}" ${tool} %*\r\n`
      );
    } else {
      const executable = path.join(bin, tool);
      writeFileSync(
        executable,
        `#!/usr/bin/env node\n` +
          `import { appendFileSync, writeFileSync } from "node:fs";\n` +
          `import path from "node:path";\n` +
          `const args = process.argv.slice(2);\n` +
          `appendFileSync(process.env.VERIFY_TEST_LOG, JSON.stringify({ tool: "${tool}", args }) + "\\n");\n` +
          `if (process.env.VERIFY_TEST_FAIL_TOOL === "${tool}") {\n` +
          `  console.error("simulated ${tool} failure");\n` +
          `  process.exit(23);\n` +
          `}\n` +
          `if (process.env.VERIFY_TEST_FAIL_ARG && args.join(" ").includes(process.env.VERIFY_TEST_FAIL_ARG)) {\n` +
          `  console.error("simulated argument failure: " + process.env.VERIFY_TEST_FAIL_ARG);\n` +
          `  process.exit(24);\n` +
          `}\n` +
          `if (process.env.VERIFY_TEST_CREATE_FILE && "${tool}" === "pnpm") {\n` +
          `  writeFileSync(path.join(process.cwd(), process.env.VERIFY_TEST_CREATE_FILE), "unexpected\\n");\n` +
          `}\n`
      );
      chmodSync(executable, 0o755);
    }
  }

  return { fixtureRoot, repository, bin, log };
}

function fixtureEnvironment(fixture, overrides = {}) {
  const environment = { ...process.env };
  for (const key of Object.keys(environment)) {
    if (key.toLowerCase() === "path") {
      delete environment[key];
    }
  }
  environment.PATH = `${fixture.bin}${path.delimiter}${process.env.PATH ?? ""}`;
  environment.VERIFY_TEST_LOG = fixture.log;
  return { ...environment, ...overrides };
}

function runVerifier(fixture, overrides = {}, profile = "full") {
  return spawnSync(process.execPath, [verifierPath, "--profile", profile], {
    cwd: fixture.repository,
    encoding: "utf8",
    env: fixtureEnvironment(fixture, overrides),
  });
}

test("full verification reports every layer and succeeds", () => {
  const fixture = createFixture();
  try {
    const result = runVerifier(fixture);

    assert.equal(result.status, 0, result.stderr);
    for (const layer of [
      "TypeScript",
      "Rust",
      "PowerShell",
      "Browser E2E",
      "LAN",
      "Tracker",
      "Worktree",
    ]) {
      assert.match(result.stdout, new RegExp(`\\[verify\\] PASS ${layer}`));
    }
    assert.match(result.stdout, /\[verify\] PASSED: full profile/);

    const commands = new Set(
      readFileSync(fixture.log, "utf8")
        .trim()
        .split("\n")
        .map((line) => {
          const call = JSON.parse(line);
          return `${call.tool} ${call.args.join(" ")}`;
        })
    );
    for (const required of [
      "pnpm --filter @gpt-remote/protocol build",
      "pnpm --filter @gpt-remote/protocol typecheck",
      "pnpm --filter @gpt-remote/protocol lint",
      "pnpm --filter @gpt-remote/protocol test",
      "pnpm --filter @gpt-remote/gateway build",
      "pnpm --filter @gpt-remote/gateway typecheck",
      "pnpm --filter @gpt-remote/gateway lint",
      "pnpm --filter @gpt-remote/gateway test",
      "pnpm --filter @gpt-remote/web build",
      "pnpm --filter @gpt-remote/web typecheck",
      "pnpm --filter @gpt-remote/web lint",
      "pnpm --filter @gpt-remote/web test",
      "pnpm --filter @gpt-remote/web test:e2e",
      "pnpm test:lan",
      "cargo fmt --manifest-path apps/host-agent/Cargo.toml -- --check",
      "cargo clippy --manifest-path apps/host-agent/Cargo.toml --all-targets -- -D warnings",
      "cargo test --manifest-path apps/host-agent/Cargo.toml",
      "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/check-powershell-syntax.ps1",
      "pnpm test:tracker",
      "pnpm check:tracker",
      "pnpm test:verify",
    ]) {
      assert.ok(commands.has(required), `missing command: ${required}`);
    }
  } finally {
    rmSync(fixture.fixtureRoot, { recursive: true, force: true });
  }
});

function runVerifierFromModifiedSource(fixture, mutateSource) {
  const modifiedPath = path.join(fixture.fixtureRoot, "verify-modified.mjs");
  const source = readFileSync(verifierPath, "utf8");
  const modified = mutateSource(source);
  assert.notEqual(modified, source, "verifier source mutation did not apply");
  writeFileSync(modifiedPath, modified);

  return spawnSync(process.execPath, [modifiedPath, "--profile", "full"], {
    cwd: fixture.repository,
    encoding: "utf8",
    env: fixtureEnvironment(fixture),
  });
}

test("full verification rejects omission of each required release layer", () => {
  const requiredCommands = [
    ["      commands: [webE2e],", "      commands: [],", "web e2e"],
    ["      commands: [lanTests],", "      commands: [],", "LAN command-boundary tests"],
  ];

  for (const [present, omitted, label] of requiredCommands) {
    const fixture = createFixture();
    try {
      const result = runVerifierFromModifiedSource(fixture, (source) =>
        source.replace(present, omitted)
      );
      const output = `${result.stdout}${result.stderr}`;

      assert.equal(result.status, 1, output);
      assert.match(
        output,
        new RegExp(`missing required full-profile command: ${label}`)
      );
      assert.match(output, /\[verify\] FAILED: full profile/);
    } finally {
      rmSync(fixture.fixtureRoot, { recursive: true, force: true });
    }
  }
});

test("failure of each new release layer fails the full gate", () => {
  for (const [argument, layer] of [
    ["test:e2e", "Browser E2E"],
    ["test:lan", "LAN"],
  ]) {
    const fixture = createFixture();
    try {
      const result = runVerifier(fixture, {
        VERIFY_TEST_FAIL_ARG: argument,
      });
      const output = `${result.stdout}${result.stderr}`;

      assert.equal(result.status, 1, output);
      assert.ok(output.includes(`[verify] FAIL ${layer}`), output);
      assert.match(output, /\[verify\] PASS Tracker/);
      assert.match(output, /\[verify\] FAILED: full profile/);
    } finally {
      rmSync(fixture.fixtureRoot, { recursive: true, force: true });
    }
  }
});

test("verification fails if a child command changes the worktree", () => {
  const fixture = createFixture();
  try {
    const result = runVerifier(fixture, {
      VERIFY_TEST_CREATE_FILE: "unexpected.txt",
    });
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 1, output);
    assert.match(output, /\[verify\] FAIL Worktree/);
    assert.match(output, /\[verify\] FAILED: full profile/);
  } finally {
    rmSync(fixture.fixtureRoot, { recursive: true, force: true });
  }
});
test("a failing layer makes verification fail and later layers still run", () => {
  const fixture = createFixture();
  try {
    const result = runVerifier(fixture, {
      VERIFY_TEST_FAIL_TOOL: "cargo",
    });

    const output = `${result.stdout}${result.stderr}`;
    assert.equal(result.status, 1, output);
    assert.match(output, /\[verify\] FAIL Rust/);
    assert.match(output, /\[verify\] PASS Tracker/);
    assert.match(output, /\[verify\] FAILED: full profile/);
  } finally {
    rmSync(fixture.fixtureRoot, { recursive: true, force: true });
  }
});

test("precommit profile runs only the fast useful subset", () => {
  const fixture = createFixture();
  try {
    const result = runVerifier(fixture, {}, "precommit");
    const output = `${result.stdout}${result.stderr}`;

    assert.equal(result.status, 0, output);
    for (const layer of [
      "TypeScript",
      "Rust",
      "PowerShell",
      "Tracker",
      "Worktree",
    ]) {
      assert.match(output, new RegExp(`\\[verify\\] PASS ${layer}`));
    }
    assert.doesNotMatch(output, /\[verify\] RUN Clippy/);
    assert.doesNotMatch(output, /\[verify\] RUN gateway build/);

    const calls = readFileSync(fixture.log, "utf8")
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line));
    const cargoCommands = calls
      .filter((call) => call.tool === "cargo")
      .map((call) => call.args[0]);
    assert.deepEqual(cargoCommands, ["fmt"]);
    assert.equal(
      calls.some(
        (call) =>
          call.tool === "pnpm" && call.args.join(" ").includes("test:e2e")
      ),
      false,
      "precommit must not run the Chromium E2E suite"
    );
    assert.equal(
      calls.some(
        (call) =>
          call.tool === "pnpm" && call.args.join(" ").includes("test:lan")
      ),
      false,
      "precommit must not run the LAN command-boundary suite"
    );
  } finally {
    rmSync(fixture.fixtureRoot, { recursive: true, force: true });
  }
});

test("PowerShell syntax checker includes module files", () => {
  const fixtureRoot = mkdtempSync(
    path.join(tmpdir(), "gpt-remote-powershell-syntax-")
  );
  const scriptsDirectory = path.join(fixtureRoot, "scripts");
  mkdirSync(scriptsDirectory);
  copyFileSync(
    path.join(import.meta.dirname, "check-powershell-syntax.ps1"),
    path.join(scriptsDirectory, "check-powershell-syntax.ps1")
  );
  writeFiles(scriptsDirectory, {
    "valid.ps1": "$fixture = 42\n",
    "valid.psm1": "function Get-FixtureValue { return 42 }\n",
  });

  try {
    const result = spawnSync(
      "powershell",
      [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        path.join(scriptsDirectory, "check-powershell-syntax.ps1"),
      ],
      {
        cwd: fixtureRoot,
        encoding: "utf8",
        windowsHide: true,
      }
    );

    assert.equal(result.status, 0, result.stderr || result.stdout);
    assert.match(result.stdout, /PowerShell syntax OK: valid\.ps1/);
    assert.match(result.stdout, /PowerShell syntax OK: valid\.psm1/);
    assert.match(result.stdout, /PowerShell syntax check passed: 3 files\./);
  } finally {
    rmSync(fixtureRoot, { recursive: true, force: true });
  }
});
