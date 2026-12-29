[Code]
// How setup runs when the app starts it: /SILENT /UPDATE /REOPEN. Included by setup.iss after
// setup-safety.iss. Nothing here ends a process.

var
  InstallStarted, InstallDone: Boolean;

function HasSwitch(const Name: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), Name) = 0 then
      Result := True;
end;

function ReopenWanted: Boolean;
begin
  Result := HasSwitch('/UPDATE') and HasSwitch('/REOPEN');
end;

// The app starts setup and then closes, and its crash helper ends after it.
procedure WaitForTheAppToEnd;
var
  Seconds: Integer;
begin
  Seconds := 0;
  while (Seconds < 60) and (Blocker = RunningText) do
  begin
    Sleep(1000);
    Seconds := Seconds + 1;
  end;
end;

function InitializeSetup: Boolean;
begin
  if HasSwitch('/UPDATE') then
    WaitForTheAppToEnd;
  Result := MayGoOn;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    InstallStarted := True;
  if CurStep = ssPostInstall then
    InstallDone := True;
end;

// An update that did not happen leaves the old app to be opened again. One that stopped half way
// is said in plain words: nothing is put back.
procedure DeinitializeSetup;
var
  Code: Integer;
begin
  if InstallDone or not HasSwitch('/UPDATE') then
    exit;
  if InstallStarted then
    SuppressibleMsgBox('The update did not finish, and Alienware Tools may not work now.'
      + #13#10#13#10 + 'Download alienware-tools-setup.exe from the download page and run it again.',
      mbError, MB_OK, IDOK)
  // Never beside one that still runs, or where setup itself would not go on.
  else if ReopenWanted and (Blocker = '') then
    Exec(InstallFolder + '\alienware-tools.exe', '', InstallFolder, SW_SHOWNORMAL, ewNoWait, Code);
end;
