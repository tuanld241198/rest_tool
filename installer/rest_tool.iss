; Bản cài Windows của rest_tool (Inno Setup 6). Không chạy trực tiếp: dùng scripts/release.ps1,
; script truyền vào AppVersion, SourceDir (chứa rest-tool.exe, rt.exe) và OutputDir.
;
; Cài theo người dùng (không cần quyền admin), người dùng có thể chọn cài cho mọi người.
; Gỡ cài đặt chỉ xoá file đã cài, KHÔNG xoá collection/cài đặt của người dùng.

#ifndef AppVersion
  #error "Thiếu /DAppVersion=X.Y.Z (chạy qua scripts/release.ps1)"
#endif
#ifndef SourceDir
  #error "Thiếu /DSourceDir=<thư mục chứa exe>"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

[Setup]
; AppId cố định: đổi giá trị này thì bản mới không nâng cấp được bản cũ.
AppId={{8C3E2A51-6F4B-4D7A-9B12-3E5F7A9C1D40}
AppName=rest_tool
AppVersion={#AppVersion}
AppVerName=rest_tool {#AppVersion}
AppPublisher=tuanld241198
AppPublisherURL=https://github.com/tuanld241198/rest_tool
DefaultDirName={autopf}\rest_tool
DefaultGroupName=rest_tool
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=rest-tool-{#AppVersion}-setup
UninstallDisplayIcon={app}\rest-tool.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\rest-tool.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\rt.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\rest_tool"; Filename: "{app}\rest-tool.exe"
Name: "{autodesktop}\rest_tool"; Filename: "{app}\rest-tool.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\rest-tool.exe"; Description: "{cm:LaunchProgram,rest_tool}"; Flags: nowait postinstall skipifsilent
