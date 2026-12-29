[Setup]
AppId={{7E4A6C1B-8D92-4E3F-B5A1-2C8F904D6E11}}
AppName=Internet Speed Indicator
AppVersion=1.0.0
AppVerName=Internet Speed Indicator 1.0.0
AppPublisher=Internet Speed Indicator
DefaultDirName={autopf}\Internet Speed Indicator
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
procedure StopRunningApp();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM internet-speed-indicator.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(300);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningApp();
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
