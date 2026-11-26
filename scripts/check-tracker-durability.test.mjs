import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";

const checkerPath = fileURLToPath(
  new URL("./check-tracker-durability.mjs", import.meta.url)
);

function writeFiles(root, files) {
  for (const [relativePath, contents] of Object.entries(files)) {
    const absolutePath = path.join(root, relativePath);
    mkdirSync(path.dirname(absolutePath), { recursive: true });
    writeFileSync(absolutePath, contents);
  }
}

function createFixture({ runtimeIgnored = true, trackTracker = true } = {}) {
  const root = mkdtempSync(path.join(tmpdir(), "gpt-remote-tracker-check-"));
  execFileSync("git", ["init", "--quiet"], { cwd: root });
  writeFiles(root, {
    ".gitignore": runtimeIgnored ? ".scratch/\n" : "",
    "docs/features/release-hardening/spec.md": "# Release Hardening\n",
    "docs/features/release-hardening/map.md": "# Map\n",
    "docs/features/release-hardening/issues/01-durable-tracker.md":
      "# 01\n\n**Type:** implementation\n\n**Status:** resolved\n",
    "docs/features/release-hardening/issues/02-verification-gate.md":
      "# 02\n\n**Type:** implementation\n\n**Status:** ready-for-human\n",
    "README.md": "# Fixture\n",
  });
  execFileSync("git", ["add", "--all"], { cwd: root });
  if (!trackTracker) {
    execFileSync("git", ["rm", "--cached", "--quiet", "-r", "docs/features"], {
      cwd: root,
    });
  }
  return root;
}

function runChecker(root) {
  return spawnSync(process.execPath, [checkerPath, "--root", root], {
    encoding: "utf8",
  });
}

test("passes when tracker files are tracked and runtime scratch is ignored", () => {
  const root = createFixture();
  try {
    const result = runChecker(root);

    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /tracker durability check passed/);
    assert.match(
      result.stdout,
      /retained tracker: 4 files tracked under docs\/features/
    );
    assert.match(result.stdout, /ignored runtime: \.scratch/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("fails when durable tracker files are not retained in version control", () => {
  const root = createFixture({ trackTracker: false });
  try {
    const result = runChecker(root);

    assert.equal(result.status, 1);
    assert.match(
      result.stderr,
      /docs\/features\/release-hardening\/spec\.md is not tracked/
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("fails when runtime scratch is not ignored", () => {
  const root = createFixture({ runtimeIgnored: false });
  try {
    const result = runChecker(root);

    assert.equal(result.status, 1);
    assert.match(result.stderr, /\.scratch\/.* is not ignored/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("fails when Git retains a runtime scratch file despite ignore rules", () => {
  const root = createFixture();
  const trackedRuntimePath = ".scratch/host-agent-test/agent-state.json";
  try {
    writeFiles(root, { [trackedRuntimePath]: "{}\n" });
    execFileSync("git", ["add", "--force", trackedRuntimePath], { cwd: root });

    const result = runChecker(root);

    assert.equal(result.status, 1);
    assert.match(
      result.stderr,
      /\.scratch\/host-agent-test\/agent-state\.json is tracked/
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});


test("fails when implementation tickets omit Type or Status metadata", () => {
  for (const [relativePath, metadata, expected] of [
    [
      "docs/features/release-hardening/issues/01-durable-tracker.md",
      "**Status:** resolved\n",
      "missing Type metadata",
    ],
    [
      "docs/features/release-hardening/issues/02-verification-gate.md",
      "**Type:** implementation\n",
      "missing Status metadata",
    ],
  ]) {
    const root = createFixture();
    try {
      writeFiles(root, {
        [relativePath]: `# Ticket\n\n${metadata}`,
      });
      execFileSync("git", ["add", relativePath], { cwd: root });

      const result = runChecker(root);

      assert.equal(result.status, 1);
      assert.match(result.stderr, new RegExp(expected));
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  }
});

test("fails ambiguous duplicate Type or Status metadata", () => {
  for (const [metadata, expected] of [
    [
      "**Type:** implementation\n**Type:** task\n\n**Status:** resolved\n",
      "contains duplicate Type metadata",
    ],
    [
      "**Type:** implementation\n\n**Status:** resolved\n**Status:** ready-for-agent\n",
      "contains duplicate Status metadata",
    ],
  ]) {
    const root = createFixture();
    try {
      const relativePath =
        "docs/features/release-hardening/issues/01-durable-tracker.md";
      writeFiles(root, { [relativePath]: `# Ticket\n\n${metadata}` });
      execFileSync("git", ["add", relativePath], { cwd: root });

      const result = runChecker(root);

      assert.equal(result.status, 1);
      assert.match(result.stderr, new RegExp(expected));
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  }
});

test("fails invalid status combinations for each ticket schema", () => {
  for (const [metadata, expected] of [
    [
      "**Type:** implementation\n\n**Status:** claimed\n",
      "implementation ticket cannot use Status claimed",
    ],
    [
      "**Type:** research\n\n**Status:** ready-for-agent\n",
      "research ticket cannot use Status ready-for-agent",
    ],
    [
      "**Type:** mystery\n\n**Status:** resolved\n",
      "unknown ticket Type mystery",
    ],
  ]) {
    const root = createFixture();
    try {
      const relativePath =
        "docs/features/release-hardening/issues/01-durable-tracker.md";
      writeFiles(root, { [relativePath]: `# Ticket\n\n${metadata}` });
      execFileSync("git", ["add", relativePath], { cwd: root });

      const result = runChecker(root);

      assert.equal(result.status, 1);
      assert.match(result.stderr, new RegExp(expected));
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  }
});

test("accepts the separate wayfinding ticket schema", () => {
  const root = createFixture();
  try {
    const relativePath =
      "docs/features/release-hardening/issues/01-durable-tracker.md";
    writeFiles(root, {
      [relativePath]:
        "# Ticket\n\n**Type:** research\n\n**Status:** claimed\n",
    });
    execFileSync("git", ["add", relativePath], { cwd: root });

    const result = runChecker(root);

    assert.equal(result.status, 0, result.stderr);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
