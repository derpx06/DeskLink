; The installer of DeskLink for Windows (Inno Setup 7; windows/package.ps1 runs it).
; For one person and without an administrator, so updates ask nothing. Only the firewall needs one, once: see GetReady.
; Defines: Version, Arch (x64 or arm64), Stage (the app's folder, complete), Out.

#if Arch == "arm64"
  #define Runs "arm64"
#else
  ; Windows 11 on ARM runs it too.
  #define Runs "x64compatible"
#endif

[Setup]
AppId={{6C0F3487-7C7E-476C-9326-5DD1899D6910}
AppName=DeskLink
AppVersion={#Version}
AppVerName=DeskLink
AppPublisher=DeskLink
AppPublisherURL=https://desklink.derpx06.com
AppSupportURL=https://desklink.derpx06.com
VersionInfoVersion={#Version}
; Windows 10, version 1809.
MinVersion=10.0.17763
ArchitecturesAllowed={#Runs}
ArchitecturesInstallIn64BitMode={#Runs}
PrivilegesRequired=lowest
DefaultDirName={autopf}\DeskLink
UsePreviousAppDir=yes
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
WizardStyle=modern dynamic windows11 hidebevels
; installer-art.sh draws them; Lay puts the words where they are empty.
WizardBackImageFile=installer-light.png
WizardBackImageFileDynamicDark=installer-dark.png
WizardImageFile=
WizardSmallImageFile=
SetupIconFile=DeskLink\Assets\DeskLink.ico
UninstallDisplayIcon={app}\DeskLink.exe
UninstallDisplayName=DeskLink
; Tells Windows that icons changed: after an update the taskbar kept the old one.
ChangesAssociations=yes
; Not Windows' own way of closing programs: it gives up at once on one that is just ending, and the update with it. See
; PrepareToInstall and MakeRoom. The terminals' helper is left alone: shared terminals go on through an update.
CloseApplications=no
; An update that has begun goes to its end. One that fails is undone: see PutBack.
AllowCancelDuringInstall=no
; A second one would take the first one's unfinished work for a cut-off update.
SetupMutex=DeskLinkSetup
Compression=lzma2/max
SolidCompression=yes
OutputDir={#Out}
OutputBaseFilename=DeskLink-setup-{#Arch}

[Messages]
SetupWindowTitle=%1
SetupAppTitle=DeskLink
SetupAppRunningError=The setup of %1 is open already.%n%nLet it finish, then choose OK.
StatusExtractFiles=Putting everything in place…
StatusCreateIcons=Adding DeskLink to the Start menu…
FinishedHeadingLabel=DeskLink is ready.
ButtonFinish=&Done
UninstallAppFullTitle=Remove DeskLink
UninstallAppTitle=Remove DeskLink
ConfirmUninstall=Remove DeskLink from this computer?%n%nShared terminals that are open end with it.
WizardUninstalling=Removing DeskLink
StatusUninstalling=Removing DeskLink…
UninstalledAll=DeskLink is removed.

[InstallDelete]
; Old files that were still in use when the last update ended.
Type: files; Name: "{app}\*.old"

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs; BeforeInstall: MakeRoom

[Icons]
; Under the name the program gives itself (Program.cs): Windows' media controls and notifications take name and icon from here.
Name: "{autoprograms}\DeskLink"; Filename: "{app}\DeskLink.exe"; WorkingDir: "{app}"; AppUserModelID: "DeskLink.DeskLink"; Comment: "Your phone and this computer, together"
; Once: an update does not bring back one that was deleted.
Name: "{autodesktop}\DeskLink"; Filename: "{app}\DeskLink.exe"; WorkingDir: "{app}"; AppUserModelID: "DeskLink.DeskLink"; Comment: "Your phone and this computer, together"; Check: IsNew

[Registry]
; DeskLink can be chosen for telephone links ("Pick an app"); it is nobody's choice until they make it.
Root: HKCU; Subkey: "Software\Classes\DeskLink.tel"; ValueType: string; ValueData: "URL:Telephone number"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\DeskLink.tel"; ValueName: "URL Protocol"; ValueType: string; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\DeskLink.tel\DefaultIcon"; ValueType: string; ValueData: "{app}\DeskLink.exe,0"
Root: HKCU; Subkey: "Software\Classes\DeskLink.tel\shell\open\command"; ValueType: string; ValueData: """{app}\DeskLink.exe"" --open ""%1"""
; Before what is in it: uninstalling goes from the last line to the first.
Root: HKCU; Subkey: "Software\DeskLink"; Flags: uninsdeletekeyifempty
; A "No" to the firewall question, kept so that an update does not ask again (engine/src/os/windows/firewall.rs).
Root: HKCU; Subkey: "Software\DeskLink"; ValueName: "FirewallRefused"; ValueType: none; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\DeskLink\Capabilities"; ValueName: "ApplicationName"; ValueType: string; ValueData: "DeskLink"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\DeskLink\Capabilities"; ValueName: "ApplicationDescription"; ValueType: string; ValueData: "Calls from your phone, started here"
Root: HKCU; Subkey: "Software\DeskLink\Capabilities\UrlAssociations"; ValueName: "tel"; ValueType: string; ValueData: "DeskLink.tel"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueName: "DeskLink"; ValueType: string; ValueData: "Software\DeskLink\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\DeskLink.exe"; Description: "Open DeskLink"; Flags: nowait postinstall skipifsilent
; An update that ran by itself: DeskLink is back by the clock, with no window.
Filename: "{app}\DeskLink.exe"; Parameters: "--background"; Flags: nowait skipifnotsilent; Check: not WasAsked; BeforeInstall: GetReady
Filename: "{app}\DeskLink.exe"; Flags: nowait skipifnotsilent; Check: WasAsked; BeforeInstall: GetReady

[Code]
var
  { Set when the files begin to be replaced: the app's folder, and the one in it where the version that was here waits. }
  App, Before: String;
  WasOpen, WasThere, Finished: Boolean;

function GetWindowThreadProcessId(Wnd: HWND; var Id: DWORD): DWORD; external 'GetWindowThreadProcessId@user32.dll stdcall';
function OpenProcess(Access: DWORD; Inherit: BOOL; Id: DWORD): THandle; external 'OpenProcess@kernel32.dll stdcall';
function WaitForSingleObject(What: THandle; Time: DWORD): DWORD; external 'WaitForSingleObject@kernel32.dll stdcall';
function TerminateProcess(Process: THandle; Code: UINT): BOOL; external 'TerminateProcess@kernel32.dll stdcall';
function CloseHandle(What: THandle): BOOL; external 'CloseHandle@kernel32.dll stdcall';

function IsNew: Boolean;
begin
  Result := not WasThere;
end;

{ `/OPEN` with a silent start: a person asked for it (install.ps1), so the window opens at the end. }
function WasAsked: Boolean;
var
  At: Integer;
begin
  Result := False;
  for At := 1 to ParamCount do
    if CompareText(ParamStr(At), '/OPEN') = 0 then Result := True;
end;

{ The words and buttons go left, beside the picture. }
procedure Lay;
var
  Wide: Integer;
begin
  Wide := ScaleX(310);
  with WizardForm do begin
    ClientWidth := ScaleX(640);
    ClientHeight := ScaleY(400);
    OuterNotebook.SetBounds(0, ScaleY(110), ScaleX(368), ScaleY(214));
    MainPanel.Visible := False;
    InnerNotebook.SetBounds(ScaleX(40), 0, Wide, ScaleY(214));
    ReadyLabel.SetBounds(0, ScaleY(10), Wide, ScaleY(120));
    ReadyLabel.Font.Size := 11;
    ReadyMemo.Visible := False;
    StatusLabel.SetBounds(0, ScaleY(10), Wide, ScaleY(44));
    StatusLabel.Font.Size := 11;
    { File names rushing past tell nobody anything. }
    FilenameLabel.Visible := False;
    ProgressGauge.SetBounds(0, ScaleY(60), Wide, ScaleY(6));
    WizardBitmapImage2.Visible := False;
    FinishedHeadingLabel.SetBounds(ScaleX(40), ScaleY(8), Wide, ScaleY(32));
    FinishedLabel.SetBounds(ScaleX(40), ScaleY(48), Wide, ScaleY(76));
    FinishedLabel.Font.Size := 11;
    RunList.SetBounds(ScaleX(36), ScaleY(134), Wide, ScaleY(40));
    NextButton.SetBounds(ScaleX(40), ScaleY(336), ScaleX(120), ScaleY(34));
    CancelButton.SetBounds(ScaleX(170), ScaleY(336), ScaleX(100), ScaleY(34));
    NextButton.Anchors := [akLeft, akTop];
    CancelButton.Anchors := [akLeft, akTop];
  end;
end;

procedure InitializeWizard;
begin
  Lay;
end;

procedure CurPageChanged(Page: Integer);
begin
  case Page of
    wpReady: begin
      WizardForm.ReadyLabel.Caption := 'Your phone and this computer, together: files, notifications, screen, sound and copies.' + #13#10#13#10
        + 'Windows may ask once to let your devices through its firewall.';
      { Setup had fitted it to its own, shorter words. }
      WizardForm.ReadyLabel.Height := ScaleY(150);
    end;
    wpFinished: begin
      WizardForm.FinishedLabel.Caption := 'Open it, then scan the code with DeskLink on your phone. Afterwards it stays by the clock.';
      WizardForm.FinishedLabel.Height := ScaleY(76);
    end;
  end;
end;

{ A DeskLink that runs is asked to end (Shell/Tray.cs) and given time to put everything back. One that hangs is ended. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Tray: HWND;
  Id: DWORD;
  Process: THandle;
begin
  Result := '';
  { Asked now: Setup writes its uninstaller before everything else. }
  WasThere := FileExists(ExpandConstant('{app}\unins000.exe'));
  Tray := FindWindowByClassName('DeskLink.Tray');
  if (Tray = 0) or (GetWindowThreadProcessId(Tray, Id) = 0) then Exit;
  WasOpen := True;
  WizardForm.PreparingLabel.SetBounds(0, ScaleY(10), ScaleX(310), ScaleY(60));
  WizardForm.PreparingLabel.Font.Size := 11;
  WizardForm.PreparingLabel.Caption := 'Closing the DeskLink that is open…';
  WizardForm.PreparingLabel.Visible := True;
  WizardForm.Update;
  { SYNCHRONIZE and PROCESS_TERMINATE }
  Process := OpenProcess($100001, False, Id);
  { WM_ENDSESSION with ENDSESSION_CLOSEAPP }
  PostMessage(Tray, $16, 1, 1);
  if Process = 0 then Exit;
  if WaitForSingleObject(Process, 10000) <> 0 then begin
    TerminateProcess(Process, 1);
    WaitForSingleObject(Process, 2000);
  end;
  CloseHandle(Process);
end;

{ Deletes a file. A program in use cannot be deleted, but it can be renamed: whoever uses it goes on with it, and the next
  setup deletes it. }
procedure Discard(Name: String);
var
  Number: Integer;
begin
  if not FileExists(Name) or DeleteFile(Name) then Exit;
  Number := 1;
  while FileExists(App + '\' + ExtractFileName(Name) + '.' + IntToStr(Number) + '.old') do Number := Number + 1;
  RenameFile(Name, App + '\' + ExtractFileName(Name) + '.' + IntToStr(Number) + '.old');
end;

{ Setup writes a file under such a name first. One that was cut off, by the power for instance, leaves them for good. }
procedure ClearHalfWritten(Folder: String);
var
  Found: TFindRec;
begin
  DelTree(Folder + '\is-*.tmp', False, True, False);
  if not FindFirst(Folder + '\*', Found) then Exit;
  try
    repeat
      if (Found.Attributes and FILE_ATTRIBUTE_DIRECTORY <> 0) and (Found.Name <> '.') and (Found.Name <> '..') then
        ClearHalfWritten(Folder + '\' + Found.Name);
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;

{ Renames, so it works with a program in use and needs no room on the disk. }
function Move(Name, Target: String): Boolean;
var
  Tries: Integer;
begin
  ForceDirectories(ExtractFileDir(Target));
  Discard(Target);
  Result := False;
  { A virus scanner may hold a file for a moment. }
  for Tries := 1 to 20 do begin
    Result := RenameFile(Name, Target);
    if Result then Exit;
    Sleep(100);
  end;
end;

{ Every file in a folder and below goes to the same place in Target, or is discarded when that is ''. False: one stayed. }
function MoveAll(Folder, Target: String): Boolean;
var
  Found: TFindRec;
  Name, Place: String;
begin
  Result := True;
  if not FindFirst(Folder + '\*', Found) then Exit;
  try
    repeat
      Name := Folder + '\' + Found.Name;
      Place := '';
      if Target <> '' then Place := Target + '\' + Found.Name;
      if Found.Attributes and FILE_ATTRIBUTE_DIRECTORY <> 0 then begin
        if (Found.Name <> '.') and (Found.Name <> '..') then
          if not MoveAll(Name, Place) then Result := False;
      end else if Target = '' then
        Discard(Name)
      else if not Move(Name, Place) then
        Result := False;
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
  RemoveDir(Folder);
end;

{ The registry keys Setup deletes when it gives up after it has written them, also those that were there before it. }
function KeyOf(Number: Integer): String;
begin
  case Number of
    1: Result := 'HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6C0F3487-7C7E-476C-9326-5DD1899D6910}_is1';
    2: Result := 'HKCU\Software\Classes\DeskLink.tel';
    3: Result := 'HKCU\Software\DeskLink';
  end;
end;

{ What Setup changes itself, without MakeRoom: the uninstaller, the Start menu's entry and the registry. }
procedure KeepTheRest;
var
  Number, Ended: Integer;
begin
  if not FileExists(App + '\unins000.dat') then Exit;
  ForceDirectories(Before);
  CopyFile(App + '\unins000.dat', Before + '\unins000.dat', False);
  CopyFile(App + '\unins000.exe', Before + '\unins000.exe', False);
  CopyFile(ExpandConstant('{autoprograms}\DeskLink.lnk'), Before + '\DeskLink.lnk', False);
  for Number := 1 to 3 do
    Exec(ExpandConstant('{sys}\reg.exe'), 'export "' + KeyOf(Number) + '" "' + Before + '\' + IntToStr(Number) + '.reg" /y',
      '', SW_HIDE, ewWaitUntilTerminated, Ended);
end;

{ The version that was here is whole again. False: a part of it could not be put back, and waits for the next setup. }
function PutBack: Boolean;
var
  Number, Ended: Integer;
  Kept: String;
begin
  Result := True;
  if not DirExists(Before) then Exit;
  for Number := 1 to 3 do begin
    Kept := Before + '\' + IntToStr(Number) + '.reg';
    if FileExists(Kept) then begin
      Exec(ExpandConstant('{sys}\reg.exe'), 'import "' + Kept + '"', '', SW_HIDE, ewWaitUntilTerminated, Ended);
      DeleteFile(Kept);
      if Number = 3 then
        RegWriteStringValue(HKEY_CURRENT_USER, 'Software\RegisteredApplications', 'DeskLink', 'Software\DeskLink\Capabilities');
    end;
  end;
  Kept := Before + '\DeskLink.lnk';
  if FileExists(Kept) then begin
    CopyFile(Kept, ExpandConstant('{autoprograms}\DeskLink.lnk'), False);
    DeleteFile(Kept);
  end;
  Result := MoveAll(Before, App);
end;

{ The old file waits in Before until everything is in place. An error raised here would not stop Setup, so where a file
  cannot be moved a copy is kept: Setup then replaces the file itself, or says why it cannot. }
procedure MakeRoom;
var
  Name, Place: String;
begin
  Name := ExpandConstant(CurrentFilename);
  if not FileExists(Name) then Exit;
  Place := Before + Copy(Name, Length(App) + 1, Length(Name));
  if not Move(Name, Place) then CopyFile(Name, Place, False);
end;

{ Everything is in place: what was here before goes, and the last steps are done (engine/src/os/windows/setup.rs; Windows
  asks about the firewall there, unless the devices are let in already). A silent setup opens DeskLink before
  ssPostInstall, so it comes here first from [Run]. }
procedure GetReady;
var
  Ended: Integer;
begin
  if Finished then Exit;
  Finished := True;
  MoveAll(Before, '');
  WizardForm.StatusLabel.Caption := 'Getting everything ready…';
  Exec(ExpandConstant('{app}\desklink-terminal.exe'), '--installed', '', SW_HIDE, ewWaitUntilTerminated, Ended);
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Free: Boolean;
begin
  if Step = ssInstall then begin
    App := ExpandConstant('{app}');
    Before := App + '\before-update';
    { There is one already when an update was cut off, by the power for instance: first everything as it was. }
    ClearHalfWritten(App);
    Free := PutBack;
    if Free then begin
      KeepTheRest;
      { Parts of an older GStreamer would be loaded beside the new ones. }
      Free := MoveAll(App + '\gstreamer', Before + '\gstreamer');
      if Free then Free := MoveAll(App + '\gio', Before + '\gio');
    end;
    if not Free then begin
      SuppressibleMsgBox('Another program is using a part of DeskLink, so nothing was changed.' + #13#10#13#10
        + 'Restart the computer, then open this setup again.', mbError, MB_OK, IDOK);
      Abort;
    end;
  end;
  if Step = ssPostInstall then GetReady;
end;

{ Setup did not get to its end. It has deleted its new files by now, but knows nothing of the old ones. }
procedure DeinitializeSetup;
var
  Ended: Integer;
begin
  if (App = '') or Finished then Exit;
  if not PutBack then
    SuppressibleMsgBox('A part of DeskLink could not be put back, because another program is using it.' + #13#10#13#10
      + 'Restart the computer, then open this setup again. Your devices, notes and settings are safe.', mbError, MB_OK, IDOK);
  if WasOpen then Exec(App + '\DeskLink.exe', '--background', '', SW_SHOWNORMAL, ewNoWait, Ended);
end;

{ What DeskLink put into Windows goes, while it can still do that itself; then its files, once nobody uses them. }
procedure SayGoodbye;
var
  Ended, Tries: Integer;
  Helper, Old, Unfinished: String;
  Found: TFindRec;
begin
  Helper := ExpandConstant('{app}\desklink-terminal.exe');
  Old := ExpandConstant('{app}\*.old');
  { Of an update that was cut off. }
  Unfinished := ExpandConstant('{app}\before-update');
  ClearHalfWritten(ExpandConstant('{app}'));
  Exec(Helper, '--leave', '', SW_HIDE, ewWaitUntilTerminated, Ended);
  Exec(ExpandConstant('{app}\DeskLink.exe'), '--uninstall', '', SW_HIDE, ewWaitUntilTerminated, Ended);
  { The terminals' helper ends a moment after its last terminal. After an update it runs from a renamed file. }
  for Tries := 1 to 50 do begin
    DelTree(Old, False, True, False);
    DelTree(Unfinished, True, True, True);
    DeleteFile(Helper);
    if not FileExists(Helper) and not DirExists(Unfinished) and not FindFirst(Old, Found) then Break;
    FindClose(Found);
    Sleep(100);
  end;
end;

{ Only an administrator can take the rule for the devices (engine/src/os/windows/firewall.rs) out of the firewall. }
procedure CloseFirewall;
var
  Netsh: String;
  Ended: Integer;
begin
  Netsh := ExpandConstant('{sys}\netsh.exe');
  { Ours, or the one Windows makes when it asks by itself. It ends with 1 when there is no such rule. }
  if not (Exec(Netsh, 'advfirewall firewall show rule name="DeskLink"', '', SW_HIDE, ewWaitUntilTerminated, Ended) and (Ended = 0))
    and not (Exec(Netsh, 'advfirewall firewall show rule name="desklink.exe"', '', SW_HIDE, ewWaitUntilTerminated, Ended) and (Ended = 0)) then Exit;
  if MsgBox('Take DeskLink out of Windows'' firewall too?' + #13#10#13#10 + 'Windows asks you to confirm. Left there, it does nothing until DeskLink is installed again.',
    mbConfirmation, MB_YESNO) <> IDYES then Exit;
  if not ShellExec('runas', Netsh, 'advfirewall firewall delete rule name=all dir=in program="' + ExpandConstant('{app}\DeskLink.exe') + '"',
    '', SW_HIDE, ewWaitUntilTerminated, Ended) or (Ended <> 0) then
    MsgBox('DeskLink is still in the firewall''s list.' + #13#10#13#10 + 'To take it out: Windows Security, Firewall & network protection, Allow an app through firewall.',
      mbInformation, MB_OK);
end;

{ Full control lives outside this folder and belongs to the administrator: its helper takes itself away when asked
  (control/src/os/setup.rs). Asked while our copy of the program is still here. }
procedure EndFullControl;
var
  Helper: String;
  Ended: Integer;
begin
  if not RegKeyExists(HKLM64, 'SOFTWARE\DeskLink\Control') and not DirExists(ExpandConstant('{commonpf64}\DeskLink Control')) then Exit;
  Helper := ExpandConstant('{app}\desklink-control.exe');
  { A virus scanner may have taken ours: the one that is on can take itself away too. }
  if not FileExists(Helper) then Helper := ExpandConstant('{commonpf64}\DeskLink Control\desklink-control.exe');
  { Without either, Exec fails and the person is told. }
  if not Exec(Helper, 'off', '', SW_HIDE, ewWaitUntilTerminated, Ended) or (Ended <> 0) then
    SuppressibleMsgBox('The helper for full control could not be removed.' + #13#10#13#10 + 'It is still on. Install DeskLink again, turn full control off in the device''s settings, then remove DeskLink.',
      mbInformation, MB_OK, IDOK);
end;

{ The person's own things stay unless they say otherwise: DeskLink installed again finds the devices still paired. }
procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then begin
    SayGoodbye;
    EndFullControl;
  end;
  if (Step = usPostUninstall) and not UninstallSilent then begin
    CloseFirewall;
    if MsgBox('Delete your DeskLink data too?' + #13#10#13#10 + 'Your notes, paired devices, contacts and settings on this computer would be gone for good. Files you received stay.',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{userappdata}\desklink'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\DeskLink'), True, True, True);
    end;
  end;
end;
