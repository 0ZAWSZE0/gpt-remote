; GPT Remote Operations per-user installer with version-atomic upgrade and data-safe uninstall.
; The fixed activation helper also performs register-app and rollback-upgrade internally when needed.
#ifndef StageRoot
  #define StageRoot "..\output\windows\stage"
#endif
#ifndef ProductVersion
  #define ProductVersion "0.1.0"
#endif
#define ProductName "GPT Remote Operations"
#define ProductId "GPTRemote.Operations"
#define UriScheme "gptremote-recovery"
#define AppId "GPTRemote.Operations.Installer"

[Setup]
AppId={#AppId}
AppName={#ProductName}
AppVersion={#ProductVersion}
AppVerName={#ProductName} {#ProductVersion}
AppPublisher=GPT Remote
DefaultDirName={localappdata}\Programs\{#ProductName}
DefaultGroupName={#ProductName}
DisableProgramGroupPage=yes
DisableDirPage=no
UsePreviousAppDir=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\output\installer
OutputBaseFilename=GPT-Remote-Operations-{#ProductVersion}-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes
CloseApplications=no
RestartApplications=no
UninstallDisplayIcon={app}\versions\{#ProductVersion}\gpt_remote_operations.exe
AppMutex=Local\GPTRemote.Operations
VersionInfoVersion={#ProductVersion}
VersionInfoProductName={#ProductName}
VersionInfoCompany=GPT Remote

[Files]
Source: "{#StageRoot}\*"; DestDir: "{app}"; Excludes: "active-version.json"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#StageRoot}\versions\{#ProductVersion}\gpt-remote-operations-recovery.exe"; DestDir: "{tmp}"; Flags: dontcopy
Source: "{#StageRoot}\versions\{#ProductVersion}\install-manifest.json"; DestDir: "{tmp}"; Flags: dontcopy

[Icons]
Name: "{autoprograms}\{#ProductName}"; Filename: "{app}\versions\{#ProductVersion}\gpt_remote_operations.exe"; WorkingDir: "{app}\versions\{#ProductVersion}"; Comment: "Open GPT Remote Operations"; AppUserModelID: "GPTRemote.Operations"
Name: "{autoprograms}\GPT Remote Operations Recovery"; Filename: "{app}\gpt-remote-operations-recovery.exe"; Parameters: "status"; WorkingDir: "{app}"; Comment: "Inspect or recover the local Service Supervisor"; AppUserModelID: "GPTRemote.Operations"

[Registry]
Root: HKCU; Subkey: "Software\Classes\{#UriScheme}"; ValueType: string; ValueName: ""; ValueData: "URL:GPT Remote Operations Recovery"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#UriScheme}"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#UriScheme}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\gpt-remote-operations-recovery.exe,0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#UriScheme}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\gpt-remote-operations-recovery.exe"" ""%1"""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#ProductId}"; ValueType: string; ValueName: "DisplayName"; ValueData: "{#ProductName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#ProductId}"; ValueType: string; ValueName: "IconUri"; ValueData: "{app}\versions\{#ProductVersion}\gpt_remote_operations.exe"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\GPT Remote Operations"; ValueType: string; ValueName: "InstallRoot"; ValueData: "{app}"; Flags: uninsdeletekey

[UninstallDelete]
Type: filesandordirs; Name: "{app}\versions"
Type: files; Name: "{app}\active-version.json"
Type: files; Name: "{app}\gpt-remote-operations-recovery.exe"

[Code]
var
  StackWarningPage: TOutputMsgWizardPage;
  MigrationChoicePage: TInputOptionWizardPage;
  MigrationSourcePage: TInputQueryWizardPage;
  MigrationConfirmPage: TInputOptionWizardPage;
  UninstallDataPage: TInputOptionWizardPage;
  MigrateLegacyData: Boolean;
  MigrationSource: String;
  MigrationConfirmed: Boolean;
  DeleteOperationsData: Boolean;
  WasUpgrade: Boolean;
  PreUpgradeShutdownCompleted: Boolean;
  UpgradeActivationCompleted: Boolean;
  UpgradeRestartAttempted: Boolean;
  UpgradeRequestPath: String;
  PreflightResultPath: String;
  ActivationResultPath: String;
  MigrationResultPath: String;

function HasCmdLineParam(Name: String): Boolean;
var
  I: Integer;
  Value: String;
begin
  Result := False;
  for I := 1 to ParamCount do begin
    Value := ParamStr(I);
    if (LowerCase(Value) = LowerCase(Name)) or
       (Copy(LowerCase(Value), 1, Length(Name) + 1) = LowerCase(Name) + '=') then begin
      Result := True;
      Exit;
    end;
  end;
end;

function CmdLineValue(Name: String): String;
var
  I: Integer;
  Value: String;
  Prefix: String;
begin
  Result := '';
  Prefix := LowerCase(Name) + '=';
  for I := 1 to ParamCount do begin
    Value := ParamStr(I);
    if Copy(LowerCase(Value), 1, Length(Prefix)) = Prefix then begin
      Result := Copy(Value, Length(Prefix) + 1, Length(Value));
      Exit;
    end;
  end;
end;

function SecondDeleteConfirmation(): Boolean; forward;

function JsonEscape(Value: String): String;
begin
  Result := Value;
  StringChangeEx(Result, '\', '\\', True);
  StringChangeEx(Result, '"', '\"', True);
end;

function BoolJson(Value: Boolean): String;
begin
  if Value then Result := 'true' else Result := 'false';
end;

function DataRootPath(): String;
var
  LocalAppData: String;
begin
  LocalAppData := GetEnv('LOCALAPPDATA');
  if LocalAppData = '' then
    LocalAppData := ExpandConstant('{localappdata}');
  Result := LocalAppData + '\GPT Remote Operations';
end;

function SetupRootPath(): String;
var
  StoredRoot: String;
begin
  if RegQueryStringValue(HKCU, 'Software\GPT Remote Operations', 'InstallRoot', StoredRoot) and (StoredRoot <> '') then
    Result := StoredRoot
  else
    Result := ExpandConstant('{localappdata}\Programs\{#ProductName}');
end;

function ActiveVersionPath(): String;
begin
  Result := SetupRootPath() + '\active-version.json';
end;

function ExistingInstall(): Boolean;
begin
  Result := FileExists(ActiveVersionPath());
end;

function DefaultLegacySource(): String;
begin
  Result := '';
  if FileExists(ExpandConstant('{src}\apps\gateway\data\gpt-remote.db')) then
    Result := ExpandConstant('{src}\apps\gateway\data')
  else if FileExists(ExpandConstant('{src}\..\apps\gateway\data\gpt-remote.db')) then
    Result := ExpandConstant('{src}\..\apps\gateway\data')
  else if FileExists(ExpandConstant('{localappdata}\Programs\{#ProductName}\gateway\data\gpt-remote.db')) then
    Result := ExpandConstant('{localappdata}\Programs\{#ProductName}\gateway\data');
end;

procedure InitializeWizard();
begin
  StackWarningPage := CreateOutputMsgPage(
    wpWelcome,
    'Upgrade warning / 升级提示',
    'The local service stack will be briefly unavailable.',
    'This installer gracefully stops the Service Supervisor and its managed process trees before replacing the immutable suite version.' + #13#10 + #13#10 +
    '如果兼容性或数据检查失败，安装会在停止服务前终止；升级失败时会尝试经固定控制管道回滚。安装器不会强杀不受管的进程。'
  );

  MigrationChoicePage := CreateInputOptionPage(
    wpSelectDir,
    'Legacy Gateway data / 旧版 Gateway 数据',
    'Choose whether to copy an existing Gateway data directory.',
    'The default starts with new data. Migration is a one-time, read-only SQLite backup; the original source is never modified or deleted.',
    True,
    False
  );
  MigrationChoicePage.Add('Start with new data / 使用新数据');
  MigrationChoicePage.Add('Copy existing Gateway data / 复制现有 Gateway 数据');
  MigrationChoicePage.Values[0] := True;

  MigrationSourcePage := CreateInputQueryPage(
    MigrationChoicePage.ID,
    'Legacy source / 旧版数据源',
    'Select the folder containing gpt-remote.db.',
    'The folder is read-only. WAL contents are included through the SQLite backup API. The destination is ' + DataRootPath() + '\gateway-data.'
  );
  MigrationSourcePage.Add('Legacy Gateway data folder:', False);
  MigrationSourcePage.Values[0] := DefaultLegacySource();

  MigrationConfirmPage := CreateInputOptionPage(
    MigrationSourcePage.ID,
    'Confirm read-only migration / 确认只读迁移',
    'Explicit confirmation is required before any copy occurs.',
    'The original legacy source will never be overwritten, modified, or deleted. Only the new destination is created.',
    False,
    False
  );
  MigrationConfirmPage.Add('I confirm copying this legacy Gateway data read-only.');
  MigrationConfirmPage.Values[0] := False;

  if HasCmdLineParam('/MigrateLegacyGatewayData') then begin
    MigrateLegacyData := True;
    MigrationChoicePage.Values[0] := False;
    MigrationChoicePage.Values[1] := True;
    MigrationSource := CmdLineValue('/LegacyGatewayData');
    MigrationSourcePage.Values[0] := MigrationSource;
    MigrationConfirmed := HasCmdLineParam('/ConfirmLegacyGatewayMigration');
    MigrationConfirmPage.Values[0] := MigrationConfirmed;
  end;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := False;
  if PageID = StackWarningPage.ID then
    Result := not ExistingInstall()
  else if PageID = MigrationChoicePage.ID then
    Result := ExistingInstall()
  else if PageID = MigrationSourcePage.ID then
    Result := ExistingInstall() or (not MigrationChoicePage.Values[1])
  else if PageID = MigrationConfirmPage.ID then
    Result := ExistingInstall() or (not MigrationChoicePage.Values[1]);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = MigrationConfirmPage.ID then begin
    MigrateLegacyData := MigrationChoicePage.Values[1];
    MigrationSource := Trim(MigrationSourcePage.Values[0]);
    MigrationConfirmed := MigrationConfirmPage.Values[0];
    if MigrateLegacyData and (MigrationSource = '') then begin
      SuppressibleMsgBox('Choose the folder containing gpt-remote.db, or select Start with new data.', mbError, MB_OK, IDOK);
      Result := False;
    end else if MigrateLegacyData and (not MigrationConfirmed) then begin
      SuppressibleMsgBox('You must explicitly confirm the read-only copy. The legacy source will not be modified or deleted.', mbError, MB_OK, IDOK);
      Result := False;
    end;
  end;

  if (UninstallDataPage <> nil) and (CurPageID = UninstallDataPage.ID) and UninstallDataPage.Values[0] then
    Result := SecondDeleteConfirmation();

end;
function InstallerHelperPath(): String;
begin
  Result := ExpandConstant('{tmp}\gpt-remote-operations-recovery.exe');
end;

function TemporaryManifestPath(): String;
begin
  Result := ExpandConstant('{tmp}\install-manifest.json');
end;

function NullableMigrationSourceJson(): String;
begin
  if MigrateLegacyData and (MigrationSource <> '') then
    Result := '"' + JsonEscape(MigrationSource) + '"'
  else
    Result := 'null';
end;

function BuildUpgradeRequest(ResultPath: String): String;
begin
  Result :=
    '{' +
    '"installRoot":"' + JsonEscape(ExpandConstant('{app}')) + '",' +
    '"dataRoot":"' + JsonEscape(DataRootPath()) + '",' +
    '"newVersionRoot":"' + JsonEscape(ExpandConstant('{app}\versions\{#ProductVersion}')) + '",' +
    '"newManifestPath":"' + JsonEscape(TemporaryManifestPath()) + '",' +
    '"backupRoot":"' + JsonEscape(DataRootPath() + '\backups') + '",' +
    '"resultPath":"' + JsonEscape(ResultPath) + '",' +
    '"migrationSource":' + NullableMigrationSourceJson() + ',' +
    '"migrationConfirmed":' + BoolJson(MigrateLegacyData and MigrationConfirmed) +
    '}';
end;

function WriteRequestFile(Path: String; Json: String): Boolean;
begin
  Result := SaveStringToFile(Path, Json, False);
end;

function ReadResultText(ResultPath: String): String;
var
  TextPath: String;
  Text: AnsiString;
begin
  TextPath := ChangeFileExt(ResultPath, '.txt');
  if FileExists(TextPath) then begin
    if LoadStringFromFile(TextPath, Text) then
      Result := Text
    else
      Result := 'The installer helper result file could not be read.';
  end else
    Result := 'The installer helper did not provide a result file. Check the setup log and supervisor-recovery-status.json.';
end;

function ActivationWasRolledBack(): Boolean;
begin
  Result := Pos('state: recovered', ReadResultText(ActivationResultPath)) > 0;
end;

function RunHelper(Verb: String; RequestPath: String; ResultPath: String): Boolean;
var
  Code: Integer;
  Arguments: String;
  ErrorText: String;
begin
  if RequestPath <> '' then
    Arguments := Verb + ' "' + RequestPath + '"'
  else
    Arguments := Verb;
  Result := Exec(
    InstallerHelperPath(),
    Arguments,
    ExpandConstant('{app}'),
    SW_HIDE,
    ewWaitUntilTerminated,
    Code
  );
  if Result and (Code = 0) then
    Exit;
  Result := False;
  if FileExists(ResultPath) then
    ErrorText := ReadResultText(ResultPath)
  else
    ErrorText := 'The fixed installer helper failed with exit code ' + IntToStr(Code) + '. Check the setup log.';
  SuppressibleMsgBox(ErrorText, mbError, MB_OK, IDOK);
end;

function RestartOldSuite(): Boolean;
var
  Code: Integer;
  Helper: String;
begin
  Helper := ExpandConstant('{app}\gpt-remote-operations-recovery.exe');
  if not FileExists(Helper) then begin
    Result := False;
    Exit;
  end;
  Result := Exec(Helper, 'start', ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  IsUpgrade: Boolean;
  ShutdownSucceeded: Boolean;
begin
  Result := '';
  NeedsRestart := False;
  IsUpgrade := ExistingInstall();
  WasUpgrade := IsUpgrade;
#ifdef FAIL_AT_MANIFEST
  Result := 'Injected test-release manifest failure. No files, tasks, processes, or data were changed.';
  Exit;
#endif
  MigrateLegacyData := MigrateLegacyData or MigrationChoicePage.Values[1];
  MigrationSource := Trim(MigrationSourcePage.Values[0]);
  MigrationConfirmed := MigrationConfirmPage.Values[0];
  ShutdownSucceeded := False;

  if MigrateLegacyData and (not MigrationConfirmed) then begin
    Result := 'Legacy Gateway migration requires explicit read-only confirmation. No files were changed.';
    Exit;
  end;
  if MigrateLegacyData and (MigrationSource = '') then begin
    Result := 'Choose the legacy Gateway data folder or start with new data. No files were changed.';
    Exit;
  end;

  ExtractTemporaryFile('gpt-remote-operations-recovery.exe');
  ExtractTemporaryFile('install-manifest.json');
  UpgradeRequestPath := ExpandConstant('{tmp}\upgrade-request.json');
  PreflightResultPath := ExpandConstant('{tmp}\preflight-result.json');
  ActivationResultPath := ExpandConstant('{tmp}\activation-result.json');

  if IsUpgrade then begin
    if not WriteRequestFile(UpgradeRequestPath, BuildUpgradeRequest(PreflightResultPath)) then begin
      Result := 'Could not write the upgrade preflight request. No files were changed.';
      Exit;
    end;
    if not RunHelper('preflight-upgrade', UpgradeRequestPath, PreflightResultPath) then begin
      Result := 'Upgrade preflight refused the package before any file, task, process, or data mutation. Review the actionable result above.';
      Exit;
    end;
    if not RunHelper('shutdown', '', '') then begin
      Result := 'The old Service Supervisor could not be gracefully stopped. No files were replaced and no process was force-killed.';
      Exit;
    end;
    ShutdownSucceeded := True;
    PreUpgradeShutdownCompleted := True;
    if not RunHelper('backup-upgrade', UpgradeRequestPath, PreflightResultPath) then begin
      if ShutdownSucceeded then begin
        UpgradeRestartAttempted := True;
        if not RestartOldSuite() then
          Log('The old Service Supervisor did not restart automatically after backup failure; rollback state was preserved and no process was force-killed.');
      end;
      Result := 'The pre-upgrade backup failed. The old version and data remain intact; the fixed helper attempted to restart the old stack.';
      Exit;
    end;
#ifdef FAIL_AT_POST_SHUTDOWN
    Result := 'Injected test-release failure after graceful shutdown and backup. The old active version remains selected; setup will attempt to restart it without force-killing any process.';
    Exit;
#endif
  end;
end;

procedure DeinitializeSetup();
begin
  if WasUpgrade and PreUpgradeShutdownCompleted and
     (not UpgradeActivationCompleted) and (not UpgradeRestartAttempted) then begin
    UpgradeRestartAttempted := True;
    if RestartOldSuite() then
      Log('Setup ended before activation; restarted the old active suite and preserved rollback state.')
    else
      Log('Setup ended before activation and could not restart the old active suite. Rollback state was preserved; no process was force-killed.');
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  MigrationRequestPath: String;
  MigrationJson: String;
  ManifestPath: String;
  Code: Integer;
begin
  if CurStep <> ssPostInstall then
    Exit;

#ifdef FAIL_AT_ACTIVATION
  if WasUpgrade then begin
    UpgradeRequestPath := ExpandConstant('{tmp}\upgrade-request.json');
    ActivationResultPath := ExpandConstant('{tmp}\injected-activation-result.json');
    if RunHelper('rollback-upgrade', UpgradeRequestPath, ActivationResultPath) then
      UpgradeRestartAttempted := True
    else
      SuppressibleMsgBox('Injected activation failure could not complete rollback. Both version trees and the pre-upgrade backup remain for manual recovery.', mbError, MB_OK, IDOK);
    RaiseException('Injected test-release activation failure after backup. The fixed helper attempted to restore the previous version and Desired State.');
  end;
#endif

  ManifestPath := ExpandConstant('{app}\versions\{#ProductVersion}\install-manifest.json');
  if MigrateLegacyData then begin
    MigrationResultPath := ExpandConstant('{tmp}\migration-result.json');
    MigrationRequestPath := ExpandConstant('{tmp}\migration-request.json');
    MigrationJson :=
      '{' +
      '"sourceDir":"' + JsonEscape(MigrationSource) + '",' +
      '"dataRoot":"' + JsonEscape(DataRootPath()) + '",' +
      '"confirmed":true,' +
      '"manifestPath":"' + JsonEscape(ManifestPath) + '",' +
      '"expectedMigrationHashes":[],' +
      '"resultPath":"' + JsonEscape(MigrationResultPath) + '"' +
      '}';
    if (not SaveStringToFile(MigrationRequestPath, MigrationJson, False)) or
       (not Exec(ExpandConstant('{app}\versions\{#ProductVersion}\gpt-remote-operations-recovery.exe'),
         'migrate-gateway-data "' + MigrationRequestPath + '"', ExpandConstant('{app}'), SW_HIDE,
         ewWaitUntilTerminated, Code)) or (Code <> 0) then begin
      SuppressibleMsgBox(ReadResultText(MigrationResultPath), mbError, MB_OK, IDOK);
      RaiseException('Legacy Gateway migration was refused or failed. The new suite was not activated.');
    end;
  end;

  UpgradeRequestPath := ExpandConstant('{tmp}\upgrade-request.json');
  if not WriteRequestFile(UpgradeRequestPath, BuildUpgradeRequest(ActivationResultPath)) then
    RaiseException('Could not write the activation request. The previous active version remains selected.');
  if not Exec(ExpandConstant('{app}\versions\{#ProductVersion}\gpt-remote-operations-recovery.exe'),
    'activate-upgrade "' + UpgradeRequestPath + '"', ExpandConstant('{app}'), SW_HIDE,
    ewWaitUntilTerminated, Code) or (Code <> 0) then begin
    SuppressibleMsgBox(ReadResultText(ActivationResultPath), mbError, MB_OK, IDOK);
    if ActivationWasRolledBack() then
      UpgradeRestartAttempted := True;
    RaiseException('Suite activation failed. The fixed helper attempted the documented rollback; no process was force-killed.');
  end;
  UpgradeActivationCompleted := True;
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  DeleteOperationsData := HasCmdLineParam('/DELETEOPERATIONSDATA');
  if DeleteOperationsData and (not HasCmdLineParam('/CONFIRMDELETEDATA')) then begin
    SuppressibleMsgBox('Explicit data deletion requires /CONFIRMDELETEDATA as a second confirmation.', mbError, MB_OK, IDOK);
    Result := False;
    Exit;
  end;
  if not UninstallSilent then begin
    UninstallDataPage := CreateInputOptionPage(
      wpSelectTasks,
      'Local operations data / 本地操作数据',
      'Choose whether to preserve or delete local data.',
      'Preservation is the default. Deleting removes only ' + DataRootPath() + ' (Supervisor state, Gateway data, Host Agent identity, logs, backups). Codex CLI data and the legacy migration source are outside this path and are never deleted.',
      False,
      False
    );
    UninstallDataPage.Add('Delete local operations data');
    UninstallDataPage.Values[0] := False;
  end;
end;

function UninstallHelperCommand(Verb: String): Boolean;
var
  Code: Integer;
  Helper: String;
begin
  Helper := ExpandConstant('{app}\gpt-remote-operations-recovery.exe');
  Result := FileExists(Helper) and Exec(Helper, Verb, ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  RequestPath: String;
  ResultPath: String;
  Json: String;
  Code: Integer;
begin
  if CurUninstallStep = usUninstall then begin
    if UninstallDataPage <> nil then
      DeleteOperationsData := UninstallDataPage.Values[0];

    if not UninstallHelperCommand('shutdown') then begin
      SuppressibleMsgBox('The Service Supervisor could not be gracefully stopped. Uninstall aborted; no process was force-killed and local data was preserved.', mbError, MB_OK, IDOK);
      Abort;
    end;
    if (not UninstallHelperCommand('remove-app')) or (not UninstallHelperCommand('remove')) then begin
      SuppressibleMsgBox('The current-user login tasks could not be removed. Uninstall aborted before file removal.', mbError, MB_OK, IDOK);
      Abort;
    end;

    if DeleteOperationsData then begin
      RequestPath := ExpandConstant('{tmp}\delete-data-request.json');
      ResultPath := ExpandConstant('{tmp}\delete-data-result.json');
      Json :=
        '{' +
        '"dataRoot":"' + JsonEscape(DataRootPath()) + '",' +
        '"installRoot":"' + JsonEscape(ExpandConstant('{app}')) + '",' +
        '"confirmed":true,' +
        '"resultPath":"' + JsonEscape(ResultPath) + '"' +
        '}';
      if (not SaveStringToFile(RequestPath, Json, False)) or
         (not Exec(ExpandConstant('{app}\gpt-remote-operations-recovery.exe'),
           'delete-operations-data "' + RequestPath + '"', ExpandConstant('{app}'), SW_HIDE,
           ewWaitUntilTerminated, Code)) or (Code <> 0) then begin
        SuppressibleMsgBox(ReadResultText(ResultPath), mbError, MB_OK, IDOK);
        Abort;
      end;
    end;
  end;
end;

function SecondDeleteConfirmation(): Boolean;
begin
  { The unchecked-by-default option receives a second, path-naming confirmation. }
  Result := MsgBox(
    'Delete all local GPT Remote Operations data at:' + #13#10 + DataRootPath() + #13#10 + #13#10 +
    'This includes Supervisor state, Gateway data, Host Agent identity, logs, backups, and recovery status.' + #13#10 +
    'Codex CLI data and any legacy migration source are outside this path and will NOT be deleted.' + #13#10 + #13#10 +
    'This is the second confirmation. Continue?',
    mbConfirmation,
    MB_YESNO
  ) = IDYES;
end;
