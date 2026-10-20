; Keystone Windows installer (Inno Setup 6).
; Built by .github/workflows/windows-build.yml from the packaged Keystone-windows folder:
;   iscc /DAppVersion=0.1.0 /DCommit=abc1234 /DSourceDir=<Keystone-windows> /DOutputDir=<out> keystone.iss
; Installs per user by default (no administrator rights needed); the user may choose "all users" instead.

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef Commit
  #define Commit "dev"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\Keystone-windows"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\installer-out"
#endif

[Setup]
AppId={{66945B1B-5FE3-41B6-96BE-5DC810D7013A}
AppName=Keystone
AppVersion={#AppVersion} (preview {#Commit})
AppVerName=Keystone {#AppVersion} preview
AppPublisher=Keystone
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\Keystone
DefaultGroupName=Keystone
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
UninstallDisplayIcon={app}\Keystone.exe
OutputDir={#OutputDir}
OutputBaseFilename=Keystone-Setup-{#AppVersion}-{#Commit}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"
Name: "assocksm"; Description: "Open .ksm model files with Keystone"; GroupDescription: "File types:"

[Files]
Source: "{#SourceDir}\Keystone.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\keystone-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.txt"; DestDir: "{app}"; Flags: ignoreversion isreadme
; Example models go to Documents so they can be opened, changed and saved; never overwritten or removed.
Source: "{#SourceDir}\examples\*.ksm"; DestDir: "{userdocs}\Keystone\Examples"; Flags: onlyifdoesntexist uninsneveruninstall

[Icons]
Name: "{group}\Keystone"; Filename: "{app}\Keystone.exe"
Name: "{group}\Example models"; Filename: "{userdocs}\Keystone\Examples"
Name: "{group}\Read me"; Filename: "{app}\README.txt"
Name: "{group}\Uninstall Keystone"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Keystone"; Filename: "{app}\Keystone.exe"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\.ksm\OpenWithProgids"; ValueType: string; ValueName: "Keystone.Model"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocksm
Root: HKA; Subkey: "Software\Classes\Keystone.Model"; ValueType: string; ValueName: ""; ValueData: "Keystone model"; Flags: uninsdeletekey; Tasks: assocksm
Root: HKA; Subkey: "Software\Classes\Keystone.Model\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\Keystone.exe,0"; Tasks: assocksm
Root: HKA; Subkey: "Software\Classes\Keystone.Model\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Keystone.exe"" ""%1"""; Tasks: assocksm

[Run]
Filename: "{app}\Keystone.exe"; Description: "Start Keystone now"; Flags: nowait postinstall skipifsilent
