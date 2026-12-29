**An unofficial project. It is not made, approved or supported by Dell.**

This is a preview for testing, with you at the computer. It is **not for everyday fan control**.

{UPDATES}

## What is new

- One setup program installs everything with a double-click.
- The four choices are on Overview too, with a short explanation of each.
- The processor boost mode, temperature limit and memory profile can be set on the Fans page.
- Full Gaming: one choice that runs the fans with G-Mode and raises the processor boost.
- An icon next to the clock, to control the app from there.
- The sensor lists open and close.
- "Use this profile": a kept profile can be applied.
- Plainer words on several pages.

## Install

1. Download `alienware-tools-setup.exe` below.
2. Double-click it. It is not signed, so Windows may show "Windows protected your PC", unknown
   publisher: click "More info", then "Run anyway", only for the file from this page.
3. Windows asks whether to allow changes. Click **Yes**.
4. Press **Install**, then **Finish** with "Open Alienware Tools" ticked.

You should see the app window, with "Read-only" at the bottom right. Later, open it from the Start
menu.

## If it crashes while it controls the fans

A small helper gives the fans back if the app crashes or is killed while Maximum fans or fan curves
run. **It has been tried only with made-up data.** If the fans do not calm down within a minute:
**open the old AlienFan app, or restart the computer.** In Task Manager never use "End process tree"
on this app, because that ends the helper too.

**Turn control off before you close the lid or let the computer sleep.**

## What works

- Reading temperatures, fan speeds and the current power mode.
- After you turn control on: Quiet, Balanced, Maximum fans, the other power modes, and your own
  fan curves.
- After you turn control on: the processor boost mode, and, with Overclocking controls on in
  Settings, the temperature limit and the memory profile. The last two stay when control is turned
  off. After a crash the app does not put the boost mode back by itself: the Fans page offers it,
  with control on.
- Saving settings and keeping profiles. "Use this profile" sets its power mode and its fan
  choice, not its other settings.

It has been tested with made-up data. Only reading the values was tried on one Alienware m16 R1,
with the old tool, not with this app.

## What does not work yet

- Changing the lights.
- Starting with Windows, hotkeys and most other settings of the old app.

## Before every start

Two programs must not control the fans at the same time.

1. In the old AlienFan app, open Settings and untick "Restore power mode". The tick disappears.
2. In "Power mode", choose Level 160. It shows as selected.
3. In the same app choose "Exit" (not the X button). Its window and its icon next to the clock
   disappear.
4. If AlienRGB Control is open, choose "Exit" there too.

## Uninstall

1. Turn control off and close Alienware Tools. If it has an icon next to the clock, right-click it
   and choose Exit.
2. Open Windows Settings > Apps > Installed apps, find "Alienware Tools (preview)" and choose
   Uninstall.
3. It asks whether to remove your settings. "No" keeps them.

## The second way: the zip

Only if you cannot use the setup program. Download `alienware-tools-preview.zip`, right-click it
and choose "Extract All...". Then right-click the Start button, choose "Terminal (Admin)", and paste
these two lines, pressing Enter after each:

```
cd "$HOME\Downloads\alienware-tools-preview\Alienware Tools"
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

The README in that folder says how to remove such a copy.

## The files

Version {TAG}, built from commit {COMMIT}. The programs are not signed.

SHA-256 of `alienware-tools-setup.exe`:

```
{SETUP_SHA256}
```

SHA-256 of `alienware-tools-preview.zip`:

```
{ZIP_SHA256}
```

To compare a download: in the Downloads folder right-click an empty space, choose "Open in
Terminal", and run `(Get-FileHash .\alienware-tools-setup.exe).Hash` (or the zip's name).

The licences of everything in the package are in `LICENSE` and `THIRD-PARTY-NOTICES.txt`.
