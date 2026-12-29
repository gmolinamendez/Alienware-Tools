# Pictures of the pages of setup and uninstall, for review. On a build computer only. It never
# presses Finish, which would open the app.

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'this runs on the build computer only.' }
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace AlienTools -Name Window -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out RECT rect);
public struct RECT { public int Left, Top, Right, Bottom; }
'@

$work = (Resolve-Path (Join-Path $PSScriptRoot '..\..\target\package')).Path
$shots = Join-Path $work 'screens'
New-Item -ItemType Directory -Force -Path $shots | Out-Null
$installed = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'Alienware Tools'
$settings = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Alienware Tools'

# Waits for the window of setup or uninstall, brings it to the front and takes its picture.
function Save-Window([string]$name) {
    Start-Sleep 5
    $window = @(Get-Process | Where-Object {
            $_.ProcessName -match '^(alienware-tools-setup|_unins|_iu)' -and $_.MainWindowHandle -ne 0
        }) | Select-Object -First 1
    if ($window) { $null = [AlienTools.Window]::SetForegroundWindow($window.MainWindowHandle) }
    Start-Sleep 1
    $rect = New-Object AlienTools.Window+RECT
    $null = [AlienTools.Window]::GetWindowRect([AlienTools.Window]::GetForegroundWindow(), [ref]$rect)
    $size = New-Object Drawing.Size ($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top)
    $image = New-Object Drawing.Bitmap $size.Width, $size.Height
    $graphics = [Drawing.Graphics]::FromImage($image)
    $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $size)
    $image.Save((Join-Path $shots "$name.png"))
    $graphics.Dispose(); $image.Dispose()
}
function Send-Keys([string]$keys) { [Windows.Forms.SendKeys]::SendWait($keys) }

Start-Process -FilePath (Join-Path $work 'alienware-tools-setup.exe')
Save-Window '1-install'
Send-Keys '{ENTER}'
Start-Sleep 20
Save-Window '2-finished'
# Ended from outside: every button of this page would open the app.
Get-Process | Where-Object { $_.ProcessName -like 'alienware-tools-setup*' } | Stop-Process -Force

New-Item -ItemType Directory -Force -Path $settings | Out-Null
Set-Content -LiteralPath (Join-Path $settings 'settings.json') -Value '{}'
Start-Process -FilePath (Join-Path $installed 'unins000.exe')
Save-Window '3-uninstall'
Send-Keys '%y'
Save-Window '4-settings'
Send-Keys '%y'
Save-Window '5-removed'
Send-Keys '{ENTER}'
Start-Sleep 5
if (Test-Path -LiteralPath $settings) { throw 'Yes did not remove the settings.' }
if (Get-Process -Name 'alienware-tools' -ErrorAction SilentlyContinue) { throw 'the app was started.' }
