; The installer of DeskLink for Windows (Inno Setup 7; windows/package.ps1 runs it).
; For one person and without an administrator, so updates ask nothing. Only the firewall needs one, once: see AfterFiles.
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
; The running app is asked to end (PrepareToInstall); this is for one that does not. The terminals' helper is not asked:
; shared terminals go on through an update.
CloseApplications=force
CloseApplicationsFilter=DeskLink.exe
RestartApplications=no
Compression=lzma2/max
SolidCompression=yes
OutputDir={#Out}
OutputBaseFilename=DeskLink-setup-{#Arch}

[Messages]
SetupWindowTitle=%1
SetupAppTitle=DeskLink
StatusExtractFiles=Putting everything in place…
StatusCreateIcons=Adding DeskLink to the Start menu…
FinishedHeadingLabel=DeskLink is ready.
ButtonFinish=&Done

[InstallDelete]
; Parts of an older GStreamer would be loaded beside the new ones.
Type: filesandordirs; Name: "{app}\gstreamer"
Type: filesandordirs; Name: "{app}\gio"
Type: files; Name: "{app}\*.old"

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs; BeforeInstall: MakeRoom

[Icons]
; Under the name the program gives itself (Program.cs): Windows' media controls and notifications take name and icon from here.
Name: "{autoprograms}\DeskLink"; Filename: "{app}\DeskLink.exe"; WorkingDir: "{app}"; AppUserModelID: "DeskLink.DeskLink"; Comment: "Your phone and this computer, together"

[Run]
Filename: "{app}\DeskLink.exe"; Description: "Open DeskLink"; Flags: nowait postinstall skipifsilent
; An update that ran by itself: DeskLink is back by the clock, with no window.
Filename: "{app}\DeskLink.exe"; Parameters: "--background"; Flags: nowait skipifnotsilent; Check: not WasAsked
Filename: "{app}\DeskLink.exe"; Flags: nowait skipifnotsilent; Check: WasAsked

[UninstallRun]
Filename: "{app}\desklink-terminal.exe"; Parameters: "--leave"; Flags: runhidden waituntilterminated; RunOnceId: "Leave"
Filename: "{app}\DeskLink.exe"; Parameters: "--uninstall"; Flags: runhidden waituntilterminated; RunOnceId: "Notifications"

[UninstallDelete]
Type: files; Name: "{app}\*.old"
Type: dirifempty; Name: "{app}"

[Code]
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

{ A DeskLink that runs is asked to end as Windows would ask it, and given time to put everything back. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Tray, Tries: Integer;
begin
  Result := '';
  Tray := FindWindowByClassName('DeskLink.Tray');
  if Tray = 0 then Exit;
  WizardForm.PreparingLabel.SetBounds(0, ScaleY(10), ScaleX(310), ScaleY(60));
  WizardForm.PreparingLabel.Font.Size := 11;
  WizardForm.PreparingLabel.Caption := 'Closing the DeskLink that is open…';
  WizardForm.PreparingLabel.Visible := True;
  WizardForm.Update;
  PostMessage(Tray, $16, 1, 1);
  while (FindWindowByClassName('DeskLink.Tray') <> 0) and (Tries < 100) do begin
    Sleep(100);
    Tries := Tries + 1;
  end;
  { Its files are free a moment after its window is gone. }
  Sleep(500);
end;

{ A program in use cannot be replaced, but it can be renamed: whoever uses it goes on with the old one. }
procedure MakeRoom;
var
  Name: String;
begin
  Name := ExpandConstant(CurrentFileName);
  if FileExists(Name) and not DeleteFile(Name) then
    RenameFile(Name, Name + '.' + IntToStr(Random(1000000)) + '.old');
end;

{ The last steps are engine/src/os/windows/setup.rs. Windows asks about the firewall there, unless the devices are let in already. }
procedure CurStepChanged(Step: TSetupStep);
var
  Ended: Integer;
begin
  if Step = ssPostInstall then begin
    WizardForm.StatusLabel.Caption := 'Getting everything ready…';
    Exec(ExpandConstant('{app}\desklink-terminal.exe'), '--installed', '', SW_HIDE, ewWaitUntilTerminated, Ended);
  end;
end;

{ The person's own things stay unless they say otherwise: DeskLink installed again finds the devices still paired. }
procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if (Step = usPostUninstall) and not UninstallSilent then
    if MsgBox('Delete your DeskLink data too?' + #13#10#13#10 + 'Your notes, paired devices, contacts and settings on this computer would be gone for good. Files you received stay.',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{userappdata}\desklink'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\DeskLink'), True, True, True);
    end;
end;
