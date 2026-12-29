; The refusals of setup and uninstall. Included by setup.iss. Nothing here ends a process.

[Code]
const
  ReparsePoint = $400;
  RunningText = 'Alienware Tools is still running. Turn control off, close it, and run this again.'
    + #13#10#13#10 + 'If it has an icon next to the clock, right-click that icon and choose Exit.'
    + #13#10#13#10 + 'If you only just closed it, wait a minute first.';

function InstallFolder: String;
begin
  Result := ExpandConstant('{commonpf64}\Alienware Tools');
end;

// True for a link or junction, also one that points to nothing.
function IsLink(const Path: String): Boolean;
var
  Found: TFindRec;
begin
  Result := False;
  if FindFirst(Path, Found) then
  begin
    Result := (Found.Attributes and ReparsePoint) <> 0;
    FindClose(Found);
  end;
end;

// Why nothing may be changed now, or nothing. What cannot be looked up is a reason too.
function Blocker: String;
var
  Locator, Service, Processes: Variant;
begin
  Result := '';
  if IsLink(InstallFolder) then
  begin
    Result := InstallFolder + ' is not a real folder: it points to another one (a link or'
      + ' junction), so nothing was changed. Delete that link, or ask whoever set it up, and run'
      + ' this again.';
    exit;
  end;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\CIMV2');
    Processes := Service.ExecQuery('SELECT Name FROM Win32_Process WHERE Name = "alienware-tools.exe"'
      + ' OR Name = "alienfan-cli.exe" OR Name = "alienrgb-cli.exe"');
    if Processes.Count > 0 then
      Result := RunningText;
  except
    Result := 'Windows did not say which programs are running, so nothing was changed: '
      + GetExceptionMessage;
  end;
end;

function MayGoOn: Boolean;
var
  Reason: String;
begin
  Reason := Blocker;
  Result := Reason = '';
  if not Result then
  begin
    Log(Reason);
    SuppressibleMsgBox(Reason, mbError, MB_OK, IDOK);
  end;
end;

// Looked at again just before the first file is written.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if CompareText(ExpandConstant('{app}'), InstallFolder) <> 0 then
    Result := 'Alienware Tools installs into ' + InstallFolder + ' only.'
  else
    Result := Blocker;
  if Result <> '' then
    Log(Result);
end;

function InitializeUninstall: Boolean;
begin
  Result := MayGoOn;
end;

// Asked after the program is gone. No is the answer when nobody is asked.
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Settings: String;
begin
  // Looked at again when uninstall really starts: the app may have been opened since.
  if (Step = usAppMutexCheck) and not MayGoOn then
    Abort;
  if (Step <> usPostUninstall) or UninstallSilent then
    exit;
  Settings := ExpandConstant('{localappdata}\Alienware Tools');
  if not DirExists(Settings) then
    exit;
  if MsgBox('Also remove your settings and profiles?' + #13#10#13#10 + Settings,
    mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then
    exit;
  // DelTree removes a link or junction itself and never what is behind it.
  if not DelTree(Settings, True, True, True) then
    MsgBox('Not all settings could be removed. Delete this folder yourself: ' + Settings,
      mbInformation, MB_OK);
end;
