#ifndef ReleaseVersion
  #define ReleaseVersion "0.1.0-alpha.1"
#endif
#ifndef ShortcutName
  #define ShortcutName "Sapphire Migration Tool"
#endif
#ifndef PackageId
  #define PackageId "SapphireMigrationTool"
#endif

[Setup]
AppId={#PackageId}
AppName=Sapphire Migration Tool (Experimental Preview)
AppVersion={#ReleaseVersion}
AppVerName=Sapphire Migration Tool {#ReleaseVersion}
AppPublisher=Sapphire contributors
AppPublisherURL=https://github.com/suzu-titor/sapphire-migration-tool
AppSupportURL=https://github.com/suzu-titor/sapphire-migration-tool/issues
DefaultDirName={localappdata}\Programs\Sapphire Migration Tool
DefaultGroupName={#ShortcutName}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=Sapphire-{#ReleaseVersion}-windows-x64-setup
SetupIconFile=..\assets\sapphire.ico
UninstallDisplayIcon={app}\sapphire.exe
LicenseFile=..\LICENSE
InfoBeforeFile=preview.txt
VersionInfoVersion=0.1.0.0
VersionInfoDescription=Sapphire Migration Tool Experimental Preview Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
CloseApplications=no
RestartApplications=no
Uninstallable=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\package\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Sapphire Migration Tool"; Filename: "{app}\sapphire.exe"; WorkingDir: "{app}"
Name: "{group}\Uninstall Sapphire Migration Tool"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#ShortcutName}"; Filename: "{app}\sapphire.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\sapphire.exe"; Description: "Launch Sapphire Migration Tool"; Flags: nowait postinstall skipifsilent
