**An unofficial project. It is not made, approved or supported by Dell.**

This is a preview for testing, with you at the computer. It is **not for everyday fan control**.

## If it crashes while it controls the fans

The helper that gives the fans back after a crash is not in yet. If the app crashes or is killed
while Maximum fans or fan curves run: **open the old AlienFan app at once, or restart the computer.**

**Turn control off before you close the lid or let the computer sleep.**

## What works

- Reading temperatures, fan speeds and the current power mode.
- After you turn control on: Quiet, Balanced, Maximum fans, the other power modes, and your own
  fan curves.
- After you turn control on: the processor boost mode, and, with Overclocking controls on in
  Settings, the temperature limit and the memory profile. The last two stay when control is turned
  off.
- Saving settings and keeping profiles. A profile can be kept, but not used.

It has been tested with made-up data. Only reading the values was tried on one Alienware m16 R1,
with the old tool, not with this app.

## What does not work yet

- Changing the lights.
- Using a profile.
- Your own fan curves are not kept when you close the app.
- Starting with Windows, hotkeys and most other settings of the old app.

## Install

1. Download `alienware-tools-preview.zip`. You should see it in your Downloads folder.
2. Open the Downloads folder, right-click an empty space and choose "Open in Terminal".
   You should see a dark window with a line ending in `>`.
3. Paste this line and press Enter:

   ```
   (Get-FileHash .\alienware-tools-preview.zip).Hash
   ```

   You should see one long line of letters and numbers.
4. Compare it with the SHA-256 at the bottom of this page. Capital and small letters do not matter.
   If it differs, stop and delete the file. If it matches, close the window.
5. Right-click the zip, choose "Extract All...", then "Extract".
   A new window opens with one folder, "Alienware Tools".
6. Double-click "Alienware Tools". You should see "install" and "README".
7. Right-click the Start button, choose "Terminal (Admin)" and click Yes.
   You should see a window whose title says Administrator.
8. Paste this line and press Enter:

   ```
   cd "$HOME\Downloads\alienware-tools-preview\Alienware Tools"
   ```

   The line should now end in `Alienware Tools>`.
9. Paste this line and press Enter:

   ```
   powershell -ExecutionPolicy Bypass -File .\install.ps1
   ```

   You should see "Installed to C:\Program Files\Alienware Tools" and "DONE". Close the window.
   You are done.

**Red text at step 8 or 9?** Nothing was installed. If the folder is not in Downloads: in the window
of step 6, click the empty part of the address bar and press Ctrl+C. In the administrator window type
`cd "`, press Ctrl+V, type `"` and press Enter. Then do step 9.

## Before every start

Two programs must not control the fans at the same time.

1. In the old AlienFan app, open Settings and untick "Restore power mode". The tick disappears.
2. In "Power mode", choose Level 160. It shows as selected.
3. In the same app choose "Exit" (not the X button). Its window and its icon next to the clock
   disappear.
4. If AlienRGB Control is open, choose "Exit" there too.

## Start

1. Open the Start menu and click "Alienware Tools (preview)".
2. The program is not signed, so Windows may show "Windows protected your PC", unknown publisher.
   Only if the SHA-256 matched: click "More info", then "Run anyway".
3. Windows asks whether to allow changes, from an unknown publisher. Click Yes.
4. You should see the app window, with "Read-only" at the bottom right. You are done.

## Uninstall

1. Close Alienware Tools.
2. Right-click the Start button, choose "Terminal (Admin)" and click Yes.
3. Paste this line and press Enter:

   ```
   powershell -ExecutionPolicy Bypass -File "$env:ProgramFiles\Alienware Tools\uninstall.ps1"
   ```

4. If it asks whether to remove your settings, type `n` to keep them or `y` to remove them, and
   press Enter.
5. You should see "Alienware Tools was removed." and "DONE". You are done.

## The file

Version {TAG}, built from commit {COMMIT}. The programs are not signed.

SHA-256 of `alienware-tools-preview.zip`:

```
{SHA256}
```

**Compare it before you unzip** (steps 2 to 4 of Install).

The licences of everything in the package are in `LICENSE` and `THIRD-PARTY-NOTICES.txt`.
