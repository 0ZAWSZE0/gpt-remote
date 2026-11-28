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

test("package manifest carries explicit upgrade schema and Gateway migration hashes", () => {
  const script = read("scripts/package-windows.ps1");
  assert.match(script, /supervisorSchemaVersion/);
  assert.match(script, /gatewayMigrations/);
  assert.match(script, /0000_initial\.sql/);
  assert.match(script, /Get-FileHash[^\n]*\.FullName/i);
});

test("package manifest derives the Supervisor schema from the migration source", () => {
  const script = read("scripts/package-windows.ps1");
  assert.match(script, /apps\\service-supervisor\\src\\persistence\.rs/);
  assert.match(script, /MIGRATIONS/);
  assert.match(
    script,
    /Measure-Object\s+-Maximum|Sort-Object[^\n]*-Descending/
  );
  assert.doesNotMatch(script, /supervisorSchemaVersion\s*=\s*7/);
});

test("package manifest is UTF-8 without BOM so artifact paths remain exact", () => {
  const packageScript = read("scripts/package-windows.ps1");
  assert.match(
    packageScript,
    /New-Object System\.Text\.UTF8Encoding -ArgumentList \$false/i
  );
  assert.match(
    packageScript,
    /\[System\.IO\.File\]::WriteAllText\([^\n]*manifestPath[^\n]*utf8NoBom/i
  );
});

test("version payload contains the fixed helper and the active pointer is activation-owned", () => {
  const packageScript = read("scripts/package-windows.ps1");
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  assert.match(
    packageScript,
    /Copy-Item[^\n]*recoveryBinary[^\n]*payloadRoot/i
  );
  assert.match(innoScript, /Excludes:\s*"active-version\.json"/i);
  assert.match(innoScript, /preflight-upgrade/);
  assert.match(innoScript, /backup-upgrade/);
  assert.match(innoScript, /activate-upgrade/);
  assert.match(innoScript, /rollback-upgrade/);
});

test("setup detects an existing install without expanding {app} before the wizard initializes", () => {
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  assert.match(innoScript, /function SetupRootPath\(\): String;/);
  assert.match(innoScript, /RegQueryStringValue\(HKCU,[\s\S]*?InstallRoot/i);
  const activeVersionPath = innoScript.match(
    /function ActiveVersionPath\(\): String;[\s\S]*?end;/
  );
  assert.ok(activeVersionPath, "ActiveVersionPath function must exist");
  assert.doesNotMatch(activeVersionPath[0], /ExpandConstant\('\{app\}'\)/);
  const dataRootPath = innoScript.match(
    /function DataRootPath\(\): String;[\s\S]*?end;/
  );
  assert.ok(dataRootPath, "DataRootPath function must exist");
  assert.match(dataRootPath[0], /GetEnv\('LOCALAPPDATA'\)/i);
});

test("uninstall removes every per-user install registry value it owns", () => {
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  const installKey = ["Software", "GPT Remote Operations"].join(
    String.fromCharCode(92)
  );
  assert.ok(!innoScript.includes(`'${installKey}', 'ActiveVersion'`));
  const installRegistryLine = innoScript
    .split(String.fromCharCode(10))
    .map((line) => line.replace(String.fromCharCode(13), ""))
    .find(
      (line) =>
        line.includes('Subkey: "' + installKey + '"') &&
        line.includes("InstallRoot")
    );
  assert.ok(installRegistryLine, "install root registry entry must exist");
  assert.ok(installRegistryLine.includes("Flags: uninsdeletekey"));
});

test("installer presents an explicit non-destructive legacy migration choice", () => {
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  const installScript = read("scripts/install-windows.ps1");
  assert.match(innoScript, /Start with new data/i);
  assert.match(innoScript, /source[^\n]*not[^\n]*(modified|deleted)/i);
  assert.match(innoScript, /migrate-gateway-data/);
  assert.match(innoScript, /LegacyGatewayData/);
  assert.match(innoScript, /MigrateLegacyGatewayData/);
  assert.match(installScript, /LegacyGatewayData/);
  assert.match(installScript, /ConfirmLegacyGatewayMigration/);
});

test("uninstaller warns, preserves by default, and requires a second delete confirmation", () => {
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  const uninstallScript = read("scripts/uninstall-windows.ps1");
  assert.match(innoScript, /Delete local operations data/i);
  assert.match(innoScript, /Values\[0\]\s*:=\s*False/i);
  assert.match(innoScript, /second confirmation|confirm[^\n]*delete/i);
  assert.match(innoScript, /delete-operations-data/);
  assert.match(uninstallScript, /DeleteData/);
  assert.match(uninstallScript, /ConfirmDeleteData/);
  assert.doesNotMatch(
    uninstallScript,
    /continuing so the uninstaller can finish cleanup/i
  );
});

test("uninstall wrapper delegates once to Inno and uses the fixed helper without an uninstaller", () => {
  const script = read("scripts/uninstall-windows.ps1");
  const uninstallerBranch = script.indexOf(
    "if (Test-Path -LiteralPath $uninstaller"
  );
  const recoveryFallback = script.indexOf(
    "} elseif (Test-Path -LiteralPath $recovery"
  );
  assert.ok(
    uninstallerBranch >= 0,
    "wrapper must prefer the owned Inno uninstaller"
  );
  assert.ok(
    recoveryFallback > uninstallerBranch,
    "helper fallback must follow the uninstaller branch"
  );
  assert.match(script, /delete-operations-data/);
  assert.match(script, /ConvertTo-Json/);
});

test("legacy migration validation remains non-blocking in silent mode", () => {
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  assert.match(
    innoScript,
    /SuppressibleMsgBox\('Choose the folder containing gpt-remote\.db/i
  );
  assert.match(
    innoScript,
    /SuppressibleMsgBox\('You must explicitly confirm the read-only copy/i
  );
  assert.doesNotMatch(
    innoScript,
    /\bMsgBox\('Choose the folder containing gpt-remote\.db/i
  );
  assert.doesNotMatch(
    innoScript,
    /\bMsgBox\('You must explicitly confirm the read-only copy/i
  );
});

test("installer helper failures remain non-blocking in silent mode", () => {
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  assert.match(
    innoScript,
    /SuppressibleMsgBox\s*\(ErrorText, mbError, MB_OK, IDOK\)/i
  );
  assert.match(
    innoScript,
    /SuppressibleMsgBox\s*\(ReadResultText\(MigrationResultPath\), mbError, MB_OK, IDOK\)/i
  );
  assert.match(
    innoScript,
    /SuppressibleMsgBox\s*\(ReadResultText\(ActivationResultPath\), mbError, MB_OK, IDOK\)/i
  );
});

test("lifecycle code never force-kills by arbitrary process name or PID", () => {
  const lifecycle = [
    read("packaging/GPTRemoteOperations.iss"),
    read("scripts/uninstall-windows.ps1"),
    read("apps/service-supervisor/src/bin/gpt-remote-operations-recovery.rs"),
  ].join("\n");
  assert.doesNotMatch(lifecycle, /taskkill(?:\.exe)?\s+\/[Ff]/i);
  assert.doesNotMatch(lifecycle, /Stop-Process[^\n]*-Force/i);
  assert.doesNotMatch(lifecycle, /TerminateProcess/i);
  assert.doesNotMatch(
    read("scripts/smoke-install-windows.ps1"),
    /Get-CimInstance[^\n]*Win32_Process|\$leftoverProcess/i
  );
});

test("fresh-install smoke verifies uninstall preserves operational data and removes the app", () => {
  const smoke = read("scripts/smoke-install-windows.ps1");
  assert.match(smoke, /uninstall-preserve-sentinel/i);
  assert.match(smoke, /operationalDataPreserved/i);
  assert.match(smoke, /installRootPresent/i);
  assert.match(smoke, /Smoke cleanup left/i);
});

test("uninstall smoke exercises real default preservation and explicit deletion", () => {
  const smoke = read("scripts/smoke-uninstall-windows.ps1");
  assert.match(smoke, /Invoke-UninstallWrapper/);
  assert.match(smoke, /operationalDataPreserved/);
  assert.match(smoke, /-DeleteData/);
  assert.match(smoke, /-ConfirmDeleteData/);
  assert.match(smoke, /externalCodexDataPreserved/);
  assert.match(smoke, /operationsDataRootRemoved/);
  assert.match(smoke, /defaultInstallRemoved/);
  assert.match(smoke, /defaultTasksRemoved/);
  assert.match(smoke, /defaultRegistryRemoved/);
});

test("packaging enforces one suite version across every component", () => {
  const script = read("scripts/package-windows.ps1");
  for (const versionSource of [
    /package\.json/,
    /apps\\gateway\\package\.json/,
    /apps\\service-supervisor\\Cargo\.toml/,
    /apps\\host-agent\\Cargo\.toml/,
    /apps\\operations-app\\pubspec\.yaml/,
  ]) {
    assert.match(script, versionSource);
  }
  assert.match(script, /Suite version mismatch/);
});

test("packaging exposes reproducible release and rollback failure seams", () => {
  const packageScript = read("scripts/package-windows.ps1");
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  assert.match(packageScript, /\[switch\]\$DryRun/);
  assert.match(packageScript, /\[switch\]\$NoDownload/);
  assert.match(packageScript, /AllowUnsafeTestRelease/);
  assert.match(packageScript, /FAIL_AT_ACTIVATION/);
  assert.match(packageScript, /dry-run\.json|DryRunPath/);
  assert.match(
    packageScript,
    /Pinned Node archive is missing under -NoDownload/
  );
  assert.match(innoScript, /FAIL_AT_ACTIVATION/);
  assert.match(innoScript, /rollback-upgrade/);
});

test("an upgrade that ends after shutdown restarts the old active version without force-killing", () => {
  const packageScript = read("scripts/package-windows.ps1");
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  const smoke = read("scripts/smoke-upgrade-windows.ps1");
  assert.match(packageScript, /post-shutdown/);
  assert.match(packageScript, /FAIL_AT_POST_SHUTDOWN/);
  assert.match(innoScript, /FAIL_AT_POST_SHUTDOWN/);

  const deinitialize = innoScript.match(
    /procedure DeinitializeSetup\(\);[\s\S]*?\nend;/
  );
  assert.ok(deinitialize, "DeinitializeSetup must exist");
  assert.match(deinitialize[0], /PreUpgradeShutdownCompleted/);
  assert.match(deinitialize[0], /UpgradeActivationCompleted/);
  assert.match(deinitialize[0], /RestartOldSuite\(\)/);
  assert.doesNotMatch(
    deinitialize[0],
    /taskkill|Stop-Process|TerminateProcess/i
  );

  const prepare = innoScript.match(
    /function PrepareToInstall\(var NeedsRestart: Boolean\): String;[\s\S]*?\nend;/
  );
  assert.ok(prepare, "PrepareToInstall must exist");
  assert.match(prepare[0], /PreUpgradeShutdownCompleted := True/);
  assert.match(prepare[0], /FAIL_AT_POST_SHUTDOWN/);
  assert.match(prepare[0], /backup-upgrade/);
  assert.match(smoke, /InterruptionInstallerB/);
  assert.match(smoke, /UPGRADE_INTERRUPTION_RESTART=true/);
  assert.match(smoke, /rollbackPhase = \$interruptionState\.phase/);
});

test("activation recovery marks the old suite restart as attempted before setup exits", () => {
  const innoScript = read("packaging/GPTRemoteOperations.iss");
  const activationRecovery = innoScript.match(
    /procedure CurStepChanged\(CurStep: TSetupStep\);[\s\S]*?\nend;/
  );
  assert.ok(activationRecovery, "CurStepChanged must exist");
  assert.match(
    activationRecovery[0],
    /if RunHelper\('rollback-upgrade'[\s\S]*?then\s+UpgradeRestartAttempted := True[\s\S]*?else\s+SuppressibleMsgBox/i
  );
  assert.match(
    activationRecovery[0],
    /if ActivationWasRolledBack\(\) then\s+UpgradeRestartAttempted := True/i
  );
});
