; Optional Inno Setup 6 script for SketchForge Studio
[Setup]
AppId={{7E8A5E4B-9C41-4A1D-8B65-3F1D6F2C9A10}
AppName=SketchForge Studio
AppVersion=1.0.0
AppPublisher=SketchForge Studio
DefaultDirName={autopf}\SketchForge Studio
DefaultGroupName=SketchForge Studio
SetupIconFile=..\assets\sketchforge.ico
UninstallDisplayIcon={app}\SketchForgeStudio.exe
Compression=lzma2
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=SketchForgeStudio-1.0.0-InnoSetup

[Files]
Source: "..\target\release\sketchforge_native.exe"; DestDir: "{app}"; DestName: "SketchForgeStudio.exe"; Flags: ignoreversion
Source: "..\assets\sketchforge.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\plugins\*"; DestDir: "{app}\plugins"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\SketchForge Studio"; Filename: "{app}\SketchForgeStudio.exe"; IconFilename: "{app}\sketchforge.ico"
Name: "{autodesktop}\SketchForge Studio"; Filename: "{app}\SketchForgeStudio.exe"; IconFilename: "{app}\sketchforge.ico"

[Run]
Filename: "{app}\SketchForgeStudio.exe"; Description: "Launch SketchForge Studio"; Flags: nowait postinstall skipifsilent
