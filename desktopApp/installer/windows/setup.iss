; The Windows Setup wizard. Built by scripts/windows-installer.ts, which passes
; AppVersion, FileVersion and AppSource (the unpacked app).
;
; It installs for the current user, so only the USB driver needs administrator
; approval. Declining that still leaves a working app that can be set up later.

#ifndef AppVersion
  #error Run "bun run build:installer" instead of compiling this directly.
#endif

#define AppName "ScreenMirror"
#define SetupTool "{app}\Resources\app\bin\mirror-usb-setup.exe"

[Setup]
; Never change AppId: it is how an update finds the installed copy.
AppId={{6C0B9E0B-5B0E-4C7E-9A53-2F6B7D1C4E18}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
VersionInfoVersion={#FileVersion}
AppPublisher=ScreenMirror
DefaultDirName={autopf}\{#AppName}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
DisableWelcomePage=no
DisableProgramGroupPage=yes
DisableDirPage=no
LicenseFile=..\..\..\LICENSE
WizardStyle=modern
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\icon.ico
UninstallDisplayName={#AppName}
OutputBaseFilename=ScreenMirror-Setup-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes

[Tasks]
Name: desktopicon; Description: "Create a &desktop shortcut"

[InstallDelete]
; Files are named by content hash, so an update would leave the old ones behind.
Type: filesandordirs; Name: "{app}\Resources\app"

[Files]
Source: "{#AppSource}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion
; Electrobun 1.15.1 cannot put an icon in launcher.exe: it looks for the tool
; that does so on its own build machine's D: drive. The shortcuts carry it.
Source: "..\..\assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\bin\launcher.exe"; WorkingDir: "{app}\bin"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\bin\launcher.exe"; WorkingDir: "{app}\bin"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\bin\launcher.exe"; WorkingDir: "{app}\bin"; Description: "Start {#AppName}"; Flags: nowait postinstall skipifsilent

[Messages]
WelcomeLabel2=This will install [name/ver] on your computer.%n%nHave your Android phone and its USB cable ready: one of the steps connects them.
FinishedLabel=Setup has finished installing [name].%n%nInstall the ScreenMirror app on your phone too, from the same release, then connect the cable and start mirroring.

[Code]
const
  { mirror-usb-setup's exit codes: SetupResult in platform/wdi.rs, where a test
    compares the two. }
  RESULT_READY = 0;
  RESULT_NO_PHONE = 10;
  RESULT_REPLUG = 11;
  RESULT_TOOL_MISSING = 13;
  RESULT_DECLINED = 1223;

  POLL_MS = 1500;

var
  PhonePage: TWizardPage;
  PhoneStatus, PhoneResult: TNewStaticText;
  SetUpButton: TNewButton;
  Timer: LongWord;
  { The last answer from "mirror-usb-setup status". }
  Phone, Ready, Adb, TakesFiles: Boolean;

function SetTimer(Wnd: HWND; Id, Elapse: LongWord; Func: NativeInt): LongWord;
  external 'SetTimer@user32.dll stdcall';
function KillTimer(Wnd: HWND; Id: LongWord): Boolean;
  external 'KillTimer@user32.dll stdcall';

function ToolPath: String;
begin
  Result := ExpandConstant('{#SetupTool}');
end;

function StatusFile: String;
begin
  Result := ExpandConstant('{tmp}\usb.ini');
end;

procedure ShowStatus;
begin
  if not Phone then
    PhoneStatus.Caption := 'Waiting for your phone...'
  else if Ready then
    PhoneStatus.Caption := 'Your phone is connected and ready.'
  else
    PhoneStatus.Caption := 'Phone found. Choose "Set up USB driver".';

  if Adb then
    PhoneStatus.Caption := PhoneStatus.Caption + #13#10 +
      'USB debugging is on. If mirroring does not connect later, turn it off in Developer options.';

  SetUpButton.Enabled := Phone and not Ready;
end;

{ Reads what the previous check wrote and starts the next one. The check takes
  most of a second, so waiting for it here would freeze the wizard. }
procedure Poll;
var
  Code: Integer;
begin
  if FileExists(StatusFile) then
  begin
    Phone := GetIniBool('usb', 'phone', False, StatusFile);
    Ready := GetIniBool('usb', 'ready', False, StatusFile);
    Adb := GetIniBool('usb', 'adb', False, StatusFile);
    TakesFiles := GetIniBool('usb', 'files', False, StatusFile);
    ShowStatus;
  end;
  Exec(ToolPath, 'status --out "' + StatusFile + '"', '', SW_HIDE, ewNoWait, Code);
end;

procedure OnTimer(Wnd: HWND; Msg: LongWord; Id: NativeInt; Time: LongWord);
begin
  Poll;
end;

procedure StopPolling;
begin
  if Timer <> 0 then
    KillTimer(0, Timer);
  Timer := 0;
end;

procedure StartPolling;
begin
  StopPolling;
  Poll;
  Timer := SetTimer(0, 0, POLL_MS, CreateCallback(@OnTimer));
end;

function ResultText(Code: Integer): String;
begin
  case Code of
    RESULT_READY:
      Result := 'Done. The USB driver is installed and your phone opened with it.';
    RESULT_NO_PHONE:
      Result := 'The phone was disconnected before its driver was installed. Connect it and try again.';
    RESULT_REPLUG:
      Result := 'The driver is installed. Unplug the phone, connect it again, and wait for "ready" above.';
    RESULT_TOOL_MISSING:
      Result := 'A driver file is missing. Your antivirus may have removed it; run Setup again.';
    RESULT_DECLINED:
      Result := 'Windows asked for permission and it was declined, so nothing was changed. You can try again.';
  else
    Result := 'Windows did not accept the driver. Try another USB port. Details: ' +
      ExpandConstant('{%TEMP}\mirror-usb-setup.log');
  end;
end;

procedure SetUpDriver(Sender: TObject);
var
  Code: Integer;
begin
  if TakesFiles and (MsgBox('On this phone, the driver replaces the one Windows uses to copy files.' + #13#10#13#10 +
      'Mirroring will work, but the phone''s storage will not appear in File Explorer on this PC until ' +
      'the driver is removed. Uninstalling {#AppName} offers to remove it.' + #13#10#13#10 +
      'Set it up anyway?', mbConfirmation, MB_YESNO) <> IDYES) then
    Exit;

  StopPolling;
  SetUpButton.Enabled := False;
  WizardForm.NextButton.Enabled := False;
  PhoneResult.Caption := 'Installing. Choose Yes when Windows asks. This can take a minute...';
  WizardForm.Refresh;
  try
    { On failure ShellExec returns Windows' error code, which for a dismissed
      prompt is RESULT_DECLINED. }
    ShellExec('runas', ToolPath, 'install --log "' + ExpandConstant('{%TEMP}\mirror-usb-setup.log') + '"',
      '', SW_HIDE, ewWaitUntilTerminated, Code);
    PhoneResult.Caption := ResultText(Code);
  finally
    WizardForm.NextButton.Enabled := True;
    DeleteFile(StatusFile);
    StartPolling;
  end;
end;

function AddText(Top: Integer; Caption: String; Lines: Integer): TNewStaticText;
begin
  Result := TNewStaticText.Create(PhonePage);
  Result.Parent := PhonePage.Surface;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.Top := Top;
  Result.Width := PhonePage.SurfaceWidth;
  Result.Height := ScaleY(15) * Lines;
  Result.Anchors := [akLeft, akTop, akRight];
  Result.Caption := Caption;
end;

procedure InitializeWizard;
var
  Steps: TNewStaticText;
begin
  { After the files are copied, because the driver tool is one of them. }
  PhonePage := CreateCustomPage(wpInstalling, 'Connect your phone',
    'Windows needs a USB driver for your phone. This is done once.');

  Steps := AddText(0,
    '1.  Connect your Android phone to this PC with a USB cable.' + #13#10 +
    '2.  Unlock the phone.' + #13#10 +
    '3.  Choose "Set up USB driver", then Yes when Windows asks.' + #13#10#13#10 +
    'No phone with you? Choose Next. You can do this later inside {#AppName}.', 6);

  PhoneStatus := AddText(Steps.Top + Steps.Height + ScaleY(8), '', 3);
  PhoneStatus.Font.Style := [fsBold];

  SetUpButton := TNewButton.Create(PhonePage);
  SetUpButton.Parent := PhonePage.Surface;
  SetUpButton.Top := PhoneStatus.Top + PhoneStatus.Height + ScaleY(8);
  SetUpButton.Width := ScaleX(160);
  SetUpButton.Height := WizardForm.NextButton.Height;
  SetUpButton.Caption := '&Set up USB driver';
  SetUpButton.OnClick := @SetUpDriver;

  PhoneResult := AddText(SetUpButton.Top + SetUpButton.Height + ScaleY(8), '', 4);
  ShowStatus;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = PhonePage.ID then
    StartPolling
  else
    StopPolling;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID = PhonePage.ID) and Phone and not Ready then
    Result := MsgBox('Your phone is connected but its driver is not set up, so mirroring will not work yet.' + #13#10#13#10 +
      'Continue without it?', mbConfirmation, MB_YESNO) = IDYES;
end;

procedure DeinitializeSetup;
begin
  StopPolling;
end;

function WebViewInstalled: Boolean;
var
  Version: String;
  Key: String;
begin
  Key := 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  Result := (RegQueryStringValue(HKLM32, 'SOFTWARE\' + Key, 'pv', Version) or
    RegQueryStringValue(HKCU, 'Software\' + Key, 'pv', Version)) and (Version <> '') and (Version <> '0.0.0.0');
end;

function InitializeSetup: Boolean;
begin
  Result := True;
  { Part of Windows 11, but some Windows 10 PCs lack it, and there the app
    would open an empty window. }
  if not WebViewInstalled then
    Result := SuppressibleMsgBox('{#AppName} needs the Microsoft Edge WebView2 Runtime, which this PC does not have.' + #13#10#13#10 +
      'Install it from Microsoft (search for "WebView2 Runtime"), then start {#AppName}.' + #13#10#13#10 +
      'Continue with Setup?', mbConfirmation, MB_YESNO, IDYES) = IDYES;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
begin
  if (CurUninstallStep = usUninstall) and FileExists(ToolPath) and
     (SuppressibleMsgBox('Also remove the USB drivers {#AppName} installed?' + #13#10#13#10 +
       'Windows will ask for permission.', mbConfirmation, MB_YESNO, IDNO) = IDYES) then
    if not ShellExec('runas', ToolPath, 'remove', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
      MsgBox('Some USB drivers were not removed. {#AppName} itself will still be uninstalled.', mbInformation, MB_OK);
end;
