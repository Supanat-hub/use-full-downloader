; installer/setup.iss — Inno Setup 6 script
; สร้าง Windows Installer สำหรับ use-full-downloader
;
; วิธีใช้:
;   1. ติดตั้ง Inno Setup 6: https://jrsoftware.org/isdl.php
;   2. รัน build.py ก่อนเพื่อให้ PyInstaller สร้าง dist/ ก่อน
;   3. รัน: python build.py   (Inno Setup จะรันอัตโนมัติ)
;      หรือ: ISCC installer\setup.iss

#define AppName      "use-full-downloader"
#define AppVersion   "2.0.0"
#define AppPublisher "use-full-downloader"
#define AppURL       "https://github.com/Supanat-hub/use-full-downloader"
#define AppExeName   "use-full-downloader.exe"
#define SourceDir    "..\dist\use-full-downloader"

[Setup]
; App info
AppId={{A1B2C3D4-E5F6-7890-ABCD-EF1234567890}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}
AppUpdatesURL={#AppURL}

; Install location
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
AllowNoIcons=yes

; Output
OutputDir=Output
OutputBaseFilename=use-full-downloader-v{#AppVersion}-setup
SetupIconFile=..\assets\icon.ico

; Compression
Compression=lzma2/ultra64
SolidCompression=yes
LZMANumBlockThreads=4

; Appearance
WizardStyle=modern
WizardResizable=yes

; Privileges (ติดตั้งแบบ per-user ไม่ต้อง admin)
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog

; ต้องการ Windows 10+
MinVersion=10.0

[Languages]
Name: "thai";    MessagesFile: "compiler:Languages\Thai.isl";    Check: ThaiAvail
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; รวมทุกไฟล์จาก PyInstaller output
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
; Start Menu
Name: "{group}\{#AppName}";        Filename: "{app}\{#AppExeName}"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
; Desktop (ถ้าผู้ใช้เลือก)
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
; เปิดแอพหลัง install เสร็จ (optional)
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; ลบ Downloads temp ที่แอพสร้าง (ถ้า user ติดตั้งใน {app})
Type: filesandordirs; Name: "{app}\__pycache__"

[Code]
// ตรวจ Thai.isl มีหรือไม่
function ThaiAvail: Boolean;
var
  Path: String;
begin
  Path := ExpandConstant('{compiler:Languages\Thai.isl}');
  Result := FileExists(Path);
end;

// แสดง changelog หลัง install
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssDone then begin
    MsgBox(
      'ติดตั้ง use-full-downloader v{#AppVersion} เสร็จสมบูรณ์!' + #13#10 + #13#10 +
      '✅ รองรับ YouTube, TikTok, Twitter, Instagram และอีกกว่า 1,000 แพลตฟอร์ม' + #13#10 +
      '✅ มี ffmpeg ในตัว — โหลดได้ทุก format ทันที' + #13#10 + #13#10 +
      'ขอบคุณที่ใช้งาน!',
      mbInformation, MB_OK
    );
  end;
end;

