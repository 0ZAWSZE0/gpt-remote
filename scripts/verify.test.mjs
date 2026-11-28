#!/usr/bin/env node

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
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
      "Flutter",
      "PowerShell",
      "Browser E2E",
      "Windows Operations",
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
      "pnpm --filter @gpt-remote/operations-protocol check",
      "pnpm --filter @gpt-remote/operations-protocol test",
      "cargo fmt --manifest-path apps/host-agent/Cargo.toml -- --check",
      "cargo clippy --manifest-path apps/host-agent/Cargo.toml --all-targets -- -D warnings",
      "cargo test --manifest-path apps/host-agent/Cargo.toml",
      "cargo fmt --manifest-path apps/service-supervisor/Cargo.toml -- --check",
      "cargo clippy --manifest-path apps/service-supervisor/Cargo.toml --all-targets -- -D warnings",
      "cargo test --manifest-path apps/service-supervisor/Cargo.toml",
      "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/check-powershell-syntax.ps1",
      "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/verify-operations-windows-e2e.ps1",
      "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/flutter.ps1 -Tool flutter pub get --enforce-lockfile",
      "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/flutter.ps1 -Tool dart format --output=none --set-exit-if-changed lib test",
      "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/flutter.ps1 -Tool flutter analyze --no-pub",
      "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/flutter.ps1 -Tool flutter test --no-pub",
      "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/flutter.ps1 -Tool flutter build windows --release --no-pub",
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
  const source = readFileSync(verifierPath, "utf8").replace(/\r\n/g, "\n");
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
    [
      "      commands: [operationsWindowsE2e],",
      "      commands: [],",
      "Operations Windows E2E evidence",
    ],
    [
      "      commands: [operationsWindowsE2e],",
      "      commands: [],",
      "Operations Windows E2E evidence",
    ],
    [
      "      commands: [lanTests],",
      "      commands: [],",
      "LAN command-boundary tests",
    ],
    ["        supervisorTests,\n", "", "Supervisor tests"],
    ["        flutterWindowsBuild,\n", "", "Flutter Windows build"],
    [
      "        operationsProtocolCheck,\n        operationsProtocolTest,\n",
      "",
      "operations protocol check",
    ],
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
    ["verify-operations-windows-e2e.ps1", "Windows Operations"],
    ["test:lan", "LAN"],
    ["--filter @gpt-remote/operations-protocol test", "TypeScript"],
    ["--manifest-path apps/service-supervisor/Cargo.toml", "Rust"],
    ["build windows --release", "Flutter"],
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
    assert.doesNotMatch(output, /build windows --release/);

    const calls = readFileSync(fixture.log, "utf8")
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line));
    const cargoCommands = calls
      .filter((call) => call.tool === "cargo")
      .map((call) => call.args[0]);
    assert.deepEqual(cargoCommands, ["fmt", "fmt"]);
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

function createFlutterWrapperFixture() {
  const fixtureRoot = mkdtempSync(
    path.join(tmpdir(), "gpt-remote-flutter-wrapper-")
  );
  const repository = path.join(fixtureRoot, "repository");
  const sdkRoot = path.join(fixtureRoot, "flutter-sdk");
  const log = path.join(fixtureRoot, "flutter-commands.jsonl");
  const wrapper = path.join(repository, "scripts", "flutter.ps1");

  mkdirSync(path.dirname(wrapper), { recursive: true });
  mkdirSync(path.join(repository, "apps", "operations-app"), {
    recursive: true,
  });
  mkdirSync(path.join(sdkRoot, "bin"), { recursive: true });
  copyFileSync(path.join(import.meta.dirname, "flutter.ps1"), wrapper);

  const sdkRunner = path.join(sdkRoot, "bin", "fake-sdk.mjs");
  writeFileSync(
    sdkRunner,
    `#!/usr/bin/env node\n` +
      `import { appendFileSync } from "node:fs";\n` +
      `const [tool, ...args] = process.argv.slice(2);\n` +
      `if (args[0] === "--version" && args[1] === "--machine") {\n` +
      `  console.log("Building flutter tool...");\n` +
      `  console.log("Running pub upgrade...");\n` +
      `  console.log(JSON.stringify({\n` +
      `    frameworkVersion: process.env.GIT_DIR || process.env.GIT_WORK_TREE ? "0.0.0-unknown" : (process.env.FAKE_FLUTTER_VERSION ?? "3.50.0"),\n` +
      `    dartSdkVersion: process.env.FAKE_DART_VERSION ?? "3.14.0",\n` +
      `  }));\n` +
      `  process.exit(0);\n` +
      `}\n` +
      `appendFileSync(\n` +
      `  process.env.FAKE_FLUTTER_LOG,\n` +
      `  JSON.stringify({ tool, args }) + "\\n"\n` +
      `);\n`
  );
  for (const tool of ["flutter", "dart"]) {
    writeFileSync(
      path.join(sdkRoot, "bin", tool + ".bat"),
      `@echo off\r\n"` +
        process.execPath +
        `" "` +
        sdkRunner +
        `" ` +
        tool +
        ` %*\r\n`
    );
  }

  return { fixtureRoot, repository, sdkRoot, log, wrapper };
}

function runFlutterWrapper(
  fixture,
  environment = {},
  args = ["analyze", "--no-pub"]
) {
  return spawnSync(
    "powershell",
    [
      "-NoProfile",
      "-NonInteractive",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      fixture.wrapper,
      "-Tool",
      "flutter",
      ...args,
    ],
    {
      cwd: fixture.repository,
      encoding: "utf8",
      env: {
        ...process.env,
        FLUTTER_ROOT: fixture.sdkRoot,
        FAKE_FLUTTER_LOG: fixture.log,
        ...environment,
      },
      windowsHide: true,
    }
  );
}

test(
  "pinned Flutter wrapper accepts SDK bootstrap output before version JSON",
  { skip: process.platform !== "win32" },
  () => {
    const fixture = createFlutterWrapperFixture();
    try {
      const result = runFlutterWrapper(fixture);
      const output = result.stdout + result.stderr;

      assert.equal(result.status, 0, output);
      const calls = readFileSync(fixture.log, "utf8")
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line));
      assert.deepEqual(calls, [
        { tool: "flutter", args: ["analyze", "--no-pub"] },
      ]);
    } finally {
      rmSync(fixture.fixtureRoot, { recursive: true, force: true });
    }
  }
);

test(
  "pinned Flutter wrapper isolates SDK version probe from hook Git environment",
  { skip: process.platform !== "win32" },
  () => {
    const fixture = createFlutterWrapperFixture();
    try {
      const result = runFlutterWrapper(fixture, {
        GIT_DIR: path.join(fixture.repository, ".git"),
        GIT_WORK_TREE: fixture.repository,
      });
      const output = result.stdout + result.stderr;

      assert.equal(result.status, 0, output);
      const calls = readFileSync(fixture.log, "utf8")
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line));
      assert.deepEqual(calls, [
        { tool: "flutter", args: ["analyze", "--no-pub"] },
      ]);
    } finally {
      rmSync(fixture.fixtureRoot, { recursive: true, force: true });
    }
  }
);

test(
  "pinned Flutter wrapper rejects a mismatched SDK before forwarding commands",
  { skip: process.platform !== "win32" },
  () => {
    const fixture = createFlutterWrapperFixture();
    try {
      const result = runFlutterWrapper(fixture, {
        FAKE_FLUTTER_VERSION: "3.49.0",
      });
      const output = result.stdout + result.stderr;

      assert.notEqual(result.status, 0, output);
      assert.match(
        output,
        /Expected Flutter 3\.50\.0 \/ Dart 3\.14\.0, found Flutter 3\.49\.0 \/ Dart 3\.14\.0\./
      );
      assert.equal(existsSync(fixture.log), false);
    } finally {
      rmSync(fixture.fixtureRoot, { recursive: true, force: true });
    }
  }
);
