; GPT Remote Operations per-user installer.
; The wrapper passes absolute StageRoot and ProductVersion values.  The defaults
; make the project directly inspectable without requiring generated paths.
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
Source: "{#StageRoot}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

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
Root: HKCU; Subkey: "Software\GPT Remote Operations"; ValueType: string; ValueName: "InstallRoot"; ValueData: "{app}"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\GPT Remote Operations"; ValueType: string; ValueName: "ActiveVersion"; ValueData: "{#ProductVersion}"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\gpt-remote-operations-recovery.exe"; Parameters: "register"; WorkingDir: "{app}"; StatusMsg: "Registering the current-user Service Supervisor login task..."; Flags: runhidden waituntilterminated
Filename: "{app}\gpt-remote-operations-recovery.exe"; Parameters: "register-app"; WorkingDir: "{app}"; StatusMsg: "Registering the current-user Operations App task..."; Flags: runhidden waituntilterminated

[UninstallRun]
Filename: "{app}\gpt-remote-operations-recovery.exe"; Parameters: "shutdown"; WorkingDir: "{app}"; Flags: runhidden waituntilterminated; RunOnceId: "GptRemoteShutdown"
Filename: "{app}\gpt-remote-operations-recovery.exe"; Parameters: "remove-app"; WorkingDir: "{app}"; Flags: runhidden waituntilterminated; RunOnceId: "GptRemoteRemoveAppTask"
Filename: "{app}\gpt-remote-operations-recovery.exe"; Parameters: "remove"; WorkingDir: "{app}"; Flags: runhidden waituntilterminated; RunOnceId: "GptRemoteRemoveSupervisorTask"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\versions"
Type: files; Name: "{app}\active-version.json"
Type: files; Name: "{app}\gpt-remote-operations-recovery.exe"