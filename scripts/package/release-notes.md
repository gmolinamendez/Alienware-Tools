**An unofficial project. It is not made, approved or supported by Dell.**

This is a preview for testing, with you at the computer. It is **not for everyday fan control**.

## If it crashes while it controls the fans

The helper that gives the fans back after a crash is not in yet. If the app crashes or is killed
while Maximum fans or fan curves run: **open the old AlienFan app at once, or restart the computer.**

## What works

- Reading temperatures, fan speeds and the current power mode.
- After you turn control on: choosing a power mode, maximum fans and fan curves, the processor
  boost mode, the temperature limit and the memory profile.
- Keeping profiles and saving settings.

It has been tested with made-up data. It has not been tried on real hardware yet.

## What does not work yet

- Changing the lights.
- Using a profile.
- Starting with Windows, hotkeys and most other settings of the old app.

## Install

1. Download `alienware-tools-preview.zip` and compare its SHA-256 with the one below, before unzipping.
2. Unzip the whole folder.
3. Right-click Start, open "Terminal (Admin)", go into the folder and run
   `powershell -ExecutionPolicy Bypass -File .\install.ps1`

Before every start, close the old apps as `README.txt` in the folder says: two programs must not
control the fans at the same time.

## Uninstall

In "Terminal (Admin)":
`powershell -ExecutionPolicy Bypass -File "$env:ProgramFiles\Alienware Tools\uninstall.ps1"`

## The file

Version {TAG}, built from commit {COMMIT}. The programs are not signed.

SHA-256 of `alienware-tools-preview.zip`:

```
{SHA256}
```

**Compare it before you unzip.** In PowerShell, in the folder of the download:
`Get-FileHash .\alienware-tools-preview.zip`
If the result differs, delete the file and download it again.

The licences of everything in the package are in `LICENSE` and `THIRD-PARTY-NOTICES.txt`.
