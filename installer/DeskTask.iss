; Setup program for DeskTask, built with Inno Setup 6:
;   iscc /DVersion=2.0.0 installer\DeskTask.iss
; It installs for the current user only, so it never asks for administrator rights.

#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{7C1E5B0A-3C7E-4B55-9A53-DE5C7A5C0D21}
AppName=DeskTask
AppVersion={#Version}
AppVerName=DeskTask {#Version}
AppPublisher=mohanaaddd
AppPublisherURL=https://github.com/mohanaaddd/DeskTask
DefaultDirName={autopf}\DeskTask
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE
SetupIconFile=..\icon.ico
UninstallDisplayIcon={app}\DeskTask.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=DeskTask-Setup

[Tasks]
Name: "startup"; Description: "Start DeskTask when I sign in to Windows"
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\dist\DeskTask.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\DeskTask"; Filename: "{app}\DeskTask.exe"
Name: "{autodesktop}\DeskTask"; Filename: "{app}\DeskTask.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "DeskTask"; ValueData: """{app}\DeskTask.exe"" --autostart"; Tasks: startup

[Run]
Filename: "{app}\DeskTask.exe"; Description: "Start DeskTask now"; Flags: nowait postinstall skipifsilent

[Code]
// A running copy, wherever it was started from, would keep the new one from opening.
// Closing it is safe: DeskTask saves after every change.
procedure CloseDeskTask;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im DeskTask.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseDeskTask;
  Result := '';
end;

// Your tasks in %APPDATA%\DeskTask are left alone, so reinstalling brings them back.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    CloseDeskTask;
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'DeskTask');
  end;
end;
