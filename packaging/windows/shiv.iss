; Inno Setup script. Build with: iscc /DAppVersion=0.1.0 packaging\windows\shiv.iss
; Expects target\release\shiv.exe; writes dist\Shiv-<version>-x64-setup.exe.
#ifndef AppVersion
  #error Pass /DAppVersion=<version>
#endif

[Setup]
; Never change AppId: it is how upgrades and the uninstaller find this app.
AppId={{6F2B1D4A-3C57-4E0B-9A18-5D7C2E91B3F4}
AppName=Shiv
AppVersion={#AppVersion}
AppPublisher=baxter-society
AppPublisherURL=https://github.com/baxter-society/shiv
AppSupportURL=https://github.com/baxter-society/shiv/issues
AppUpdatesURL=https://github.com/baxter-society/shiv/releases
DefaultDirName={autopf}\Shiv
DefaultGroupName=Shiv
; Per-user by default (no admin prompt); the dialog offers an all-users install.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Shiv-{#AppVersion}-x64-setup
SetupIconFile=shiv.ico
UninstallDisplayIcon={app}\shiv.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
ChangesEnvironment=yes

[Files]
Source: "..\..\target\release\shiv.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Shiv"; Filename: "{app}\shiv.exe"
Name: "{autodesktop}\Shiv"; Filename: "{app}\shiv.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked
Name: "registeruri"; Description: "Register 1-click GameBanana install links (deadlock-mod-manager://, dlmm://, grimoire://, gb1click://)"
Name: "addtopath"; Description: "Add Shiv to PATH (enables the 'shiv' CLI)"

[Registry]
Root: HKCU; Subkey: "Software\Classes\deadlock-mod-manager"; ValueType: string; ValueName: ""; ValueData: "URL:deadlock-mod-manager Protocol"; Flags: uninsdeletekey; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\deadlock-mod-manager"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\deadlock-mod-manager\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\shiv.exe"" ""%1"""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\deadlock-modmanager"; ValueType: string; ValueName: ""; ValueData: "URL:deadlock-modmanager Protocol"; Flags: uninsdeletekey; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\deadlock-modmanager"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\deadlock-modmanager\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\shiv.exe"" ""%1"""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\dlmm"; ValueType: string; ValueName: ""; ValueData: "URL:dlmm Protocol"; Flags: uninsdeletekey; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\dlmm"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\dlmm\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\shiv.exe"" ""%1"""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\grimoire"; ValueType: string; ValueName: ""; ValueData: "URL:grimoire Protocol"; Flags: uninsdeletekey; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\grimoire"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\grimoire\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\shiv.exe"" ""%1"""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\gb1click"; ValueType: string; ValueName: ""; ValueData: "URL:gb1click Protocol"; Flags: uninsdeletekey; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\gb1click"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: registeruri
Root: HKCU; Subkey: "Software\Classes\gb1click\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\shiv.exe"" ""%1"""; Tasks: registeruri

[Run]
Filename: "{app}\shiv.exe"; Description: "Start Shiv"; Flags: nowait postinstall skipifsilent

[Code]
procedure EnvAddPath(Path: string);
var
  Paths: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths) then
    Paths := '';
  if Pos(';' + Uppercase(Path) + ';', ';' + Uppercase(Paths) + ';') > 0 then
    exit;
  if Paths <> '' then
    Paths := Paths + ';';
  Paths := Paths + Path;
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths);
end;

procedure EnvRemovePath(Path: string);
var
  Paths, Wrapped: string;
  P: Integer;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths) then
    exit;
  Wrapped := ';' + Paths + ';';
  P := Pos(';' + Uppercase(Path) + ';', Uppercase(Wrapped));
  if P = 0 then
    exit;
  Delete(Wrapped, P, Length(Path) + 1);
  if (Length(Wrapped) > 0) and (Wrapped[1] = ';') then
    Delete(Wrapped, 1, 1);
  if (Length(Wrapped) > 0) and (Wrapped[Length(Wrapped)] = ';') then
    Delete(Wrapped, Length(Wrapped), 1);
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Wrapped);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    EnvAddPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    EnvRemovePath(ExpandConstant('{app}'));
end;
