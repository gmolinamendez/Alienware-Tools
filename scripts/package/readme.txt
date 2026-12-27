Alienware Tools (preview)
=========================

An unofficial project, not from Dell. This is a test version.

It runs as administrator, because reading temperatures and fan speeds needs it, and it starts
read-only: it changes nothing until control is turned on in the app.

Install
-------
1. Unzip the whole folder.
2. Right-click Start, open "Terminal (Admin)", go into the folder and run:
     powershell -ExecutionPolicy Bypass -File .\install.ps1
3. Start "Alienware Tools (preview)" from the Start menu. Windows asks for administrator rights.

Before the first start, close the old AlienFan app the way the hardware test plan describes.
Two programs must not control the fans at the same time.

Nothing is set to start with Windows.

Uninstall
---------
In an administrator terminal:
     powershell -ExecutionPolicy Bypass -File "$env:ProgramFiles\Alienware Tools\uninstall.ps1"
It asks before it removes your settings.
