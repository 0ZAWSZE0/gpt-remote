#!/usr/bin/env node

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import process from "node:process";

const TRACKER_ROOT = "docs/features";
const RUNTIME_ROOT = ".scratch";
const RUNTIME_PROBES = [
  ".scratch/release-hardening/spec.md",
  ".scratch/host-agent-test/agent-state.json",
  ".scratch/phone-trace-1/trace.zip",
  ".scratch/toast-trace/screen.png",
  ".scratch/agent.log",
];

function fail(message) {
  throw new Error(message);
}

function parseArguments(argv) {
  let root = process.cwd();

  for (let index = 0; index < argv.length; index += 1) {
    const argument = argv[index];

    if (argument === "--root") {
      const value = argv[index + 1];
      if (!value) {
        fail("--root requires a repository path");
      }
      root = path.resolve(value);
      index += 1;
      continue;
    }

    fail(`unknown argument: ${argument}`);
  }

  return root;
}

function toGitPath(relativePath) {
  return relativePath.split(path.sep).join("/");
}

function runGit(root, args) {
  const result = spawnSync("git", ["-C", root, ...args], {
    encoding: "utf8",
    windowsHide: true,
  });

  if (result.error) {
    throw result.error;
  }

  return result;
}

function isTracked(root, relativePath) {
  const result = runGit(root, [
    "ls-files",
    "--error-unmatch",
    "--",
    toGitPath(relativePath),
  ]);
  return result.status === 0;
}

function isIgnored(root, relativePath) {
  const result = runGit(root, [
    "check-ignore",
    "--quiet",
    "--no-index",
    "--",
    toGitPath(relativePath),
  ]);

  if (result.status !== 0 && result.status !== 1) {
    fail(result.stderr.trim() || `git check-ignore failed for ${relativePath}`);
  }

  return result.status === 0;
}

function listFiles(root, relativeDirectory) {
  const directory = path.join(root, relativeDirectory);
  const files = [];

  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const relativePath = path.join(relativeDirectory, entry.name);

    if (entry.isDirectory()) {
      files.push(...listFiles(root, relativePath));
    } else if (entry.isFile()) {
      files.push(relativePath);
    }
  }

  return files;
}

const IMPLEMENTATION_STATUSES = new Set([
  "needs-triage",
  "needs-info",
  "ready-for-agent",
  "ready-for-human",
  "resolved",
  "wontfix",
]);
const WAYFINDING_TYPES = new Set([
  "research",
  "prototype",
  "grilling",
  "task",
]);
const WAYFINDING_STATUSES = new Set(["claimed", "resolved"]);

function validateTicketMetadata(root, relativePath, errors) {
  const gitPath = toGitPath(relativePath);
  const lines = readFileSync(path.join(root, relativePath), "utf8").split(
    /\r?\n/
  );
  const metadata = { Type: [], Status: [] };

  for (const line of lines) {
    const match = /^\*\*(Type|Status):\*\*\s*(\S+)\s*$/.exec(line.trim());
    if (match) metadata[match[1]].push(match[2]);
  }

  for (const key of ["Type", "Status"]) {
    if (metadata[key].length === 0) {
      errors.push(`${gitPath}: missing ${key} metadata`);
    } else if (metadata[key].length > 1) {
      errors.push(`${gitPath}: contains duplicate ${key} metadata`);
    }
  }

  if (metadata.Type.length !== 1 || metadata.Status.length !== 1) return;

  const type = metadata.Type[0];
  const status = metadata.Status[0];
  if (type === "implementation") {
    if (!IMPLEMENTATION_STATUSES.has(status)) {
      errors.push(`${gitPath}: implementation ticket cannot use Status ${status}`);
    }
    return;
  }

  if (!WAYFINDING_TYPES.has(type)) {
    errors.push(`${gitPath}: unknown ticket Type ${type}`);
    return;
  }

  if (!WAYFINDING_STATUSES.has(status)) {
    errors.push(`${gitPath}: ${type} ticket cannot use Status ${status}`);
  }
}

function validateTracker(root, errors) {
  const trackerDirectory = path.join(root, TRACKER_ROOT);

  if (
    !existsSync(trackerDirectory) ||
    !statSync(trackerDirectory).isDirectory()
  ) {
    errors.push(`${TRACKER_ROOT} is missing`);
    return { fileCount: 0, featureCount: 0 };
  }

  const features = readdirSync(trackerDirectory, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();

  if (features.length === 0) {
    errors.push(`${TRACKER_ROOT} contains no feature directories`);
    return { fileCount: 0, featureCount: 0 };
  }

  let fileCount = 0;

  for (const feature of features) {
    const featureRoot = path.join(TRACKER_ROOT, feature);
    const specPath = path.join(featureRoot, "spec.md");
    const issuesRoot = path.join(featureRoot, "issues");

    if (!existsSync(path.join(root, specPath))) {
      errors.push(`${toGitPath(specPath)} is missing`);
    }

    if (!existsSync(path.join(root, issuesRoot))) {
      errors.push(`${toGitPath(issuesRoot)} is missing`);
      continue;
    }

    const ticketFiles = readdirSync(path.join(root, issuesRoot), {
      withFileTypes: true,
    }).filter((entry) => entry.isFile() && /^\d{2}-.+\.md$/.test(entry.name));

    if (ticketFiles.length === 0) {
      errors.push(`${toGitPath(issuesRoot)} contains no numbered ticket files`);
    }

    for (const ticketFile of ticketFiles) {
      validateTicketMetadata(
        root,
        path.join(issuesRoot, ticketFile.name),
        errors
      );
    }

    for (const relativePath of listFiles(root, featureRoot)) {
      fileCount += 1;
      const gitPath = toGitPath(relativePath);

      if (isIgnored(root, relativePath)) {
        errors.push(
          `${gitPath} is ignored; durable tracker files must be retained`
        );
      }

      if (!isTracked(root, relativePath)) {
        errors.push(`${gitPath} is not tracked`);
      }
    }
  }

  return { fileCount, featureCount: features.length };
}

function validateRuntime(root, errors) {
  for (const runtimePath of RUNTIME_PROBES) {
    if (!isIgnored(root, runtimePath)) {
      errors.push(`${runtimePath} is not ignored`);
    }
  }

  const trackedRuntime = runGit(root, ["ls-files", "--", RUNTIME_ROOT]);
  if (trackedRuntime.status !== 0) {
    fail(trackedRuntime.stderr.trim() || "git ls-files failed");
  }

  for (const trackedPath of trackedRuntime.stdout
    .split(/\r?\n/)
    .filter(Boolean)) {
    errors.push(
      `${trackedPath} is tracked; runtime scratch must remain ignored`
    );
  }
}

function main() {
  const root = parseArguments(process.argv.slice(2));
  const errors = [];

  if (!existsSync(path.join(root, ".git"))) {
    fail(`${root} is not a Git worktree`);
  }

  const tracker = validateTracker(root, errors);
  validateRuntime(root, errors);

  if (errors.length > 0) {
    console.error("tracker durability check failed:");
    for (const error of errors) {
      console.error(`- ${error}`);
    }
    process.exitCode = 1;
    return;
  }

  console.log("tracker durability check passed");
  console.log(
    `retained tracker: ${tracker.fileCount} files tracked under ${TRACKER_ROOT}`
  );
  console.log(
    `ignored runtime: ${RUNTIME_ROOT} representative paths matched ignore rules`
  );
}

try {
  main();
} catch (error) {
  console.error("tracker durability check failed:");
  console.error(`- ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
}
