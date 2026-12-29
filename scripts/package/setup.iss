; alienware-tools-setup.exe, the double-click install. Built by package.ps1 from the checked
; stage folder, with /DStageDir= /DAppVersion= /DOutputFolder=.

#define AppName "Alienware Tools (preview)"
; Never changes: it is how a newer setup, install.ps1 and uninstall.ps1 know this install.
#define AppGuid "8E0B7C52-3F4A-4B8E-9D55-2A6C1E7F4B19"

[Setup]
AppId={{{#AppGuid}}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName}
AppPublisher=Unofficial project, not from Dell
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\alienware-tools.exe
VersionInfoVersion={#AppVersion}
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
PrivilegesRequired=admin
; One place only, the one the app agrees to start from.
DefaultDirName={commonpf64}\Alienware Tools
DisableDirPage=yes
UsePreviousAppDir=no
DisableProgramGroupPage=yes
DisableWelcomePage=yes
DisableReadyPage=yes
; Restart Manager would close programs. Setup only ever asks.
CloseApplications=no
RestartApplications=no
WizardStyle=modern
SetupIconFile={#SourcePath}..\..\src-gpui\resources\app.ico
OutputDir={#OutputFolder}
OutputBaseFilename=alienware-tools-setup
Compression=lzma2
SolidCompression=yes

[Messages]
; The first and only page before installing carries the welcome text.
WizardSelectTasks=Install Alienware Tools (preview)
SelectTasksDesc=Unofficial, not from Dell. This is a test version.
SelectTasksLabel2=It starts by only looking: nothing changes until you turn control on in the app.%n%nPress Install.
FinishedHeadingLabel=Alienware Tools is installed
FinishedLabel=You find it in the Start menu as "Alienware Tools (preview)".
FinishedLabelNoIcons=You find it in the Start menu as "Alienware Tools (preview)".

[Tasks]
Name: "desktopicon"; Description: "Put an icon on the desktop"; Flags: unchecked

[Files]
Source: "{#StageDir}\alienware-tools.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\alienfan-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\alienrgb-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\README.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[InstallDelete]
; What a copy made by install.ps1 has on top. Left there, it would be a second way to uninstall.
Type: files; Name: "{app}\install.ps1"
Type: files; Name: "{app}\uninstall.ps1"
Type: files; Name: "{app}\common.ps1"
Type: files; Name: "{app}\SHA256SUMS"

[UninstallDelete]
; Where the app downloads the next setup program.
Type: files; Name: "{app}\update\alienware-tools-setup.exe"
Type: dirifempty; Name: "{app}\update"
; Also when the folder was there before, made by install.ps1: it goes if nothing is left in it.
Type: dirifempty; Name: "{app}"

[Icons]
; The name install.ps1 uses, so that there is one entry.
Name: "{commonprograms}\{#AppName}"; Filename: "{app}\alienware-tools.exe"; WorkingDir: "{app}"; Comment: "Unofficial, not from Dell"
Name: "{commondesktop}\{#AppName}"; Filename: "{app}\alienware-tools.exe"; WorkingDir: "{app}"; Comment: "Unofficial, not from Dell"; Tasks: desktopicon

[Run]
; As the administrator setup already is: the app needs those rights, and a second question is avoided.
Filename: "{app}\alienware-tools.exe"; Description: "Open Alienware Tools"; Flags: nowait postinstall skipifsilent runascurrentuser
; After an update the app asked for, which shows no last page.
Filename: "{app}\alienware-tools.exe"; Flags: nowait runascurrentuser; Check: ReopenWanted

#include "setup-safety.iss"
#include "setup-update.iss"

[Code]
// This page is followed by the install itself, so its button says so.
procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpSelectTasks then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
end;
