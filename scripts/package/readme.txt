Alienware Tools (preview)
=========================

An unofficial project, not from Dell. This is a test version.

What is new in preview 4
------------------------
- "Change lights" also changes the keyboard light of the Alienware m16 R1 with a one-zone keyboard.
- The power button can have its own colours, one for plugged in and one for battery. They are saved
  in the laptop, and the app asks every time.

Install
-------
1. Double-click alienware-tools-setup.exe.
2. The program is not signed, so Windows may show "Windows protected your PC", unknown publisher.
   Click "More info", then "Run anyway", only for the file from the project's download page.
3. Windows asks whether to allow changes, from an unknown publisher. Click Yes.
4. Press Install. On the last page leave "Open Alienware Tools" ticked and press Finish.

You should see the app window, with "Fan control off" at the bottom right. Later, open it from the Start
menu: "Alienware Tools (preview)". Nothing is set to start with Windows.

To compare the download first: open the Downloads folder, right-click an empty space, choose "Open
in Terminal", paste this line and press Enter. The result must be the SHA-256 on the download page
(capital and small letters do not matter):

    (Get-FileHash .\alienware-tools-setup.exe).Hash

Coming from an older preview
----------------------------
1. In the old copy, turn control off.
2. Close it. In preview 2 right-click the icon next to the clock and choose Exit: the X only hides
   it. In preview 1 close the window.
3. Run the setup program. It installs over the old copy. Your settings stay.
Preview 1 cannot read settings saved by this version.

Closing the app
---------------
The X keeps the app running next to the clock. To close it completely, right-click the icon and
choose Exit. In Settings you can change what the X does.

The first time with Full Gaming
-------------------------------
Read "Before every start" below first.
1. Plug the computer in, and stay at it.
2. Turn control on.
3. Press Full Gaming and confirm. Listen and look: the fans should really go up.
4. Press Balanced and confirm. Listen and look: the fans should calm down.
If Balanced is grey, press "Turn control off" instead. If the fans stay loud, press the G-Mode key
on the keyboard. If that does not help, restart the computer.

IMPORTANT
---------
Use it for testing with you at the computer, not for everyday fan control.

If the app crashes or is killed while Maximum fans or fan curves run, a small helper gives the fans
back. It has been tried only with made-up data. If the fans do not calm down within a minute: open
the old AlienFan app, or restart the computer. In Task Manager never use "End process tree" on this
app, because that ends the helper too.

The helper does not cover Full Gaming. If the app crashes or is killed while Full Gaming is on, the
fans may stay at full speed: restart the computer. The processor boost may also stay raised: the
Fans page offers to put it back, with control on.

Turn control off before you close the lid or let the computer sleep.

It runs as administrator, because reading temperatures and fan speeds needs it. It starts with fan
control off: it changes no fan and no power mode until control is turned on in the app.

What works
----------
Reading temperatures, fan speeds and the power mode. After you turn control on: Quiet, Balanced,
Full Gaming, Maximum fans and Custom, where you pick a power mode and make your own fan curves.
Full Gaming needs a computer with G-Mode, and raises the processor boost only when plugged in.
The lights can be given one colour and brightness on the Lighting page. The
app asks first. It cannot read the old colours, so it cannot put them back.
Change lights leaves the power button light as it is. It includes the m16 R1's
one-zone keyboard; other keyboards may not change. That keyboard light was found
in a separate live test, but changing it from the app was not tried yet.
Where the app knows the power button, as on the m16 R1, its colour can be saved
separately, one colour for plugged in and one for battery. It stays in the
laptop, is also used for charging, sleep and low battery, and the app asks every
time. The button may change between the two colours; for one steady colour,
choose the same colour twice. Saving it has not been tried on a real laptop yet.
A profile can be kept and used: it sets its power mode and its fan choice, not its other settings.
The processor boost mode can be changed, and, with Overclocking controls on in Settings, the
temperature limit and the memory profile. The last two stay when control is turned off. After a
crash the app does not put the boost mode back by itself: the Fans page offers it, with control on.

What was tried on a real computer
---------------------------------
With preview 1, on one Alienware m16 R1, reading the values and Maximum fans worked.
With preview 3, on the same laptop, Change lights changed the lid logo and both ring lights.
Everything newer ran only on made-up data: Full Gaming, the icon next to the clock,
"Use this profile", saving the power button colour, the processor boost mode, the temperature limit, the
memory profile and the crash helper. The setup program has not been tried on a normal PC.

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
2. Right-click the icon next to the clock and choose Exit.
3. Open the old AlienFan app again. You can then tick "Restore power mode" and pick your own mode
   again, if you want to.

Uninstall
---------
1. Turn control off. Right-click the icon next to the clock and choose Exit.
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

You should see "DONE". To remove such a copy, turn control off, choose Exit from the icon next to
the clock, then run this in "Terminal (Admin)":

    powershell -ExecutionPolicy Bypass -File "$env:ProgramFiles\Alienware Tools\uninstall.ps1"
