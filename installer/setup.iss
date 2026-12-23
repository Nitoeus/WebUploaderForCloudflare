; Windows installer (Inno Setup 6.7 or newer). Built by scripts\build-release.ps1, which passes
; AppVersion, AppExe (the built program) and OutputDir.

#define AppName "Web Uploader for Cloudflare"
#define AppExeName "web-uploader-for-cloudflare.exe"
; The app's identifier in tauri.conf.json: names its data folders and its "already running" mutex.
#define AppDataName "com.nitoeus.webuploader"

[Setup]
; Never change AppId: it is how a new version finds the installed one.
AppId={{6E0C1B0E-5A3D-4E0B-9C1C-7D1B7B3F2A64}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName}
AppPublisher=Nitoeus
AppPublisherURL=https://github.com/Nitoeus/WebUploaderForCloudflare
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\{#AppExeName}
OutputDir={#OutputDir}
OutputBaseFilename=Web-Uploader-for-Cloudflare-Setup-{#AppVersion}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
Compression=lzma2/max
SolidCompression=yes
RestartApplications=no

; Few steps: welcome, folder and shortcut, progress, done.
DisableWelcomePage=no
DisableDirPage=no
DisableProgramGroupPage=yes
DisableReadyPage=yes
ShowLanguageDialog=no

WizardStyle=modern dynamic windows11 hidebevels
SetupIconFile=..\src-tauri\icons\icon.ico
WizardImageFile=images\welcome.png
WizardImageFileDynamicDark=images\welcome.png
WizardSmallImageFile=images\logo.png
WizardSmallImageFileDynamicDark=images\logo.png

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[Messages]
en.ClickNext=
tr.ClickNext=
en.WelcomeLabel1=Welcome
en.WelcomeLabel2=Publish and monitor your Cloudflare sites from one panel.%n%nThis installs [name] {#AppVersion} for your user account. Administrator rights are not needed.
en.SelectDirLabel3=The program will be installed in this folder.
en.SelectDirBrowseLabel=
en.FinishedHeadingLabel=Ready to use
en.FinishedLabel=[name] is installed.
en.ClickFinish=
tr.WelcomeLabel1=Hoş geldiniz
tr.WelcomeLabel2=Cloudflare sitelerinizi tek panelden yayınlayın ve izleyin.%n%n[name] {#AppVersion} yalnızca sizin kullanıcı hesabınıza kurulur; yönetici izni gerekmez.
tr.SelectDirLabel3=Program bu klasöre kurulacak.
tr.SelectDirBrowseLabel=
tr.FinishedHeadingLabel=Kullanıma hazır
tr.FinishedLabel=[name] kuruldu.
tr.ClickFinish=

[CustomMessages]
en.DesktopShortcut=Create a desktop shortcut
en.StartApp=Start the program
en.InstallingWebView=Installing Microsoft WebView2, which shows the program's window...
en.WebViewFailed=Microsoft WebView2 could not be installed. Check your internet connection and try again.
en.RemoveDataTitle=Delete your settings too?
en.RemoveDataText=Your site list and the saved Cloudflare token are still on this computer. Keep them if you plan to install the program again.
en.RemoveData=Delete settings
en.KeepData=Keep settings
tr.DesktopShortcut=Masaüstü kısayolu oluştur
tr.StartApp=Programı başlat
tr.InstallingWebView=Program penceresini gösteren Microsoft WebView2 kuruluyor...
tr.WebViewFailed=Microsoft WebView2 kurulamadı. İnternet bağlantınızı kontrol edip yeniden deneyin.
tr.RemoveDataTitle=Ayarlarınız da silinsin mi?
tr.RemoveDataText=Site listeniz ve kayıtlı Cloudflare token'ı hâlâ bu bilgisayarda. Programı yeniden kurmayı düşünüyorsanız saklayın.
tr.RemoveData=Ayarları sil
tr.KeepData=Ayarları sakla

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "{#AppExeName}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{autodesktop}\{#AppName}.lnk"; Check: not WantsDesktopShortcut

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Check: WantsDesktopShortcut

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:StartApp}"; Flags: nowait postinstall skipifsilent
; After an update from inside the program (/SILENT) it opens again.
Filename: "{app}\{#AppExeName}"; Flags: nowait skipifnotsilent

[Code]
const
  WebViewClient = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  WebViewUrl = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703';

var
  DesktopShortcut: TNewCheckBox;

function IsUpgrade: Boolean;
begin
  Result := WizardForm.PrevAppDir <> '';
end;

{ The shortcut choice shares the folder page, so it does not need a page of its own. }
procedure InitializeWizard;
begin
  DesktopShortcut := TNewCheckBox.Create(WizardForm);
  DesktopShortcut.Parent := WizardForm.SelectDirPage;
  DesktopShortcut.Caption := CustomMessage('DesktopShortcut');
  DesktopShortcut.Left := WizardForm.DirEdit.Left;
  DesktopShortcut.Top := WizardForm.DirEdit.Top + WizardForm.DirEdit.Height + ScaleY(16);
  DesktopShortcut.Width := WizardForm.SelectDirPage.Width - DesktopShortcut.Left;
  DesktopShortcut.Height := ScaleY(20);
  DesktopShortcut.Checked := not IsUpgrade or FileExists(ExpandConstant('{autodesktop}\{#AppName}.lnk'));
end;

procedure CurPageChanged(PageID: Integer);
begin
  { The folder page is the last one before the installation starts. }
  if PageID = wpSelectDir then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
end;

function WantsDesktopShortcut: Boolean;
begin
  Result := DesktopShortcut.Checked;
end;

function HasWebView: Boolean;
var
  Version: String;
begin
  Result :=
    (RegQueryStringValue(HKLM32, 'SOFTWARE\' + WebViewClient, 'pv', Version) or
     RegQueryStringValue(HKCU, 'Software\' + WebViewClient, 'pv', Version)) and
    (Version <> '') and (Version <> '0.0.0.0');
end;

{ Windows 11 already has WebView2. Otherwise Microsoft's own installer is downloaded and run. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ExitCode: Integer;
begin
  Result := '';
  if HasWebView then
    Exit;
  WizardForm.PreparingLabel.Caption := CustomMessage('InstallingWebView');
  WizardForm.PreparingLabel.Visible := True;
  try
    DownloadTemporaryFile(WebViewUrl, 'webview2.exe', '', nil);
    Exec(ExpandConstant('{tmp}\webview2.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, ExitCode);
  except
    Log(GetExceptionMessage);
  end;
  if not HasWebView then
    Result := CustomMessage('WebViewFailed');
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  while Result and CheckForMutexes('{#AppDataName}-sim') do
    Result := SuppressibleMsgBox(
      FmtMessage(SetupMessage(msgUninstallAppRunningError), ['{#AppName}']),
      mbError, MB_OKCANCEL, IDCANCEL) = IDOK;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Data, Cache: String;
begin
  if Step <> usPostUninstall then
    Exit;
  Data := ExpandConstant('{userappdata}\{#AppDataName}');
  Cache := ExpandConstant('{localappdata}\{#AppDataName}');
  if not DirExists(Data) then
    Exit;
  { Keeping is the first button, so pressing Enter never deletes anything. }
  if SuppressibleTaskDialogMsgBox(
    CustomMessage('RemoveDataTitle'), CustomMessage('RemoveDataText'), mbConfirmation,
    MB_YESNO, [CustomMessage('KeepData'), CustomMessage('RemoveData')], 0, IDYES) = IDNO then
  begin
    DelTree(Data, True, True, True);
    DelTree(Cache, True, True, True);
  end;
end;
