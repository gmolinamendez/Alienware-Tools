Alienware Tools (preview)
=========================

An unofficial project, not from Dell. This is a test version.

IMPORTANT
---------
Use it for testing with you at the computer, not for everyday fan control. The helper that gives
the fans back after a crash is not in yet. If the app crashes or is killed while Maximum fans or
fan curves run: open the old AlienFan app at once, or restart the computer.

It runs as administrator, because reading temperatures and fan speeds needs it, and it starts
read-only: it changes nothing until control is turned on in the app.

Install
-------
1. Unzip the whole folder.
2. Right-click Start, open "Terminal (Admin)", go into the folder and run:
     powershell -ExecutionPolicy Bypass -File .\install.ps1

Before every start
------------------
Two programs must not control the fans at the same time. In this order:
1. In the old AlienFan app: Settings, untick "Restore power mode".
2. In "Power mode", choose Level 160.
3. Close it with Exit.
4. Close the old lights app (AlienRGB Control) too, with Exit.

Then start "Alienware Tools (preview)" from the Start menu. Windows asks for administrator rights.
Nothing is set to start with Windows.

When you are done
-----------------
Close this app and open the old AlienFan app again. You can then tick "Restore power mode" and
pick your own mode again, if you want to.

Uninstall
---------
In an administrator terminal:
     powershell -ExecutionPolicy Bypass -File "$env:ProgramFiles\Alienware Tools\uninstall.ps1"
It asks before it removes your settings.
