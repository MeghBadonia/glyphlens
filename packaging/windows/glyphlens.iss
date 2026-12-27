; Installer for the current user, so it needs no administrator rights.
; iscc /DArch=x64 /DVersion=0.2.0 packaging\windows\glyphlens.iss
[Setup]
AppId={{5E0C7A52-6E0F-4C55-9D5B-2A7C61F0B7A4}
AppName=Glyphlens
AppVersion={#Version}
AppPublisher=Megh Badonia
AppPublisherURL=https://github.com/MeghBadonia/glyphlens
DefaultDirName={autopf}\Glyphlens
DefaultGroupName=Glyphlens
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
MinVersion=10.0
LicenseFile=..\..\LICENSE
SetupIconFile=..\glyphlens.ico
UninstallDisplayIcon={app}\glyphlens.exe
OutputDir=..\..\dist
OutputBaseFilename=glyphlens-windows-{#Arch}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: desktopicon; Description: "Add a desktop shortcut"

[Files]
Source: "..\..\dist\glyphlens-windows-{#Arch}.exe"; DestDir: "{app}"; DestName: "glyphlens.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"
Source: "..\..\licenses\*"; DestDir: "{app}\licenses"

[Icons]
Name: "{group}\Glyphlens"; Filename: "{app}\glyphlens.exe"
Name: "{autodesktop}\Glyphlens"; Filename: "{app}\glyphlens.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\glyphlens.exe"; Description: "Open Glyphlens"; Flags: nowait postinstall skipifsilent
