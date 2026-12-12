; SPDX-License-Identifier: MIT
; Copyright (c) 2026 Khemraj Bhattarai
[Setup]
AppId={{7BDF27B0-9C7E-4D4A-9B8B-7A30A6F9C0C1}
AppName=KRB DOWNLOADER
AppVersion=0.1.0
AppPublisher=Khemraj Bhattarai
AppPublisherURL=https://github.com/khemraj73-coder/KRB-DOWNLOADER
DefaultDirName={autopf}\KRB DOWNLOADER
DefaultGroupName=KRB DOWNLOADER
OutputBaseFilename=KRB-DOWNLOADER-Setup
OutputDir=..\Output
ArchitecturesInstallIn64BitMode=x64
PrivilegesRequired=lowest
UninstallDisplayIcon={app}\KRB DOWNLOADER.exe
SetupLogging=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional icons:"; Flags: unchecked

[Files]
Source: "..\build\KRB-DOWNLOADER\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\KRB DOWNLOADER"; Filename: "{app}\KRB DOWNLOADER.exe"
Name: "{autodesktop}\KRB DOWNLOADER"; Filename: "{app}\KRB DOWNLOADER.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\KRB DOWNLOADER.exe"; Description: "Launch KRB DOWNLOADER"; Flags: postinstall nowait skipifsilent
