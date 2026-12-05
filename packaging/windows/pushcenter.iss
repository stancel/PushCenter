; Inno Setup script for PushCenter (EXPERIMENTAL Windows build).
; Built by CI: ISCC /DAppVersion=<version> packaging\windows\pushcenter.iss
; after packaging/windows/bundle.sh has filled dist\PushCenter.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6F0B9A52-3C1E-4D7B-9E3A-2B8C51D4A7E9}
AppName=PushCenter
AppVersion={#AppVersion}
AppVerName=PushCenter {#AppVersion}
AppPublisher=Brad Stancel
AppPublisherURL=https://github.com/stancel/PushCenter
AppSupportURL=https://github.com/stancel/PushCenter/issues
AppComments=Desktop push notifications. Unofficial Pushover Open Client, not released or supported by Pushover.
DefaultDirName={autopf}\PushCenter
DefaultGroupName=PushCenter
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\..\LICENSE
SetupIconFile=..\..\dist\pushcenter.ico
UninstallDisplayIcon={app}\pushcenter.ico
OutputDir=..\..\dist
OutputBaseFilename=PushCenter-{#AppVersion}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; Flags: unchecked
Name: "startup"; Description: "Start PushCenter when I &sign in"; Flags: unchecked

[Files]
Source: "..\..\dist\PushCenter\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\PushCenter"; Filename: "{app}\bin\pushcenter.exe"; IconFilename: "{app}\pushcenter.ico"; AppUserModelID: "io.github.stancel.PushCenter"
Name: "{autodesktop}\PushCenter"; Filename: "{app}\bin\pushcenter.exe"; IconFilename: "{app}\pushcenter.ico"; Tasks: desktopicon
Name: "{userstartup}\PushCenter"; Filename: "{app}\bin\pushcenter.exe"; Parameters: "--hidden"; IconFilename: "{app}\pushcenter.ico"; Tasks: startup

[Run]
Filename: "{app}\bin\pushcenter.exe"; Description: "Launch PushCenter"; Flags: nowait postinstall skipifsilent
