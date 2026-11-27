import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";

const repoRoot = fileURLToPath(new URL("..", import.meta.url));
const preflightPath = path.join(repoRoot, "scripts", "Test-LanReadiness.ps1");
const configurePath = path.join(repoRoot, "scripts", "configure-firewall.ps1");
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
      activePolicyError: null,
      rules: [
        {
          displayName: "GPT Remote Gateway (TCP 8787)",
          name: "GPT Remote Gateway (TCP 8787)",
          enabled: "True",
          direction: "Inbound",
          action: "Allow",
          profiles: ["Private"],
          profilesNumeric: 2,
          edgeTraversalPolicy: "Block",
          overrideBlockRules: "False",
          looseSourceMapping: "False",
          localOnlyMapping: "False",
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
      activeInboundAllowRules: [],
    },
  };
}

function activePublicRule(overrides = {}) {
  return {
    name: "Corp Public Gateway 8787",
    displayName: "Corp Public Gateway 8787",
    enabled: "True",
    direction: "Inbound",
    action: "Allow",
    profiles: ["Public"],
    profilesNumeric: 4,
    edgeTraversalPolicy: "Block",
    overrideBlockRules: "False",
    looseSourceMapping: "False",
    protocol: "TCP",
    localPorts: ["8787"],
    localAddresses: ["Any"],
    policyStoreSource: "Corp Firewall GPO",
    policyStoreSourceType: "GroupPolicy",
    error: null,
    ...overrides,
  };
}

function runPreflight({
  facts = healthyFacts(),
  rawFacts,
  lanAddress = "192.168.110.101",
  port = 8787,
  outputFormat = "Human",
} = {}) {
  const fixtureRoot = mkdtempSync(
    path.join(tmpdir(), "gpt-remote-lan-preflight-")
  );
  const factsPath = path.join(fixtureRoot, "facts.json");
  writeFileSync(factsPath, rawFacts ?? JSON.stringify(facts));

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
        "-OutputFormat",
        outputFormat,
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

function runPreflightJson(options = {}) {
  const result = runPreflight({ ...options, outputFormat: "Json" });
  let report;
  try {
    report = JSON.parse(result.stdout);
  } catch (error) {
    assert.fail(
      `preflight did not emit JSON: ${error}\n${result.stdout}${result.stderr}`
    );
  }
  return { result, report };
}

function readFirewallState() {
  const command = [
    "$ErrorActionPreference = 'Stop'",
    "@(Get-NetFirewallRule | Sort-Object Name | Select-Object Name,Enabled,Direction,Action,Profile) | ConvertTo-Json -Depth 4 -Compress",
  ].join("; ");
  return spawnSync(
    powershell,
    ["-NoProfile", "-NonInteractive", "-Command", command],
    {
      cwd: repoRoot,
      encoding: "utf8",
      windowsHide: true,
    }
  );
}

function runConfigurePlan(facts = healthyFacts()) {
  const fixtureRoot = mkdtempSync(
    path.join(tmpdir(), "gpt-remote-configure-plan-")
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
        configurePath,
        "-Port",
        "8787",
        "-PlanOnly",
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

test("emits a structured PASS report in JSON mode", () => {
  const { result, report } = runPreflightJson();

  assert.equal(result.status, 0, result.stderr || result.stdout);
  assert.equal(report.schemaVersion, 1);
  assert.equal(report.overall, "pass");
  assert.equal(report.privilege, "elevated");
  assert.deepEqual(report.input, {
    lanAddress: "192.168.110.101",
    gatewayPort: 8787,
  });
  assert.ok(report.checks.length >= 7);
  assert.ok(report.checks.every((check) => check.status === "pass"));
  assert.match(report.checkedAt, /^\d{4}-\d{2}-\d{2}T/);
});

test("maps unavailable non-privileged firewall evidence to partial", () => {
  const facts = healthyFacts();
  facts.firewall.activePolicyError = "Access is denied";
  const { result, report } = runPreflightJson({ facts });

  assert.equal(result.status, 1);
  assert.equal(report.overall, "partial");
  const exposure = report.checks.find(
    (check) => check.id === "public_exposure"
  );
  assert.equal(exposure.status, "partial");
  assert.equal(exposure.failureCategory, "firewall_unavailable");
  assert.ok(exposure.nextActions.some((action) => action.requiresElevation));
});

test("maps standard-user firewall evidence to insufficient_privileges", () => {
  const facts = healthyFacts();
  facts.administrator = false;
  facts.firewall.queryError = "Access is denied";
  facts.firewall.rules = [];
  facts.firewall.activePolicyError = "Access is denied";
  const { result, report } = runPreflightJson({ facts });

  assert.equal(result.status, 1);
  assert.equal(report.overall, "insufficient_privileges");
  assert.equal(report.privilege, "standard");
  for (const id of ["privilege", "firewall_rule", "public_exposure"]) {
    const check = report.checks.find((candidate) => candidate.id === id);
    assert.equal(check.status, "insufficient_privileges", id);
    assert.ok(check.nextActions.length > 0, id);
  }
  assert.ok(
    report.checks
      .flatMap((check) => check.nextActions)
      .some((action) => action.text.includes("never elevates automatically"))
  );
});

test("maps a LAN health failure to fail with Next remediation", () => {
  const facts = healthyFacts();
  facts.health.lan = {
    reached: false,
    statusCode: null,
    ok: false,
    service: null,
    error: "request timed out",
  };
  const { result, report } = runPreflightJson({ facts });

  assert.equal(result.status, 1);
  assert.equal(report.overall, "fail");
  const lanHealth = report.checks.find((check) => check.id === "lan_health");
  assert.equal(lanHealth.status, "fail");
  assert.equal(lanHealth.failureCategory, "health_unreachable");
  assert.ok(
    lanHealth.nextActions.some(
      (action) =>
        action.actionId === "open-firewall-remediation" &&
        action.requiresElevation
    )
  );
});

test("keeps invalid target and incomplete facts machine-readable", () => {
  const invalid = runPreflightJson({ lanAddress: "8.8.8.8" });
  assert.equal(invalid.result.status, 2);
  assert.equal(invalid.report.overall, "fail");
  assert.equal(invalid.report.checks[0].id, "preflight");
  assert.equal(
    invalid.report.checks[0].failureCategory,
    "preflight_incomplete"
  );

  const facts = healthyFacts();
  delete facts.health.local;
  const incomplete = runPreflightJson({ facts });
  assert.equal(incomplete.result.status, 2);
  assert.equal(incomplete.report.overall, "fail");
  assert.match(incomplete.report.checks[0].summary, /incomplete/i);
  assert.deepEqual(incomplete.report.checks[0].evidence.missingFacts, [
    "health.local",
  ]);
});

test("JSON readiness inspection leaves Windows firewall state unchanged", () => {
  const before = readFirewallState();
  assert.equal(before.status, 0, before.stderr || before.stdout);

  const facts = healthyFacts();
  facts.firewall.activePolicyError = "Access is denied";
  const check = runPreflightJson({ facts });
  assert.equal(check.result.status, 1);

  const after = readFirewallState();
  assert.equal(after.status, 0, after.stderr || after.stdout);
  assert.equal(after.stdout, before.stdout);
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
    ["profile mask", (rule) => (rule.profilesNumeric = 0), /profilesNumeric=0/],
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

test("fails when the managed rule permits edge traversal or overrides block rules", () => {
  const unsafeCases = [
    [
      "edge traversal",
      (rule) => (rule.edgeTraversalPolicy = "Allow"),
      /edgeTraversalPolicy=Allow/,
    ],
    [
      "override block rules",
      (rule) => (rule.overrideBlockRules = "True"),
      /overrideBlockRules=True/,
    ],
    [
      "loose source mapping",
      (rule) => (rule.looseSourceMapping = "True"),
      /looseSourceMapping=True/,
    ],
    [
      "local-only mapping",
      (rule) => (rule.localOnlyMapping = "True"),
      /localOnlyMapping=True/,
    ],
  ];

  for (const [label, mutate, detail] of unsafeCases) {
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

test("fails when an active Public-profile allow exposes the Gateway port", () => {
  const facts = healthyFacts();
  facts.firewall.activeInboundAllowRules = [activePublicRule()];

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL public exposure/);
  assert.match(result.stdout, /Corp Public Gateway 8787/);
  assert.match(result.stdout, /profiles=Public/);
  assert.match(result.stdout, /GroupPolicy/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails when an active all-profile allow exposes the Gateway port", () => {
  const facts = healthyFacts();
  facts.firewall.activeInboundAllowRules = [
    activePublicRule({
      name: "Unmanaged Any Profile 8787",
      displayName: "Unmanaged Any Profile 8787",
      profiles: ["Any"],
      profilesNumeric: 0,
    }),
  ];

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL public exposure/);
  assert.match(result.stdout, /Unmanaged Any Profile 8787/);
  assert.match(result.stdout, /profiles=Any/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails for active public rules whose port range and protocol cover the Gateway", () => {
  const facts = healthyFacts();
  facts.firewall.activeInboundAllowRules = [
    activePublicRule({
      name: "Corp Wide Range 8700-8800",
      displayName: "Corp Wide Range 8700-8800",
      profiles: ["Domain", "Private", "Public"],
      profilesNumeric: 7,
      protocol: "Any",
      localPorts: ["8700-8800"],
      localAddresses: ["192.168.110.0-192.168.110.255"],
    }),
  ];

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL public exposure/);
  assert.match(result.stdout, /Corp Wide Range 8700-8800/);
  assert.match(result.stdout, /profiles=Domain,Private,Public/);
  assert.match(result.stdout, /localPorts=8700-8800/);
});

test("fails when an active matching rule enables edge traversal or block overrides", () => {
  const unsafeCases = [
    [
      "edge traversal",
      (rule) => (rule.edgeTraversalPolicy = "Allow"),
      /edgeTraversalPolicy=Allow/,
    ],
    [
      "block override",
      (rule) => (rule.overrideBlockRules = "True"),
      /overrideBlockRules=True/,
    ],
    [
      "loose source mapping",
      (rule) => (rule.looseSourceMapping = "True"),
      /looseSourceMapping=True/,
    ],
  ];

  for (const [label, mutate, detail] of unsafeCases) {
    const rule = activePublicRule({
      name: `Unmanaged ${label}`,
      displayName: `Unmanaged ${label}`,
      profiles: ["Private"],
      profilesNumeric: 2,
    });
    mutate(rule);

    const facts = healthyFacts();
    facts.firewall.activeInboundAllowRules = [rule];
    const result = runPreflight({ facts });

    assert.equal(
      result.status,
      1,
      `${label}: ${result.stderr || result.stdout}`
    );
    assert.match(result.stdout, /FAIL public exposure/);
    assert.match(result.stdout, detail);
  }
});

test("fails when the effective active firewall policy cannot be inspected", () => {
  const facts = healthyFacts();
  facts.firewall.activePolicyError = "Access is denied";

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL public exposure: could not inspect/);
  assert.match(result.stdout, /Access is denied/);
  assert.match(result.stdout, /LAN readiness: NOT READY/);
});

test("fails closed when an active public rule lacks usable filters", () => {
  const facts = healthyFacts();
  facts.firewall.activeInboundAllowRules = [
    activePublicRule({
      protocol: null,
      localPorts: [],
      localAddresses: [],
      error: "port and address filters unavailable",
    }),
  ];

  const result = runPreflight({ facts });

  assert.equal(result.status, 1, result.stderr || result.stdout);
  assert.match(result.stdout, /FAIL public exposure/);
  assert.match(result.stdout, /Corp Public Gateway 8787/);
});

test("does not flag active public rules that cannot reach TCP/8787 on the target", () => {
  const unrelatedRules = [
    activePublicRule({
      name: "Wrong port",
      displayName: "Wrong port",
      localPorts: ["8788"],
    }),
    activePublicRule({
      name: "UDP only",
      displayName: "UDP only",
      protocol: "UDP",
    }),
    activePublicRule({
      name: "Other local address",
      displayName: "Other local address",
      localAddresses: ["10.20.30.40"],
    }),
  ];

  for (const rule of unrelatedRules) {
    const facts = healthyFacts();
    facts.firewall.activeInboundAllowRules = [rule];

    const result = runPreflight({ facts });

    assert.equal(
      result.status,
      0,
      `${rule.name}: ${result.stderr || result.stdout}`
    );
    assert.match(result.stdout, /PASS public exposure/);
    assert.match(result.stdout, /LAN readiness: READY/);
  }
});

test("configure plan keeps safe rules and repairs unsafe edge/override rules", () => {
  const safeResult = runConfigurePlan();

  assert.equal(safeResult.status, 0, safeResult.stderr || safeResult.stdout);
  assert.match(safeResult.stdout, /KEEP firewall rule/);

  const unsafeFacts = healthyFacts();
  unsafeFacts.firewall.rules[0].edgeTraversalPolicy = "Allow";
  unsafeFacts.firewall.rules[0].overrideBlockRules = "True";
  const unsafeResult = runConfigurePlan(unsafeFacts);

  assert.equal(
    unsafeResult.status,
    0,
    unsafeResult.stderr || unsafeResult.stdout
  );
  assert.match(unsafeResult.stdout, /REPAIR firewall rule/);
  assert.match(unsafeResult.stdout, /edgeTraversalPolicy=Allow/);
  assert.match(unsafeResult.stdout, /overrideBlockRules=True/);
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

function assertRemediation(result, expected) {
  const output = `${result.stdout}${result.stderr}`;
  assert.match(output, /^Next: .+/m, output);
  assert.match(output, expected, output);
}

test("every LAN failure class reports actionable Next remediation", () => {
  const scenarios = [
    {
      name: "bad target",
      result: () => runPreflight({ lanAddress: "8.8.8.8" }),
      expected: /private-LAN IPv4 address/,
    },
    {
      name: "malformed facts",
      result: () => runPreflight({ rawFacts: "{" }),
      expected: /valid facts/,
    },
    {
      name: "incomplete facts",
      result: () => {
        const facts = healthyFacts();
        delete facts.health.local;
        return runPreflight({ facts });
      },
      expected: /complete LAN readiness facts fixture/,
    },
    {
      name: "missing adapter address",
      result: () => {
        const facts = healthyFacts();
        facts.targetInterface.found = false;
        return runPreflight({ facts });
      },
      expected: /Up LAN adapter with the Private network profile/,
    },
    {
      name: "adapter down",
      result: () => {
        const facts = healthyFacts();
        facts.targetInterface.adapterStatus = "Down";
        return runPreflight({ facts });
      },
      expected: /Up LAN adapter with the Private network profile/,
    },
    {
      name: "public network profile",
      result: () => {
        const facts = healthyFacts();
        facts.targetInterface.networkCategory = "Public";
        return runPreflight({ facts });
      },
      expected: /Up LAN adapter with the Private network profile/,
    },
    {
      name: "non-admin",
      result: () => {
        const facts = healthyFacts();
        facts.administrator = false;
        return runPreflight({ facts });
      },
      expected: /elevated PowerShell/,
    },
    {
      name: "no listener",
      result: () => {
        const facts = healthyFacts();
        facts.listeners = [];
        return runPreflight({ facts });
      },
      expected: /pnpm start/,
    },
    {
      name: "no local health",
      result: () => {
        const facts = healthyFacts();
        facts.health.local.reached = false;
        facts.health.local.statusCode = null;
        facts.health.local.ok = false;
        return runPreflight({ facts });
      },
      expected: /pnpm start/,
    },
    {
      name: "no LAN health",
      result: () => {
        const facts = healthyFacts();
        facts.health.lan.reached = false;
        facts.health.lan.statusCode = null;
        facts.health.lan.ok = false;
        return runPreflight({ facts });
      },
      expected: /pnpm firewall:lan/,
    },
    {
      name: "missing firewall rule",
      result: () => {
        const facts = healthyFacts();
        facts.firewall.rules = [];
        return runPreflight({ facts });
      },
      expected: /pnpm firewall:lan/,
    },
    {
      name: "wrong firewall rule",
      result: () => {
        const facts = healthyFacts();
        facts.firewall.rules[0].profiles = ["Public"];
        return runPreflight({ facts });
      },
      expected: /pnpm firewall:lan/,
    },
    {
      name: "firewall inspection failure",
      result: () => {
        const facts = healthyFacts();
        facts.firewall.queryError = "Access is denied";
        facts.firewall.rules = [];
        return runPreflight({ facts });
      },
      expected: /Inspect Windows Firewall from an elevated PowerShell/,
    },
    {
      name: "active policy inspection failure",
      result: () => {
        const facts = healthyFacts();
        facts.firewall.activePolicyError = "Access is denied";
        return runPreflight({ facts });
      },
      expected: /Get-NetFirewallRule -PolicyStore ActiveStore/,
    },
  ];

  for (const scenario of scenarios) {
    const result = scenario.result();
    assert.notEqual(result.status, 0, scenario.name);
    assertRemediation(result, scenario.expected);
  }
});
