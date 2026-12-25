; KRB DOWNLOADER Rust 2.x — per-user Windows installer.
; User download history and preferences are intentionally preserved on uninstall.

#define AppName "KRB DOWNLOADER"
#define AppVersion "2.0.0-alpha.1"
#define AppPublisher "Khemraj Bhattarai"
#define AppExeName "krb-downloader.exe"

[Setup]
AppId={{E1D4D7C8-7A8B-4C13-9C24-3B7E9A2F6D51}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={localappdata}\Programs\KRB DOWNLOADER
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=KRB-DOWNLOADER-Setup-{#AppVersion}-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\{#AppExeName}
CloseApplications=yes
RestartApplications=no
VersionInfoVersion=2.0.0.0
VersionInfoCompany={#AppPublisher}
VersionInfoDescription=KRB DOWNLOADER Rust edition

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Dirs]
Name: "{userappdata}\KRB DOWNLOADER"

[Files]
Source: "..\..\rust\target\x86_64-pc-windows-msvc\release\krb-downloader.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\rust\README.md"; DestDir: "{app}"; DestName: "README-Rust.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Parameters: "--gui"; WorkingDir: "{userappdata}\KRB DOWNLOADER"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Parameters: "--gui"; WorkingDir: "{userappdata}\KRB DOWNLOADER"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Run]
Filename: "{app}\{#AppExeName}"; Parameters: "--gui"; WorkingDir: "{userappdata}\KRB DOWNLOADER"; Description: "Launch KRB DOWNLOADER"; Flags: postinstall nowait skipifsilent

[UninstallDelete]
; Deliberately do not delete {userappdata}\KRB DOWNLOADER: it contains user history and preferences.
