#define AppName "KRB DOWNLOADER"
#ifndef AppVersion
  #define AppVersion "2.0.0-alpha.1"
#endif

[Setup]
AppId={{7D1B60A1-2F4E-4B36-9D5A-8C1F9F2D6B31}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher="Khemraj Bhattarai"
DefaultDirName={localappdata}\Programs\KRB DOWNLOADER
DefaultGroupName=KRB DOWNLOADER
UninstallDisplayIcon={app}\krb-downloader.exe
OutputDir=..\dist
OutputBaseFilename=KRB-DOWNLOADER-Setup-{#AppVersion}-x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
SetupLogging=yes
CloseApplications=yes
RestartApplications=no
VersionInfoVersion=2.0.0.0
VersionInfoProductName={#AppName}
VersionInfoCompany=Khemraj Bhattarai
LicenseFile=..\..\LICENSE

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\krb-downloader.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\\tools\\ffmpeg\\bin\\*"; DestDir: "{app}\\tools\\ffmpeg\\bin"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\\tools\\ffmpeg\\LICENSE.txt"; DestDir: "{app}\\tools\\ffmpeg"; Flags: ignoreversion
Source: "..\\tools\\ffmpeg\\doc\\*"; DestDir: "{app}\\tools\\ffmpeg\\doc"; Flags: ignoreversion recursesubdirs createallsubdirs
#if FileExists("..\tools\ffmpeg\LICENSE.txt")
Source: "..\tools\ffmpeg\LICENSE.txt"; DestDir: "{app}\tools\ffmpeg"; Flags: ignoreversion
#endif
#endif

[Icons]
Name: "{group}\KRB DOWNLOADER"; Filename: "{app}\krb-downloader.exe"; Parameters: "--gui"
Name: "{autodesktop}\KRB DOWNLOADER"; Filename: "{app}\krb-downloader.exe"; Parameters: "--gui"; Tasks: desktopicon

[Run]
Filename: "{app}\krb-downloader.exe"; Parameters: "--gui"; Description: "Launch KRB DOWNLOADER"; Flags: postinstall nowait skipifsilent
