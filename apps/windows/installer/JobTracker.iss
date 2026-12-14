; Inno Setup script of the JobTracker installer (JobTracker-Setup-<version>-<arch>.exe).
; Built by scripts\installer.ps1, which passes /DSourceDir, /DAppVersion, /DArch and /DOutputDir.
;
; Per user, no administrator rights: the program goes to %LOCALAPPDATA%\Programs\JobTracker. The data folder
; (%LOCALAPPDATA%\JobTracker) is not part of the installation: an update or an uninstall leaves it alone.

#ifndef SourceDir
  #error Pass /DSourceDir=<folder with JobTracker.exe> (scripts\installer.ps1 does)
#endif
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

[Setup]
; Identifies the installation for updates and uninstall: never change it.
AppId={{6F0B4D0A-7C1E-4B2F-9D53-2A8E5C1F4B7E}
AppName=JobTracker
AppVersion={#AppVersion}
AppVerName=JobTracker {#AppVersion}
AppPublisher=JobTracker
VersionInfoVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\JobTracker
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
MinVersion=10.0.19041
OutputDir={#OutputDir}
OutputBaseFilename=JobTracker-Setup-{#AppVersion}-{#Arch}
SetupIconFile=..\JobTracker.App\Assets\AppIcon.ico
UninstallDisplayIcon={app}\JobTracker.exe
UninstallDisplayName=JobTracker
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; An update closes the running app (and its local server) before replacing files.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\JobTracker"; Filename: "{app}\JobTracker.exe"
Name: "{autodesktop}\JobTracker"; Filename: "{app}\JobTracker.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\JobTracker.exe"; Description: "{cm:LaunchProgram,JobTracker}"; Flags: nowait postinstall skipifsilent
