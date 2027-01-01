; Setup for one user, without administrator rights. Build it with
; scripts\build-installer.ps1, which needs Inno Setup 6.7 or newer.

; The tests replace these, so that they never touch a real installation.
#ifndef AppId
  #define AppId "{{5B0E3C7A-6B1C-4E0B-9A57-3D1C2F8E4A60}"
#endif
#ifndef AppName
  #define AppName "Betterlink"
  ; Up to 0.10. An update stays in the folder of that version.
  #define OldName "Gatekeeper"
#endif
#ifndef OldName
  #define OldName AppName + "Old"
#endif
#ifndef CacheDir
  #define CacheDir "{localappdata}\app.gatekeeper.settings"
#endif
#ifndef SettingsMutex
  #define SettingsMutex "app.gatekeeper.settings-sim"
#endif
#define Built "..\target\release"
#define Daemon "gatekeeperd.exe"
#define AppVersion GetStringFileInfo(AddBackslash(SourcePath) + Built + "\" + Daemon, "ProductVersion")

[Setup]
AppId={#AppId}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=KNI9HTMAR3
AppComments=Link router for Windows
VersionInfoVersion={#AppVersion}
VersionInfoDescription={#AppName} Setup
DefaultDirName={localappdata}\Programs\{#AppName}
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
; Held by the settings window: unsaved edits would be lost.
AppMutex={#SettingsMutex}
; The background program is asked to stop below, so that no link is dropped.
CloseApplications=no
OutputDir=..\target\installer
OutputBaseFilename={#AppName}-Setup-{#AppVersion}
SetupIconFile=..\assets\betterlink.ico
WizardSmallImageFile=mark.png
UninstallDisplayIcon={app}\{#Daemon}
UninstallDisplayName={#AppName}
; Dark like Betterlink itself. window.iss draws the rest.
WizardStyle=modern dark hidebevels
WizardBackColor=#14171c
WizardSizePercent=100
WizardResizable=no
Compression=lzma2/ultra64
SolidCompression=yes

[Messages]
ReadyLabel1=Betterlink opens each link in the right browser, profile or app.
ReadyLabel2b=It installs for your user only. Your default browser changes only when you choose Betterlink in Windows Settings.
FinishedLabel=Betterlink is installed. Open it to choose your browsers and to make it your default for links.

[Files]
Source: "logo-*.png"; Flags: dontcopy
Source: "{#Built}\gatekeeper-shim.exe"; DestDir: "{app}"; Flags: ignoreversion
; Clicking a link meanwhile starts it again, so it is stopped once more.
Source: "{#Built}\gatekeeperd.exe"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: StopAgain
; Browsers with the extension keep it running. Stopping also ends that.
Source: "{#Built}\gatekeeper-bridge.exe"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: StopAgain
Source: "..\target\extension\chromium\*"; DestDir: "{app}\extension"; Flags: ignoreversion recursesubdirs
Source: "{#Built}\gatekeeper-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{userprograms}\{#OldName}.lnk"

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#Daemon}"; Comment: "Link router"

[Run]
Filename: "{app}\{#Daemon}"; Parameters: "--background"; Flags: nowait runasoriginaluser
; After an update that was started from the settings window.
Filename: "{app}\{#Daemon}"; Parameters: "--updates"; Flags: nowait runasoriginaluser; Check: ShowsUpdates
Filename: "{app}\{#Daemon}"; Description: "Open Betterlink"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Left behind when a program was in use while scripts\install.ps1 updated it.
Type: files; Name: "{app}\*.exe.old"
Type: files; Name: "{app}\*.exe.new"

[Code]
const
  PreviousIsGone = 2;
  WebViewKey = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  WebViewPage = 'https://developer.microsoft.com/microsoft-edge/webview2/consumer/';

var
  WasStopped, IsDone: Boolean;

#include "window.iss"

{ The exit code, or -1 if the program could not be started. }
function RunDaemon(Command: String): Integer;
begin
  if not Exec(ExpandConstant('{app}\{#Daemon}'), Command, '', SW_HIDE, ewWaitUntilTerminated, Result) then
    Result := -1;
end;

function IsInstalled: Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\{#Daemon}'));
end;

function ShowsUpdates: Boolean;
begin
  Result := ExpandConstant('{param:SHOWUPDATES|0}') = '1';
end;

function HasVersion(Root: Integer; Key: String): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(Root, Key, 'pv', Version) and (Version <> '') and (Version <> '0.0.0.0');
end;

function HasWebView: Boolean;
begin
  Result := HasVersion(HKLM32, 'SOFTWARE\' + WebViewKey) or HasVersion(HKCU, 'Software\' + WebViewKey);
end;

function InitializeSetup: Boolean;
begin
  { Everything it opens, browsers included, would also run as administrator. }
  Result := not IsAdmin;
  if not Result then
    Result := SuppressibleMsgBox('Setup was started as administrator. Betterlink installs for one user and should not run with those rights. Close this and start the setup normally.' + #13#10#13#10 + 'Continue anyway?', mbError, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
end;

procedure StopAgain;
begin
  if IsInstalled then
    RunDaemon('--stop');
end;

procedure StartAgain;
var
  Ignored: Integer;
begin
  if IsInstalled then
    Exec(ExpandConstant('{app}\{#Daemon}'), '--background', '', SW_HIDE, ewNoWait, Ignored);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  WasStopped := IsInstalled;
  if WasStopped and (RunDaemon('--stop') <> 0) then
    Result := 'Betterlink is still running. Right-click its icon in the notification area, choose Exit, and try again.';
  if Result <> '' then
    ShowFailure(Result);
end;

procedure InitializeWizard;
begin
  CreateOwnLook;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  ShowPage(CurPageID);
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  { Nothing is left to interrupt then. }
  Confirm := not (HasFailed or IsOwnLook);
  if IsOwnLook and not HasFailed then
    Cancel := WantsToLeave;
end;

procedure CurInstallProgressChanged(CurProgress, MaxProgress: Integer);
begin
  ShowProgress(CurProgress, MaxProgress);
end;

{ After cancelling or a failure, the earlier version keeps working. }
procedure DeinitializeSetup;
begin
  if WasStopped and not IsDone then
    StartAgain;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Ignored: Integer;
begin
  if CurStep <> ssPostInstall then
    Exit;
  IsDone := True;
  if RunDaemon('--register') <> 0 then
    SuppressibleMsgBox('Betterlink is installed, but could not be added to the browsers in Windows Settings. Run this setup again to retry.', mbError, MB_OK, IDOK);
  if not HasWebView then
    if SuppressibleMsgBox('The settings window needs Microsoft Edge WebView2, which is missing on this computer. Open Microsoft''s download page?', mbConfirmation, MB_YESNO, IDNO) = IDYES then
      ShellExec('open', WebViewPage, '', '', SW_SHOWNORMAL, ewNoWait, Ignored);
end;

function DataDir: String;
begin
  Result := GetEnv('GATEKEEPER_DATA_DIR');
  if Result = '' then
    Result := ExpandConstant('{userappdata}\Gatekeeper');
end;

{ By name, in case the folder was redirected to one with other files. }
procedure DeleteData;
begin
  DelTree(DataDir + '\config.json*', False, True, False);
  DeleteFile(DataDir + '\config.lock');
  DelTree(DataDir + '\history.db*', False, True, False);
  DeleteFile(DataDir + '\history-imported');
  DelTree(DataDir + '\pending-history*', False, True, False);
  DelTree(DataDir + '\gatekeeper.log*', False, True, False);
  DelTree(DataDir + '\update.json*', False, True, False);
  DeleteFile(DataDir + '\update.lock');
  DelTree(DataDir + '\updates', True, True, True);
  RemoveDir(DataDir);
  DelTree(ExpandConstant('{#CacheDir}\EBWebView'), True, True, True);
  RemoveDir(ExpandConstant('{#CacheDir}'));
end;

function WantsDataDeleted: Boolean;
begin
  if UninstallSilent then
    Result := ExpandConstant('{param:REMOVEDATA|0}') = '1'
  else
    Result := MsgBox('Also delete your Betterlink settings and link history?' + #13#10#13#10 + 'This cannot be undone. Choose No to keep them for a later installation.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
end;

procedure LeaveWindows;
var
  Code: Integer;
begin
  if not IsInstalled then begin
    { Without it links cannot be handed back, and would point at nothing. }
    SuppressibleMsgBox('A part of Betterlink is missing, so it cannot be uninstalled safely. Run the Betterlink setup again, then uninstall.', mbError, MB_OK, IDOK);
    Abort;
  end;
  if RunDaemon('--stop') <> 0 then begin
    SuppressibleMsgBox('Betterlink is still running. Right-click its icon in the notification area, choose Exit, and try again.', mbError, MB_OK, IDOK);
    Abort;
  end;
  { Before any file goes, so that links never point at a deleted program. }
  Code := RunDaemon('--unregister');
  if (Code <> 0) and (Code <> PreviousIsGone) then begin
    SuppressibleMsgBox('Betterlink could not be removed from the browsers in Windows Settings, so nothing was uninstalled. Please try again.', mbError, MB_OK, IDOK);
    StartAgain;
    Abort;
  end;
  StopAgain;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  LeaveWindows;
  if WantsDataDeleted then
    DeleteData;
end;
