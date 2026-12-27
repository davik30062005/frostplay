; Bộ cài FrostPlay. Build: ISCC.exe installer\setup.iss (sau khi cargo build --release)
#ifndef Bin
  #define Bin "..\target\release"
#endif
#ifndef Out
  #define Out "..\dist"
#endif
#ifndef Script
  #define Script "..\install.ps1"
#endif
#define Ver ReadIni(SourcePath + "..\Cargo.toml", "package", "version")

[Setup]
#ifdef Test
AppId=FrostPlaySetupTest
AppName=FrostPlay Setup Test
PrivilegesRequired=lowest
#else
AppId={{0B0B5B0E-6B0B-4B53-9C1C-6B2C5D7F3A91}
AppName=FrostPlay
PrivilegesRequired=admin
#endif
AppVersion={#Ver}
AppVerName=FrostPlay {#Ver}
AppPublisher=davik30062005
AppPublisherURL=https://github.com/davik30062005/frostplay
VersionInfoVersion={#Ver}
; Chạy với quyền quản trị nên phải nằm ở nơi chỉ quản trị viên sửa được: không cho chọn thư mục khác
DefaultDirName={autopf}\FrostPlay
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
UninstallDisplayIcon={app}\frostplayd.exe
; install.ps1 -Stop đã dừng FrostPlay đúng cách (rã đông trước), không để Windows tự đóng
CloseApplications=no
OutputDir={#Out}
OutputBaseFilename=FrostPlay-Setup-{#Ver}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ShowLanguageDialog=no

[Languages]
Name: "vi"; MessagesFile: "compiler:Default.isl,vi.isl"

[Files]
Source: "{#Bin}\frostplay.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\frostplayd.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Script}"; DestDir: "{app}"; DestName: "install.ps1"; Flags: ignoreversion
; Cập nhật thì giữ cấu hình đã sửa
Source: "..\frostplay.toml"; DestDir: "{app}"; Flags: onlyifdoesntexist uninsneveruninstall

#ifndef Test
[Icons]
Name: "{autoprograms}\Cấu hình FrostPlay"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File ""{app}\install.ps1"" -Config"; IconFilename: "{sys}\notepad.exe"; Comment: "Chọn app vẫn chạy khi chơi game"
#endif

[Run]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File ""{app}\install.ps1"" -Config"; Description: "Mở cấu hình để chọn app vẫn chạy khi chơi game"; Flags: postinstall nowait skipifsilent runascurrentuser runhidden

[UninstallDelete]
Type: files; Name: "{app}\frostplay.log"
Type: files; Name: "{app}\frostplay.log.old"
Type: files; Name: "{app}\daemon.lock"
Type: files; Name: "{app}\frozen.lock"

[Code]
var
  Stopped: Boolean;

function Script(Path, Mode: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -ExecutionPolicy Bypass -File "' + ExpandConstant(Path) + '" ' + Mode + ' -Dest "' + ExpandConstant('{app}') + '"',
    '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
  Log('install.ps1 ' + Mode + ': exit ' + IntToStr(Code));
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  ExtractTemporaryFile('install.ps1');
  Stopped := True;
  if not Script('{tmp}\install.ps1', '-Stop') then
    Result := 'Không dừng được bản FrostPlay đang chạy. Hãy khởi động lại máy rồi cài lại.';
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step = ssPostInstall then
  begin
    Stopped := False;
    if not Script('{app}\install.ps1', '-Register') then
      SuppressibleMsgBox('Đã chép file nhưng chưa bật được FrostPlay chạy cùng Windows. Hãy chạy lại bộ cài.', mbError, MB_OK, IDOK);
  end;
end;

// Cài dở dang trên máy đã có FrostPlay: bật lại bản cũ
procedure DeinitializeSetup;
begin
  if Stopped and FileExists(ExpandConstant('{app}\frostplayd.exe')) then
    Script('{tmp}\install.ps1', '-Register');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
    Script('{app}\install.ps1', '-Stop');
  if (Step = usPostUninstall) and FileExists(ExpandConstant('{app}\frostplay.toml')) and not UninstallSilent then
    if MsgBox('Xoá luôn file cấu hình frostplay.toml?' + #13#10#13#10 + 'Chọn "Không" để giữ lại cho lần cài sau.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DeleteFile(ExpandConstant('{app}\frostplay.toml'));
      RemoveDir(ExpandConstant('{app}'));
    end;
end;
