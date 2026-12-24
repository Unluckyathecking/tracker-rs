; The Windows installer. pack.sh sets VERSION, FOLDER, OUT and FILE.
#define Name "Open Physics Tracker"

[Setup]
; Never change this: it is how a new version finds the old one.
AppId={{1C4A45FC-FDB1-4F01-8C28-579A9A15C031}
AppName={#Name}
AppVersion={#GetEnv("VERSION")}
AppPublisher=Open Physics Tracker contributors
AppPublisherURL=https://github.com/Unluckyathecking/tracker-rs
; For one person, in their own folder, so nobody needs an administrator.
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SourceDir={#GetEnv("FOLDER")}
OutputDir={#GetEnv("OUT")}
OutputBaseFilename={#GetEnv("FILE")}
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\icon.ico
WizardStyle=modern

[InstallDelete]
Type: filesandordirs; Name: "{app}\licences"

[Files]
Source: "*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Tasks]
Name: desktop; Description: "Put an icon on the desktop"; Flags: unchecked

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Name}.exe"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Name}.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktop

[Run]
Filename: "{app}\{#Name}.exe"; Description: "Open {#Name}"; Flags: nowait postinstall skipifsilent
