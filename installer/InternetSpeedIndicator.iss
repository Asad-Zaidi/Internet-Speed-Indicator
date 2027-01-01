[Setup]
AppId={{7E4A6C1B-8D92-4E3F-B5A1-2C8F904D6E11}}
AppName=Internet Speed Indicator
AppVersion=1.0.0
AppVerName=Internet Speed Indicator 1.0.0
AppPublisher=Internet Speed Indicator
DefaultDirName={autopf}\Internet Speed Indicator
DisableDirPage=no
UsePreviousAppDir=yes
DefaultGroupName=Internet Speed Indicator
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\src\icons\netspeed.ico
UninstallDisplayIcon={app}\internet-speed-indicator.exe
UninstallDisplayName=Internet Speed Indicator
AppMutex=Local\NetSpeedMonitor_Daemon_Instance,Local\NetSpeedMonitor_UI_Instance
CloseApplications=yes
CloseApplicationsFilter=*.exe
WizardStyle=modern
Compression=lzma2/ultra64
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=InternetSpeedIndicator-Setup-1.0.0

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "startup"; Description: "Start Internet Speed Indicator automatically with Windows"; GroupDescription: "Startup:"

[Files]
Source: "..\target\release\internet-speed-indicator.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Internet Speed Indicator"; Filename: "{app}\internet-speed-indicator.exe"
Name: "{autodesktop}\Internet Speed Indicator"; Filename: "{app}\internet-speed-indicator.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "InternetSpeedIndicator"; ValueData: """{app}\internet-speed-indicator.exe"""; Flags: uninsdeletevalue; Tasks: startup

[Run]
Filename: "{app}\internet-speed-indicator.exe"; Description: "Launch Internet Speed Indicator"; Flags: nowait postinstall skipifsilent

[Code]
var
  InstallModePage: TInputOptionWizardPage;
  ExistingInstallFound: Boolean;
  ExistingInstallPath: String;
  ExistingVersion: String;
  ExistingUninstallString: String;

procedure StopRunningApp();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM internet-speed-indicator.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(300);
end;

procedure DetectExistingInstallation();
var
  UninstallKey: String;
  RootKey: Integer;
begin
  UninstallKey := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7E4A6C1B-8D92-4E3F-B5A1-2C8F904D6E11}_is1';
  ExistingInstallFound := False;
  ExistingInstallPath := '';
  ExistingVersion := '';
  ExistingUninstallString := '';

  if RegKeyExists(HKEY_CURRENT_USER, UninstallKey) then
  begin
    RootKey := HKEY_CURRENT_USER;
    ExistingInstallFound := True;
  end
  else if RegKeyExists(HKEY_LOCAL_MACHINE, UninstallKey) then
  begin
    RootKey := HKEY_LOCAL_MACHINE;
    ExistingInstallFound := True;
  end;

  if ExistingInstallFound then
  begin
    RegQueryStringValue(RootKey, UninstallKey, 'InstallLocation', ExistingInstallPath);
    RegQueryStringValue(RootKey, UninstallKey, 'DisplayVersion', ExistingVersion);
    RegQueryStringValue(RootKey, UninstallKey, 'UninstallString', ExistingUninstallString);
  end;
end;

function IsFreshInstallSelected(): Boolean;
begin
  Result := ExistingInstallFound and (InstallModePage.SelectedValueIndex = 1);
end;

procedure InitializeWizard();
var
  Description: String;
begin
  DetectExistingInstallation();

  Description := 'Internet Speed Indicator is already installed on this computer.';
  if ExistingVersion <> '' then
    Description := Description + #13#10 + 'Detected version: ' + ExistingVersion;
  if ExistingInstallPath <> '' then
    Description := Description + #13#10 + 'Current location: ' + RemoveBackslashUnlessRoot(ExistingInstallPath);
  Description := Description + #13#10 + #13#10 + 'Choose how you want to proceed:';

  InstallModePage := CreateInputOptionPage(
    wpWelcome,
    'Existing Installation Detected',
    'Choose whether to update or perform a fresh installation.',
    Description,
    True,
    False
  );
  InstallModePage.Add('Update existing installation (keep my settings and usage history)');
  InstallModePage.Add('Fresh install (remove previous installation and reset settings & usage history)');
  InstallModePage.SelectedValueIndex := 0;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := False;
  if (PageID = InstallModePage.ID) and (not ExistingInstallFound) then
    Result := True;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  if CurPageID = InstallModePage.ID then
  begin
    if (InstallModePage.SelectedValueIndex = 0) and (ExistingInstallPath <> '') then
      WizardForm.DirEdit.Text := RemoveBackslashUnlessRoot(ExistingInstallPath)
    else if InstallModePage.SelectedValueIndex = 1 then
      WizardForm.DirEdit.Text := ExpandConstant('{autopf}\Internet Speed Indicator');
  end;
  Result := True;
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
var
  ModeText: String;
begin
  Result := '';
  if ExistingInstallFound then
  begin
    if IsFreshInstallSelected() then
      ModeText := 'Fresh install (remove previous installation and reset settings)'
    else
      ModeText := 'Update existing installation (keep settings and usage history)';
    Result := Result + 'Installation mode:' + NewLine + Space + ModeText + NewLine + NewLine;
  end;
  if MemoDirInfo <> '' then
    Result := Result + MemoDirInfo + NewLine + NewLine;
  if MemoTasksInfo <> '' then
    Result := Result + MemoTasksInfo + NewLine;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
  UninstallerPath: String;
begin
  StopRunningApp();

  if IsFreshInstallSelected() then
  begin
    if ExistingUninstallString <> '' then
    begin
      UninstallerPath := RemoveQuotes(ExistingUninstallString);
      if FileExists(UninstallerPath) then
      begin
        Exec(UninstallerPath, '/VERYSILENT /NORESTART /SUPPRESSMSGBOXES', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
        Sleep(300);
      end;
    end;

    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'InternetSpeedIndicator');
    DelTree(ExpandConstant('{userappdata}\NetSpeedMonitor'), True, True, True);
    DelTree(ExpandConstant('{localappdata}\NetSpeedMonitor'), True, True, True);
  end;

  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  StopRunningApp();
  Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'InternetSpeedIndicator');
    if not UninstallSilent() then
    begin
      if MsgBox('Do you also want to remove your saved settings and data usage history?', mbConfirmation, MB_YESNO) = IDYES then
      begin
        DelTree(ExpandConstant('{userappdata}\NetSpeedMonitor'), True, True, True);
        DelTree(ExpandConstant('{localappdata}\NetSpeedMonitor'), True, True, True);
      end;
    end;
  end;
end;
