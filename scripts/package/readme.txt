Alienware Tools (preview)
=========================

An unofficial project, not from Dell. This is a test version.

Install
-------
1. Double-click alienware-tools-setup.exe.
2. The program is not signed, so Windows may show "Windows protected your PC", unknown publisher.
   Click "More info", then "Run anyway", only for the file from the project's download page.
3. Windows asks whether to allow changes, from an unknown publisher. Click Yes.
4. Press Install. On the last page leave "Open Alienware Tools" ticked and press Finish.

You should see the app window, with "Read-only" at the bottom right. Later, open it from the Start
menu: "Alienware Tools (preview)". Nothing is set to start with Windows.

To compare the download first: open the Downloads folder, right-click an empty space, choose "Open
in Terminal", paste this line and press Enter. The result must be the SHA-256 on the download page
(capital and small letters do not matter):

    (Get-FileHash .\alienware-tools-setup.exe).Hash

IMPORTANT
---------
Use it for testing with you at the computer, not for everyday fan control.

If the app crashes or is killed while Maximum fans or fan curves run, a small helper gives the fans
back. It has been tried only with made-up data. If the fans do not calm down within a minute: open
the old AlienFan app, or restart the computer. In Task Manager never use "End process tree" on this
app, because that ends the helper too.

Turn control off before you close the lid or let the computer sleep.

It runs as administrator, because reading temperatures and fan speeds needs it, and it starts
read-only: it changes nothing until control is turned on in the app.

What works
----------
Reading temperatures, fan speeds and the power mode. After you turn control on: Quiet, Balanced,
Maximum fans, the other power modes, and your own fan curves. A profile can be kept and used: it
sets its power mode and its fan choice, not its other settings. The processor boost mode can be changed, and, with Overclocking controls on in Settings, the
temperature limit and the memory profile. The last two stay when control is turned off. After a
crash the app does not put the boost mode back by itself: the Fans page offers it, with control on.

Before every start
------------------
Two programs must not control the fans at the same time.
1. In the old AlienFan app, open Settings and untick "Restore power mode". The tick disappears.
2. In "Power mode", choose Level 160. It shows as selected.
3. In the same app choose "Exit" (not the X button). Its window and its icon next to the clock
   disappear.
4. If AlienRGB Control is open, choose "Exit" there too.

When you are done with the app
------------------------------
1. Turn control off, if it is on.
2. Close Alienware Tools.
3. Open the old AlienFan app again. You can then tick "Restore power mode" and pick your own mode
   again, if you want to.

Uninstall
---------
1. Turn control off and close Alienware Tools. If it has an icon next to the clock, right-click it
   and choose Exit.
2. Open Windows Settings > Apps > Installed apps, find "Alienware Tools (preview)" and choose
   Uninstall.
3. It asks whether to remove your settings. "No" keeps them.

The second way to install, from the zip
---------------------------------------
Only if you cannot use the setup program.
1. Unzip alienware-tools-preview.zip.
2. Right-click the Start button, choose "Terminal (Admin)" and click Yes.
3. Paste these two lines, pressing Enter after each:

    cd "$HOME\Downloads\alienware-tools-preview\Alienware Tools"
    powershell -ExecutionPolicy Bypass -File .\install.ps1

You should see "DONE". To remove such a copy, run this in "Terminal (Admin)":

    powershell -ExecutionPolicy Bypass -File "$env:ProgramFiles\Alienware Tools\uninstall.ps1"
