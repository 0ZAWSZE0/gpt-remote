import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";

const repoRoot = fileURLToPath(new URL("..", import.meta.url));
const preflightPath = path.join(repoRoot, "scripts", "Test-LanReadiness.ps1");
const powershell =
  process.env.GPT_REMOTE_LAN_PREFLIGHT_ENGINE ?? "powershell.exe";

function healthyFacts() {
  return {
    administrator: true,
    targetInterface: {
      found: true,
      addressState: "Preferred",
      adapterStatus: "Up",
      interfaceAlias: "Ethernet",
      interfaceIndex: 15,
      networkCategory: "Private",
      error: null,
    },
    listeners: [
      {
        localAddress: "0.0.0.0",
        localPort: 8787,
        state: "Listen",
      },
    ],
    listenersError: null,
    health: {
      local: {
        reached: true,
        statusCode: 200,
        ok: true,
        service: "gpt-remote-gateway",
        error: null,
      },
      lan: {
        reached: true,
        statusCode: 200,
        ok: true,
        service: "gpt-remote-gateway",
        error: null,
      },
    },
    firewall: {
      ruleName: "GPT Remote Gateway (TCP 8787)",
      queryError: null,
      rules: [
        {
          displayName: "GPT Remote Gateway (TCP 8787)",
          enabled: "True",
          direction: "Inbound",
          action: "Allow",
          profiles: ["Private"],
          protocol: "TCP",
          localPorts: ["8787"],
          remotePorts: ["Any"],
          localAddresses: ["Any"],
          remoteAddresses: ["Any"],
          program: "Any",
          service: "Any",
          interfaceType: "Any",
          interfaceAliases: ["Any"],
          error: null,
        },
      ],
    },
  };
}

function runPreflight({
  facts = healthyFacts(),
  lanAddress = "192.168.110.101",
  port = 8787,
} = {}) {
  const fixtureRoot = mkdtempSync(
    path.join(tmpdir(), "gpt-remote-lan-preflight-")
  );
  const factsPath = path.join(fixtureRoot, "facts.json");
  writeFileSync(factsPath, JSON.stringify(facts));

  try {
    return spawnSync(
      powershell,
      [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        preflightPath,
        "-LanAddress",
        lanAddress,
        "-Port",
        String(port),
        "-FactsPath",
        factsPath,
      ],
      {
        cwd: repoRoot,
        encoding: "utf8",
        windowsHide: true,
      }
    );
  } finally {
    rmSync(fixtureRoot, { recursive: true, force: true });
  }
}

test("reports READY and exits zero when all LAN readiness checks pass", () => {
  const result = runPreflight();

  assert.equal(result.status, 0, result.stderr || result.stdout);
  assert.match(result.stdout, /LAN readiness: READY/);
  assert.match(result.stdout, /PASS administrator privileges/);
  assert.match(result.stdout, /PASS listener/);
  assert.match(result.stdout, /PASS local health/);
  assert.match(result.stdout, /PASS LAN health/);
  assert.match(result.stdout, /PASS firewall rule/);
});

test("fails with a start remediation when local health is missing", () => {
  const facts = healthyFacts();
  facts.health.local = {
    reached: false,
    statusCode: null,
    ok: false,
    service: null,
    error: "connection refused",
  };

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL local health/);
  assert.match(result.stdout, /pnpm start/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails when the intended LAN health endpoint is missing", () => {
  const facts = healthyFacts();
  facts.health.lan = {
    reached: false,
    statusCode: null,
    ok: false,
    service: null,
    error: "request timed out",
  };

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL LAN health/);
  assert.match(result.stdout, /pnpm firewall:lan/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails with a firewall remediation when the rule is absent", () => {
  const facts = healthyFacts();
  facts.firewall.rules = [];

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(
    result.stdout,
    /FAIL firewall rule: GPT Remote Gateway \(TCP 8787\) is missing/
  );
  assert.match(result.stdout, /pnpm firewall:lan/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails when the firewall rule is not Private-only", () => {
  const facts = healthyFacts();
  facts.firewall.rules[0].profiles = ["Public"];

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL firewall rule/);
  assert.match(result.stdout, /profiles=Public/);
  assert.match(result.stdout, /pnpm firewall:lan/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails when the current shell is not elevated", () => {
  const facts = healthyFacts();
  facts.administrator = false;

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL administrator privileges/);
  assert.match(result.stdout, /elevated PowerShell/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("rejects public and non-RFC1918 targets before evaluating host facts", () => {
  for (const lanAddress of ["8.8.8.8", "100.64.0.1", "127.0.0.1"]) {
    const result = runPreflight({ lanAddress });

    assert.equal(
      result.status,
      2,
      `${lanAddress}: ${result.stderr || result.stdout}`
    );
    assert.match(result.stdout, /FAIL target/);
    assert.match(result.stdout, /RFC1918 private IPv4/);
    assert.doesNotMatch(result.stdout, /PASS local health/);
    assert.doesNotMatch(result.stdout, /PASS LAN health/);
  }
});

test("fails when the intended address is not on a Private network profile", () => {
  const facts = healthyFacts();
  facts.targetInterface.networkCategory = "Public";

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL network/);
  assert.match(result.stdout, /Private/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails when no listener covers the intended LAN address", () => {
  for (const listeners of [
    [],
    [{ localAddress: "192.168.110.200", localPort: 8787, state: "Listen" }],
  ]) {
    const facts = healthyFacts();
    facts.listeners = listeners;

    const result = runPreflight({ facts });

    assert.equal(result.status, 1, result.stderr || result.stdout);
    assert.match(result.stdout, /FAIL listener/);
    assert.match(result.stdout, /pnpm start/);
    assert.match(result.stdout, /LAN readiness: NOT READY/);
  }
});

test("fails when firewall state cannot be inspected", () => {
  const facts = healthyFacts();
  facts.firewall.queryError = "Access is denied";
  facts.firewall.rules = [];

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL firewall rule: could not inspect/);
  assert.match(result.stdout, /Access is denied/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails unless every firewall allow dimension is exact", () => {
  const mismatches = [
    ["enabled", (rule) => (rule.enabled = "False"), /enabled=False/],
    [
      "direction",
      (rule) => (rule.direction = "Outbound"),
      /direction=Outbound/,
    ],
    ["action", (rule) => (rule.action = "Block"), /action=Block/],
    ["protocol", (rule) => (rule.protocol = "UDP"), /protocol=UDP/],
    ["port", (rule) => (rule.localPorts = ["8788"]), /localPorts=8788/],
    [
      "local address",
      (rule) => (rule.localAddresses = ["127.0.0.1"]),
      /localAddresses=127\.0\.0\.1/,
    ],
    [
      "remote address",
      (rule) => (rule.remoteAddresses = ["192.168.110.200"]),
      /remoteAddresses=192\.168\.110\.200/,
    ],
    ["remote port", (rule) => (rule.remotePorts = ["443"]), /remotePorts=443/],
    [
      "program",
      (rule) => (rule.program = "C:\\Windows\\System32\\other.exe"),
      /program=C:\\Windows\\System32\\other\.exe/,
    ],
    [
      "service",
      (rule) => (rule.service = "other-service"),
      /service=other-service/,
    ],
    [
      "interface type",
      (rule) => (rule.interfaceType = "Wired"),
      /interfaceType=Wired/,
    ],
    [
      "interface alias",
      (rule) => (rule.interfaceAliases = ["Ethernet"]),
      /interfaceAliases=Ethernet/,
    ],
  ];

  for (const [label, mutate, detail] of mismatches) {
    const facts = healthyFacts();
    mutate(facts.firewall.rules[0]);

    const result = runPreflight({ facts });

    assert.equal(
      result.status,
      1,
      `${label}: ${result.stderr || result.stdout}`
    );
    assert.match(result.stdout, /FAIL firewall rule/);
    assert.match(result.stdout, detail);
    assert.match(result.stdout, /pnpm firewall:lan/);
  }
});

test("fails when duplicate firewall rules share the managed name", () => {
  const facts = healthyFacts();
  facts.firewall.rules.push({ ...facts.firewall.rules[0] });

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /must be unique \(found 2\)/);
  assert.match(result.stdout, /pnpm firewall:lan/);
});

test("rejects an incomplete injected facts snapshot with exit code 2", () => {
  const facts = healthyFacts();
  delete facts.health.local;

  const result = runPreflight({ facts });

  assert.equal(result.status, 2, result.stderr || result.stdout);
  assert.match(
    result.stdout,
    /FAIL facts: missing required fields: health\.local/
  );
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});
