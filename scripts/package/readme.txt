Alienware Tools (preview)
=========================

An unofficial project, not from Dell. This is a test version.

IMPORTANT
---------
Use it for testing with you at the computer, not for everyday fan control. The helper that gives
the fans back after a crash is not in yet. If the app crashes or is killed while Maximum fans or
fan curves run: open the old AlienFan app at once, or restart the computer.

Turn control off before you close the lid or let the computer sleep.

It runs as administrator, because reading temperatures and fan speeds needs it, and it starts
read-only: it changes nothing until control is turned on in the app.

What works
----------
Reading temperatures, fan speeds and the power mode. After you turn control on: Quiet, Balanced,
Maximum fans, the other power modes, and your own fan curves. A profile can be kept, but not used.
The processor boost mode can be changed, and, with Overclocking controls on in Settings, the
temperature limit and the memory profile. The last two stay when control is turned off.
Your own fan curves are not kept when you close the app.

Install
-------
If you did not compare the SHA-256 of the zip with the one on the download page, do that first:
open the Downloads folder, right-click an empty space, choose "Open in Terminal", paste this line
and press Enter:

    (Get-FileHash .\alienware-tools-preview.zip).Hash

Capital and small letters do not matter. If it differs, stop and delete the download.

1. Right-click the Start button, choose "Terminal (Admin)" and click Yes.
   You should see a window whose title says Administrator.
2. Paste this line and press Enter:

    cd "$HOME\Downloads\alienware-tools-preview\Alienware Tools"

   The line should now end in  Alienware Tools>
3. Paste this line and press Enter:

    powershell -ExecutionPolicy Bypass -File .\install.ps1

   You should see "Installed to C:\Program Files\Alienware Tools" and "DONE". Close the window.
   You are done.

Red text at step 2 or 3? Nothing was installed. If the folder is not in Downloads: open the folder
that holds this file, click the empty part of the address bar and press Ctrl+C. In the
administrator window type  cd "  then press Ctrl+V, type  "  and press Enter. Then do step 3.

Before every start
------------------
Two programs must not control the fans at the same time.
1. In the old AlienFan app, open Settings and untick "Restore power mode". The tick disappears.
2. In "Power mode", choose Level 160. It shows as selected.
3. In the same app choose "Exit" (not the X button). Its window and its icon next to the clock
   disappear.
4. If AlienRGB Control is open, choose "Exit" there too.

Start
-----
1. Open the Start menu and click "Alienware Tools (preview)".
2. The program is not signed, so Windows may show "Windows protected your PC", unknown publisher.
   Only if the SHA-256 matched: click "More info", then "Run anyway".
3. Windows asks whether to allow changes, from an unknown publisher. Click Yes.
4. You should see the app window, with "Read-only" at the bottom right. You are done.

Nothing is set to start with Windows.

When you are done with the app
------------------------------
1. Turn control off, if it is on.
2. Close Alienware Tools.
3. Open the old AlienFan app again. You can then tick "Restore power mode" and pick your own mode
   again, if you want to.

Uninstall
---------
1. Close Alienware Tools.
2. Right-click the Start button, choose "Terminal (Admin)" and click Yes.
3. Paste this line and press Enter:

    powershell -ExecutionPolicy Bypass -File "$env:ProgramFiles\Alienware Tools\uninstall.ps1"

4. If it asks whether to remove your settings, type n to keep them or y to remove them, and press
   Enter.
5. You should see "Alienware Tools was removed." and "DONE". You are done.
