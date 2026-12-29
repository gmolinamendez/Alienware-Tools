**An unofficial project. It is not made, approved or supported by Dell.**

This is a preview for testing, with you at the computer. It is **not for everyday fan control**.

{UPDATES}

## What is new

Since preview 2:

- Lighting: one colour and brightness for the lights, or off. The app asks first.
- Overview: lower cards, and a button that turns control on or off.
- Fans: less text, and a button that takes you to the sensor list.
- Profiles: "Use this profile" is easy to find.
- Settings: everything on one page.
- Plainer questions and messages: what will change, how to get back, and what to do when something
  fails.
- If something fails while the window is hidden, it opens on the page that says what is wrong.

## Install

1. Download `alienware-tools-setup.exe` below.
2. Double-click it. It is not signed, so Windows may show "Windows protected your PC", unknown
   publisher: click "More info", then "Run anyway", only for the file from this page.
3. Windows asks whether to allow changes. Click **Yes**.
4. Press **Install**, then **Finish** with "Open Alienware Tools" ticked.

You should see the app window, with "Fan control off" at the bottom right. Later, open it from the Start
menu.

## Coming from an older preview

1. In the old copy, turn control off.
2. Close it. In preview 2 right-click the icon next to the clock and choose **Exit**: the X only
   hides it. In preview 1 close the window.
3. Run the setup program. It installs over the old copy. Your settings stay.

Preview 1 cannot read settings saved by this version.

## Closing the app

The X keeps the app running next to the clock. **To close it completely, right-click the icon and
choose Exit.** In Settings you can change what the X does.

## The first time with Full Gaming

Read "Before every start" below first.

1. Plug the computer in, and stay at it.
2. Turn control on.
3. Press **Full Gaming** and confirm. Listen and look: the fans should really go up.
4. Press **Balanced** and confirm. Listen and look: the fans should calm down.

If **Balanced** is grey, press **Turn control off** instead. If the fans stay loud, press the G-Mode
key on the keyboard. If that does not help, restart the computer.

## If it crashes while it controls the fans

A small helper gives the fans back if the app crashes or is killed while Maximum fans or fan curves
run. **It has been tried only with made-up data.** If the fans do not calm down within a minute:
**open the old AlienFan app, or restart the computer.** In Task Manager never use "End process tree"
on this app, because that ends the helper too.

**The helper does not cover Full Gaming.** If the app crashes or is killed while Full Gaming is on,
the fans may stay at full speed: restart the computer. The processor boost may also stay raised: the
Fans page offers to put it back, with control on.

**Turn control off before you close the lid or let the computer sleep.**

## What works

- Reading temperatures, fan speeds and the current power mode.
- After you turn control on: Quiet, Balanced, Full Gaming, Maximum fans and Custom, where you
  pick a power mode and make your own fan curves. Full Gaming needs a computer with G-Mode, and
  raises the processor boost only when plugged in.
- After you turn control on: the processor boost mode, and, with Overclocking controls on in
  Settings, the temperature limit and the memory profile. The last two stay when control is turned
  off. After a crash the app does not put the boost mode back by itself: the Fans page offers it,
  with control on.
- One colour and brightness for the lights, on the Lighting page. The app asks first. It cannot
  read the old colours, so it cannot put them back. Change lights leaves the power button light as
  it is. It includes the m16 R1's one-zone keyboard; other keyboards may not change. That keyboard
  light was found in a separate live test, but changing it from the app was not tried yet.
- Where the app knows the power button, as on the m16 R1, its colour: one for plugged in and one
  for battery. It stays in the laptop, is also used for charging, sleep and low battery, and the
  app asks every time. The button may change between the two colours; for one steady colour,
  choose the same colour twice. Saving it has not been tried on a real laptop yet.
- Saving settings and keeping profiles. "Use this profile" sets its power mode and its fan
  choice, not its other settings.

## What was tried on a real computer

With preview 1, on one Alienware m16 R1, reading the values and Maximum fans worked.
With preview 3, on the same laptop, Change lights changed the lid logo and both ring lights.

Everything newer ran only on made-up data: Full Gaming, the icon next to the clock,
"Use this profile", saving the power button colour, the processor boost mode, the temperature limit, the
memory profile and the crash helper. The setup program has not been tried on a normal PC.

## What does not work yet

- Light effects, and a colour for each light.
- Starting with Windows, hotkeys and most other settings of the old app.

## Before every start

Two programs must not control the fans at the same time.

1. In the old AlienFan app, open Settings and untick "Restore power mode". The tick disappears.
2. In "Power mode", choose Level 160. It shows as selected.
3. In the same app choose "Exit" (not the X button). Its window and its icon next to the clock
   disappear.
4. If AlienRGB Control is open, choose "Exit" there too.

## Uninstall

1. Turn control off. Right-click the icon next to the clock and choose Exit.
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

The README in that folder says how to remove such a copy. Turn control off and choose Exit first.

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
