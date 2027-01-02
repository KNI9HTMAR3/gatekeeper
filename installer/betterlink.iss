; Setup for one user, without administrator rights. Build it with
; scripts\build-installer.ps1, which needs Inno Setup 6.7 or newer.

; The tests replace these, so that they never touch a real installation.
#ifndef AppId
  #define AppId "{{5B0E3C7A-6B1C-4E0B-9A57-3D1C2F8E4A60}"
#endif
#ifndef AppName
  #define AppName "Betterlink"
#endif
; What versions up to 0.13 were called, or some of their files.
#ifndef FormerName
  #define FormerName "Gatekeeper"
#endif
#ifndef FormerDir
  #define FormerDir "{localappdata}\Programs\Gatekeeper"
#endif
#define FormerDaemon "gatekeeperd.exe"
#ifndef CacheDir
  #define CacheDir "{localappdata}\app.betterlink.settings"
#endif
#ifndef SettingsMutex
  ; The second one is from before 0.14.
  #define SettingsMutex "app.betterlink.settings-sim,app.gatekeeper.settings-sim"
#endif
#define Built "..\target\release"
#define Daemon "betterlinkd.exe"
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
; That of Windows, without a question.
ShowLanguageDialog=no

; The languages and all texts, made by scripts\texts.mjs.
#include "..\target\installer\texts.iss"

[Files]
Source: "logo-*.png"; Flags: dontcopy
; For the window that uninstalls.
Source: "logo-100.png"; DestDir: "{app}"; DestName: "logo.png"; Flags: ignoreversion; Check: IsLogo(100)
Source: "logo-125.png"; DestDir: "{app}"; DestName: "logo.png"; Flags: ignoreversion; Check: IsLogo(125)
Source: "logo-150.png"; DestDir: "{app}"; DestName: "logo.png"; Flags: ignoreversion; Check: IsLogo(150)
Source: "logo-175.png"; DestDir: "{app}"; DestName: "logo.png"; Flags: ignoreversion; Check: IsLogo(175)
Source: "logo-200.png"; DestDir: "{app}"; DestName: "logo.png"; Flags: ignoreversion; Check: IsLogo(200)
Source: "logo-250.png"; DestDir: "{app}"; DestName: "logo.png"; Flags: ignoreversion; Check: IsLogo(250)
Source: "logo-300.png"; DestDir: "{app}"; DestName: "logo.png"; Flags: ignoreversion; Check: IsLogo(300)
Source: "{#Built}\betterlink-shim.exe"; DestDir: "{app}"; Flags: ignoreversion
; Clicking a link meanwhile starts it again, so it is stopped once more.
Source: "{#Built}\betterlinkd.exe"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: StopAgain
; Browsers with the extension keep it running. Stopping also ends that.
Source: "{#Built}\betterlink-bridge.exe"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: StopAgain
Source: "..\target\extension\chromium\*"; DestDir: "{app}\extension"; Flags: ignoreversion recursesubdirs
Source: "{#Built}\betterlink-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{userprograms}\{#FormerName}.lnk"

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#Daemon}"; Comment: "Link router"

[Run]
Filename: "{app}\{#Daemon}"; Parameters: "--background"; Flags: nowait runasoriginaluser
; After an update that was started from the settings window.
Filename: "{app}\{#Daemon}"; Parameters: "--updates"; Flags: nowait runasoriginaluser; Check: ShowsUpdates
Filename: "{app}\{#Daemon}"; Description: "{code:OpenCaption}"; Flags: nowait postinstall skipifsilent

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

{ The text in the language of the setup. }
#include "..\target\installer\texts.pas"

function OpenCaption(Param: String): String;
begin
  Result := T('Open Betterlink');
end;

#include "window.iss"
#include "uninstall.iss"

function IsLogo(Scale: Integer): Boolean;
begin
  Result := LogoName('') = Format('logo-%d.png', [Scale]);
end;

{ The exit code, or -1 if the program could not be started. }
function Run(Path, Command: String): Integer;
begin
  if not Exec(Path, Command, '', SW_HIDE, ewWaitUntilTerminated, Result) then
    Result := -1;
end;

function RunDaemon(Command: String): Integer;
begin
  Result := Run(ExpandConstant('{app}\{#Daemon}'), Command);
end;

{ Of this version and of those before, which may be in a folder of their own. }
function Daemons: TArrayOfString;
begin
  Result := [ExpandConstant('{app}\{#Daemon}'), ExpandConstant('{app}\{#FormerDaemon}'), ExpandConstant('{#FormerDir}\{#FormerDaemon}')];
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
    Result := SuppressibleMsgBox(T('Setup was started as administrator. Betterlink installs for one user and should not run with those rights. Close this and start the setup normally.') + #13#10#13#10 + T('Continue anyway?'), mbError, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
end;

{ Returns whether none is left running. }
function StopAll: Boolean;
var
  Paths: TArrayOfString;
  I: Integer;
begin
  Result := True;
  Paths := Daemons;
  for I := 0 to GetArrayLength(Paths) - 1 do
    if FileExists(Paths[I]) and (Run(Paths[I], '--stop') <> 0) then
      Result := False;
end;

procedure StopAgain;
begin
  StopAll;
end;

procedure StartAgain;
var
  Paths: TArrayOfString;
  I, Ignored: Integer;
begin
  Paths := Daemons;
  for I := 0 to GetArrayLength(Paths) - 1 do
    if FileExists(Paths[I]) then begin
      Exec(Paths[I], '--background', '', SW_HIDE, ewNoWait, Ignored);
      Exit;
    end;
end;

{ Only after links go to the new programs. Anything else in there is not ours. }
procedure DeleteFormer(Dir: String);
begin
  DeleteFile(Dir + '\gatekeeperd.exe');
  DeleteFile(Dir + '\gatekeeper-shim.exe');
  DeleteFile(Dir + '\gatekeeper-bridge.exe');
  DeleteFile(Dir + '\gatekeeper-settings.exe');
end;

procedure DeleteFormerDir;
var
  Dir: String;
begin
  Dir := ExpandConstant('{#FormerDir}');
  if not DirExists(Dir) or (CompareText(Dir, ExpandConstant('{app}')) = 0) then
    Exit;
  DeleteFormer(Dir);
  DelTree(Dir + '\extension', True, True, True);
  DeleteFile(Dir + '\bridge-chromium.json');
  DeleteFile(Dir + '\bridge-firefox.json');
  DeleteFile(Dir + '\LICENSE.txt');
  DeleteFile(Dir + '\THIRD-PARTY-NOTICES.txt');
  DelTree(Dir + '\unins000.*', False, True, False);
  RemoveDir(Dir);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  WasStopped := True;
  if not StopAll then
    Result := T('Betterlink is still running. Right-click its icon in the notification area, choose Exit, and try again.');
  if Result <> '' then
    ShowFailure(Result);
end;

procedure InitializeWizard;
begin
  { An update stays where it is, except in the folder with the former name. }
  if CompareText(WizardForm.DirEdit.Text, ExpandConstant('{#FormerDir}')) = 0 then
    WizardForm.DirEdit.Text := ExpandConstant('{localappdata}\Programs\{#AppName}');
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
    SuppressibleMsgBox(T('Betterlink is installed, but could not be added to the browsers in Windows Settings. Run this setup again to retry.'), mbError, MB_OK, IDOK)
  else begin
    DeleteFormer(ExpandConstant('{app}'));
    DeleteFormerDir;
  end;
  if not HasWebView then
    if SuppressibleMsgBox(T('The settings window needs Microsoft Edge WebView2, which is missing on this computer. Open Microsoft''s download page?'), mbConfirmation, MB_YESNO, IDNO) = IDYES then
      ShellExec('open', WebViewPage, '', '', SW_SHOWNORMAL, ewNoWait, Ignored);
end;

function DataDir: String;
begin
  Result := GetEnv('BETTERLINK_DATA_DIR');
  if Result = '' then
    Result := ExpandConstant('{userappdata}\Betterlink');
end;

{ By name, in case the folder was redirected to one with other files. }
procedure DeleteData;
begin
  DelTree(DataDir + '\config.json*', False, True, False);
  DeleteFile(DataDir + '\config.lock');
  DelTree(DataDir + '\history.db*', False, True, False);
  DeleteFile(DataDir + '\history-imported');
  DelTree(DataDir + '\pending-history*', False, True, False);
  DelTree(DataDir + '\betterlink.log*', False, True, False);
  DelTree(DataDir + '\update.json*', False, True, False);
  DeleteFile(DataDir + '\update.lock');
  DelTree(DataDir + '\updates', True, True, True);
  RemoveDir(DataDir);
  DelTree(ExpandConstant('{#CacheDir}\EBWebView'), True, True, True);
  RemoveDir(ExpandConstant('{#CacheDir}'));
end;

function WantsDataDeleted: Boolean;
begin
  if IsOwnUninstall then
    Result := DeletesData
  else if UninstallSilent then
    Result := ExpandConstant('{param:REMOVEDATA|0}') = '1'
  else
    Result := MsgBox(T('Also delete your Betterlink settings and link history?') + #13#10#13#10 + T('This cannot be undone. Choose No to keep them for a later installation.'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
end;

procedure LeaveWindows;
var
  Code: Integer;
begin
  if not IsInstalled then begin
    { Without it links cannot be handed back, and would point at nothing. }
    Tell(T('A part of Betterlink is missing, so it cannot be uninstalled safely. Run the Betterlink setup again, then uninstall.'));
    Abort;
  end;
  if RunDaemon('--stop') <> 0 then begin
    Tell(T('Betterlink is still running. Right-click its icon in the notification area, choose Exit, and try again.'));
    Abort;
  end;
  { Before any file goes, so that links never point at a deleted program. }
  Code := RunDaemon('--unregister');
  if (Code <> 0) and (Code <> PreviousIsGone) then begin
    Tell(T('Betterlink could not be removed from the browsers in Windows Settings, so nothing was uninstalled. Please try again.'));
    StartAgain;
    Abort;
  end;
  StopAgain;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  IsRemoved := CurUninstallStep = usDone;
  if CurUninstallStep <> usUninstall then
    Exit;
  LeaveWindows;
  if WantsDataDeleted then
    DeleteData;
end;
