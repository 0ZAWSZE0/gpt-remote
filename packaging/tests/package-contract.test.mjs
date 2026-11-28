import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const root = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
  ".."
);
const read = (relativePath) =>
  fs.readFileSync(path.join(root, relativePath), "utf8");

test("product identity freezes the installer contract", () => {
  const product = JSON.parse(read("packaging/product.json"));
  assert.equal(product.productName, "GPT Remote Operations");
  assert.equal(product.productId, "GPTRemote.Operations");
  assert.equal(product.uriScheme, "gptremote-recovery");
  assert.equal(product.installDirectoryName, "GPT Remote Operations");
  assert.equal(product.node.version, "22.23.5");
  assert.equal(
    product.node.archiveSha256,
    "4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3"
  );
  assert.equal(product.node.executable, "node/node.exe");
});

test("Inno project is per-user and installs fixed identities", () => {
  const script = read("packaging/GPTRemoteOperations.iss");
  assert.match(script, /PrivilegesRequired=lowest/);
  assert.doesNotMatch(script, /PrivilegesRequired=admin/);
  assert.match(script, /DefaultDirName=\{localappdata\}/);
  assert.doesNotMatch(script, /Program Files/i);
  assert.match(script, /AppMutex=Local\\GPTRemote\.Operations/);
  assert.match(script, /AppUserModelID: "GPTRemote\.Operations"/);
  assert.match(script, /gptremote-recovery/);
  assert.match(script, /gpt-remote-operations-recovery\.exe/);
  assert.match(script, /register-app/);
  assert.match(script, /remove-app/);
});

test("build wrapper pins Node and gives compiler remediation", () => {
  const script = read("scripts/package-windows.ps1");
  assert.match(script, /product\.node\.version/);
  assert.match(script, /nodeSha256/);
  assert.match(script, /winget install --id JRSoftware\.InnoSetup/);
  assert.match(script, /node\\node\.exe/);
  assert.match(script, /--config\.node-linker=hoisted/);
  assert.match(script, /better-sqlite3\\prebuilds\\win32-x64\.node/);
  assert.match(script, /argon2-win32-x64-msvc/);
  assert.match(script, /repair|checksum mismatch|wrong checksum/i);
});

test("installer staging does not contain firewall mutation or admin paths", () => {
  const packageScript = read("scripts/package-windows.ps1");
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  assert.doesNotMatch(
    packageScript,
    /(New|Set|Remove|Enable|Disable)-NetFirewallRule|netsh\s+advfirewall/i
  );
  assert.doesNotMatch(
    innoScript,
    /(New|Set|Remove|Enable|Disable)-NetFirewallRule|netsh\s+advfirewall/i
  );
  assert.doesNotMatch(innoScript, /Program Files/i);
});

test("installer staging excludes local Gateway runtime data and environment files", () => {
  const script = read("scripts/package-windows.ps1");
  assert.match(script, /gatewayRuntimeData/);
  assert.match(
    script,
    /Remove-Item -LiteralPath \$gatewayRuntimeData -Recurse -Force/
  );
  assert.match(script, /forbiddenPayloadPaths/);
  assert.match(script, /gateway\\data/);
  assert.match(script, /gateway\\\.env/);
});

test("Operations App owns a fixed AUMID and one process instance", () => {
  const source = read("apps/operations-app/windows/runner/main.cpp");
  assert.match(source, /GPTRemote\.Operations/);
  assert.match(source, /CreateMutexW/);
  assert.match(source, /SetCurrentProcessExplicitAppUserModelID/);
});

test("Supervisor resolves node.exe by absolute install path", () => {
  const source = read("apps/service-supervisor/src/config.rs");
  assert.match(
    source,
    /join\("node"\)\.join\("node\.exe"\)|join\("node"\)\.join\("node\.exe"\)/
  );
  assert.doesNotMatch(source, /PathBuf::from\("node"\)/);
});

test("fresh-install smoke exercises the packaged suite without host toolchains", () => {
  const smoke = read("scripts/smoke-install-windows.ps1");
  assert.match(smoke, /nodeOnPath/);
  assert.match(smoke, /cargoOnPath/);
  assert.match(smoke, /RuleHash/i);
  assert.match(smoke, /AppUserModelID/i);
  assert.match(smoke, /single-instance/i);
  assert.match(smoke, /enrollmentApproved/);
  assert.match(smoke, /Start-Process -FilePath \$Uri/);
  assert.match(smoke, /registered-uri-shell-execute/);
  assert.match(smoke, /operations-app\.png/);
  assert.match(smoke, /cleanup\.json/);
  assert.match(smoke, /Join-Path \$systemRoot 'System32\\schtasks\.exe'/);
  assert.doesNotMatch(smoke, /System32schtasks\.exe/);
});

test("the fixed recovery URI cannot expose privileged helper verbs", () => {
  const source = read(
    "apps/service-supervisor/src/bin/gpt-remote-operations-recovery.rs"
  );
  assert.match(source, /parse_command_value/);
  assert.match(source, /gptremote-recovery:\/\/start/);
  assert.match(source, /gptremote-recovery:\/\/restart/);
  assert.match(source, /"start" \| "start\/"/);
  assert.match(source, /gptremote-recovery:\/\/shutdown/);
});

test("fresh-install smoke records real process, network, and no-force-kill evidence", () => {
  const smoke = read("scripts/smoke-install-windows.ps1");
  for (const scenario of [
    "$processEvidence['start']",
    "$processEvidence['stop']",
    "$processEvidence['forceStop']",
    "$processEvidence['nestedAppServerRestart']",
    "$processEvidence['stackOrdering']",
  ]) {
    assert.ok(
      smoke.includes(scenario),
      `missing fresh-install process evidence: ${scenario}`
    );
  }
  const processFixture = read(
    "apps/service-supervisor/tests/recovery_and_unmanaged.rs"
  );
  for (const scenario of [
    '"timeout"',
    '"forceStop"',
    '"autoRecovery"',
    '"unmanagedDetection"',
  ]) {
    assert.ok(
      processFixture.includes(scenario),
      `missing real process-fixture evidence: ${scenario}`
    );
  }
  assert.match(smoke, /networkBefore = Get-NetworkSnapshot/);
  assert.match(smoke, /networkAfter = Get-NetworkSnapshot/);
  assert.match(smoke, /noForceKillUsed = \$true/);
  assert.doesNotMatch(smoke, /Stop-Process[^\n]*-Force/);
});

test("Windows E2E verifier combines fresh and process-fixture evidence", () => {
  const verifier = read("scripts/verify-operations-windows-e2e.ps1");
  assert.match(verifier, /GPT_REMOTE_OPERATIONS_PROCESS_EVIDENCE/);
  assert.match(verifier, /processFixture\.phase/);
  assert.match(verifier, /processFixture\.scenarios/);
  assert.match(verifier, /processFixture\.supervisorVersion/);
  assert.match(verifier, /processFixtureEvidenceSha256/);
});
