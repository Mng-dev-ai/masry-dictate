; Built by .github/workflows/windows.yml, which passes AppVersion and TinyasrLicense.
#define Name "Masry Dictate"
#define Exe "masry-dictate.exe"

[Setup]
AppId={{6F0B7C1E-52A4-4C0B-9C39-6E1D4B7A9F25}
AppName={#Name}
AppVersion={#AppVersion}
AppPublisher=Michael Gendy
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
CloseApplications=no
WizardStyle=modern
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\{#Exe}
OutputDir=target\installer
OutputBaseFilename=Masry-Dictate-Setup-{#AppVersion}

[Files]
Source: "target\release\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\transcribe.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\ggml.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\ggml-base.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\ggml-cpu.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#TinyasrLicense}"; DestDir: "{app}"; DestName: "LICENSE-tinyasr.txt"; Flags: ignoreversion
Source: "target\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Exe}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#Name}"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\{#Exe}"; Description: "Start {#Name}"; Flags: postinstall nowait skipifsilent

[UninstallRun]
Filename: "{app}\{#Exe}"; Parameters: "--quit"; RunOnceId: "Quit"

[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\{#Name}\Models"

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Exe: String;
  ExitCode: Integer;
begin
  Result := '';
  Exe := ExpandConstant('{app}\{#Exe}');
  if FileExists(Exe) then
    if not Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ExitCode) or (ExitCode <> 0) then
      Result := '{#Name} is still running. Quit it from its icon in the taskbar, then try again.';
end;
