#!/usr/bin/env node

import { spawnSync } from "node:child_process";
import process from "node:process";

const ROOT = process.cwd();
const protocolBuild = {
  label: "protocol build",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/protocol", "build"],
};
const protocolTypecheck = {
  label: "protocol typecheck",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/protocol", "typecheck"],
};
const protocolLint = {
  label: "protocol lint",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/protocol", "lint"],
};
const protocolTest = {
  label: "protocol test",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/protocol", "test"],
};
const gatewayBuild = {
  label: "gateway build",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/gateway", "build"],
};
const gatewayTypecheck = {
  label: "gateway typecheck",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/gateway", "typecheck"],
};
const gatewayLint = {
  label: "gateway lint",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/gateway", "lint"],
};
const gatewayTest = {
  label: "gateway test",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/gateway", "test"],
};
const webBuild = {
  label: "web build",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/web", "build"],
};
const webTypecheck = {
  label: "web typecheck",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/web", "typecheck"],
};
const webLint = {
  label: "web lint",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/web", "lint"],
};
const webTest = {
  label: "web test",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/web", "test"],
};
const webE2e = {
  label: "web e2e",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/web", "test:e2e"],
};
const lanTests = {
  label: "LAN command-boundary tests",
  executable: "pnpm",
  args: ["test:lan"],
};
const operationsWindowsE2e = {
  label: "Operations Windows E2E evidence",
  executable: "powershell",
  args: [
    "-NoProfile",
    "-NonInteractive",
    "-ExecutionPolicy",
    "Bypass",
    "-File",
    "scripts/verify-operations-windows-e2e.ps1",
  ],
};
const operationsProtocolCheck = {
  label: "operations protocol check",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/operations-protocol", "check"],
};
const operationsProtocolTest = {
  label: "operations protocol test",
  executable: "pnpm",
  args: ["--filter", "@gpt-remote/operations-protocol", "test"],
};
const supervisorFormat = {
  label: "Supervisor format",
  executable: "cargo",
  args: [
    "fmt",
    "--manifest-path",
    "apps/service-supervisor/Cargo.toml",
    "--",
    "--check",
  ],
};
const supervisorClippy = {
  label: "Supervisor Clippy",
  executable: "cargo",
  args: [
    "clippy",
    "--manifest-path",
    "apps/service-supervisor/Cargo.toml",
    "--all-targets",
    "--",
    "-D",
    "warnings",
  ],
};
const supervisorTests = {
  label: "Supervisor tests",
  executable: "cargo",
  args: ["test", "--manifest-path", "apps/service-supervisor/Cargo.toml"],
};
const flutterPubGet = {
  label: "Flutter pub get",
  executable: "powershell",
  args: [
    "-NoProfile",
    "-NonInteractive",
    "-ExecutionPolicy",
    "Bypass",
    "-File",
    "scripts/flutter.ps1",
    "-Tool",
    "flutter",
    "pub",
    "get",
    "--enforce-lockfile",
  ],
};
const flutterFormat = {
  label: "Flutter format",
  executable: "powershell",
  args: [
    "-NoProfile",
    "-NonInteractive",
    "-ExecutionPolicy",
    "Bypass",
    "-File",
    "scripts/flutter.ps1",
    "-Tool",
    "dart",
    "format",
    "--output=none",
    "--set-exit-if-changed",
    "lib",
    "test",
  ],
};
const flutterAnalyze = {
  label: "Flutter analyze",
  executable: "powershell",
  args: [
    "-NoProfile",
    "-NonInteractive",
    "-ExecutionPolicy",
    "Bypass",
    "-File",
    "scripts/flutter.ps1",
    "-Tool",
    "flutter",
    "analyze",
    "--no-pub",
  ],
};
const flutterTests = {
  label: "Flutter tests",
  executable: "powershell",
  args: [
    "-NoProfile",
    "-NonInteractive",
    "-ExecutionPolicy",
    "Bypass",
    "-File",
    "scripts/flutter.ps1",
    "-Tool",
    "flutter",
    "test",
    "--no-pub",
  ],
};
const flutterWindowsBuild = {
  label: "Flutter Windows build",
  executable: "powershell",
  args: [
    "-NoProfile",
    "-NonInteractive",
    "-ExecutionPolicy",
    "Bypass",
    "-File",
    "scripts/flutter.ps1",
    "-Tool",
    "flutter",
    "build",
    "windows",
    "--release",
    "--no-pub",
  ],
};
const rustFormat = {
  label: "format",
  executable: "cargo",
  args: [
    "fmt",
    "--manifest-path",
    "apps/host-agent/Cargo.toml",
    "--",
    "--check",
  ],
};
const rustClippy = {
  label: "Clippy",
  executable: "cargo",
  args: [
    "clippy",
    "--manifest-path",
    "apps/host-agent/Cargo.toml",
    "--all-targets",
    "--",
    "-D",
    "warnings",
  ],
};
const rustTests = {
  label: "tests",
  executable: "cargo",
  args: ["test", "--manifest-path", "apps/host-agent/Cargo.toml"],
};
const powershellSyntax = {
  label: "syntax",
  executable: "powershell",
  args: [
    "-NoProfile",
    "-NonInteractive",
    "-ExecutionPolicy",
    "Bypass",
    "-File",
    "scripts/check-powershell-syntax.ps1",
  ],
};
const trackerTests = {
  label: "checker tests",
  executable: "pnpm",
  args: ["test:tracker"],
};
const trackerCheck = {
  label: "durability",
  executable: "pnpm",
  args: ["check:tracker"],
};
const packageTests = {
  label: "packaging contract tests",
  executable: "pnpm",
  args: ["test:package"],
};
const verifierTests = {
  label: "verification gate tests",
  executable: "pnpm",
  args: ["test:verify"],
};

const REQUIRED_FULL_COMMANDS = [
  webE2e,
  operationsWindowsE2e,
  lanTests,
  operationsProtocolCheck,
  operationsProtocolTest,
  supervisorFormat,
  supervisorClippy,
  supervisorTests,
  flutterPubGet,
  flutterFormat,
  flutterAnalyze,
  flutterTests,
  flutterWindowsBuild,
  packageTests,
];

const PROFILES = {
  full: [
    {
      name: "TypeScript",
      commands: [
        protocolBuild,
        protocolTypecheck,
        protocolLint,
        protocolTest,
        operationsProtocolCheck,
        operationsProtocolTest,
        gatewayBuild,
        gatewayTypecheck,
        gatewayLint,
        gatewayTest,
        webBuild,
        webTypecheck,
        webLint,
        webTest,
      ],
    },
    {
      name: "Rust",
      commands: [
        rustFormat,
        rustClippy,
        rustTests,
        supervisorFormat,
        supervisorClippy,
        supervisorTests,
      ],
    },
    {
      name: "Flutter",
      commands: [
        flutterPubGet,
        flutterFormat,
        flutterAnalyze,
        flutterTests,
        flutterWindowsBuild,
      ],
    },
    {
      name: "PowerShell",
      commands: [powershellSyntax],
    },
    {
      name: "Browser E2E",
      commands: [webE2e],
    },
    {
      name: "Windows Operations",
      commands: [operationsWindowsE2e],
    },
    {
      name: "LAN",
      commands: [lanTests],
    },
    {
      name: "Packaging",
      commands: [packageTests],
    },
    {
      name: "Tracker",
      commands: [trackerTests, trackerCheck, verifierTests],
    },
  ],
  precommit: [
    {
      name: "TypeScript",
      commands: [
        protocolBuild,
        protocolTypecheck,
        gatewayTypecheck,
        webTypecheck,
        protocolTest,
        operationsProtocolCheck,
        operationsProtocolTest,
        gatewayTest,
        webTest,
      ],
    },
    {
      name: "Rust",
      commands: [rustFormat, supervisorFormat],
    },
    {
      name: "Flutter",
      commands: [flutterPubGet, flutterFormat, flutterAnalyze, flutterTests],
    },
    {
      name: "PowerShell",
      commands: [powershellSyntax],
    },
    {
      name: "Packaging",
      commands: [packageTests],
    },
    {
      name: "Tracker",
      commands: [trackerCheck],
    },
  ],
};

function fail(message) {
  throw new Error(message);
}

function parseArguments(argv) {
  let profile = "full";

  for (let index = 0; index < argv.length; index += 1) {
    const argument = argv[index];

    if (argument === "--profile") {
      const value = argv[index + 1];
      if (!value) {
        fail("--profile requires full or precommit");
      }
      profile = value;
      index += 1;
      continue;
    }

    fail(`unknown argument: ${argument}`);
  }

  if (!(profile in PROFILES)) {
    fail(`unknown verification profile: ${profile}`);
  }

  return profile;
}

function validateProfileCoverage(profile) {
  if (profile !== "full") return;
  const labels = new Set(
    PROFILES.full.flatMap((layer) =>
      layer.commands.map((command) => command.label)
    )
  );
  for (const command of REQUIRED_FULL_COMMANDS) {
    if (!labels.has(command.label)) {
      fail(
        `full profile is missing required full-profile command: ${command.label}`
      );
    }
  }
}

function runCommand(command) {
  console.log(`[verify] RUN ${command.label}`);
  const result =
    process.platform === "win32"
      ? spawnSync(
          process.env.ComSpec ?? "cmd.exe",
          [
            "/d",
            "/s",
            "/c",
            `"${[command.executable, ...command.args].join(" ")}"`,
          ],
          {
            cwd: ROOT,
            stdio: "inherit",
            windowsHide: true,
            windowsVerbatimArguments: true,
          }
        )
      : spawnSync(command.executable, command.args, {
          cwd: ROOT,
          stdio: "inherit",
          windowsHide: true,
        });

  if (result.error) {
    console.error(`[verify] ERROR ${command.label}: ${result.error.message}`);
    return false;
  }

  if (result.status !== 0) {
    console.error(
      `[verify] ERROR ${command.label}: exited with status ${result.status}`
    );
    return false;
  }

  return true;
}

function worktreeStatus() {
  const result = spawnSync(
    "git",
    ["status", "--porcelain=v1", "--untracked-files=all"],
    {
      cwd: ROOT,
      encoding: "utf8",
      windowsHide: true,
    }
  );

  if (result.error) {
    fail(result.error.message);
  }
  if (result.status !== 0) {
    fail(result.stderr.trim() || `git status exited with ${result.status}`);
  }

  return result.stdout.replace(/\r\n/g, "\n");
}

function main() {
  const profile = parseArguments(process.argv.slice(2));
  validateProfileCoverage(profile);
  console.log(`[verify] START: ${profile} profile`);

  const before = worktreeStatus();
  let failed = false;

  for (const layer of PROFILES[profile]) {
    console.log(`[verify] START ${layer.name}`);
    let layerFailed = false;

    for (const command of layer.commands) {
      if (!runCommand(command)) {
        layerFailed = true;
      }
    }

    if (layerFailed) {
      console.error(`[verify] FAIL ${layer.name}`);
      failed = true;
    } else {
      console.log(`[verify] PASS ${layer.name}`);
    }
  }

  const after = worktreeStatus();
  if (after !== before) {
    console.error(
      "[verify] Worktree changed while verification was running:\n" +
        `${before ? `before:\n${before}\n` : ""}after:\n${after}`
    );
    console.error("[verify] FAIL Worktree");
    failed = true;
  } else {
    console.log("[verify] PASS Worktree");
  }

  if (failed) {
    console.error(`[verify] FAILED: ${profile} profile`);
    process.exitCode = 1;
    return;
  }

  console.log(`[verify] PASSED: ${profile} profile`);
}

try {
  main();
} catch (error) {
  console.error(
    `[verify] FAILED: ${error instanceof Error ? error.message : error}`
  );
  process.exitCode = 1;
}
