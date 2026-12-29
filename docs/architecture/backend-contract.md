# Alienware-Tools C++ Backend Contract

> **Scope & Provenance:** Authoritative source-level specification of the upstream C/C++ backend (`alienfan-tools/`, `alienrgb-cli/`, `AlienRGB-SDK/`, `Common/`, `RegHelperLib/`, and shared LightFX wrapper `alien-LFX/` used by `alienrgb-cli`) at commit `972ae7f`. All claims, formats, and error strings are verified directly from C/C++ and MSBuild `.vcxproj` source without executing vendor CLIs on live hardware.

---

## 1. Architecture & Subprocess Contract Overview

The upstream C++ codebase exposes two command-line executables and two static C++ SDK layers:

| Component | Binary / Library | Default Transport (`Release` / `Debug`) | Legacy / Optional Transport | UAC Manifest | Source Entry |
|---|---|---|---|---|---|
| Fan & thermal CLI | `alienfan-cli.exe` (`v10.2.0`) | `alienfan-SDK_v2`: WMI `ROOT\WMI` (`AWCCWmiMethodFunction`), Storage WMI, LibreHardwareMonitor WMI, `PowrProf.dll` | `alienfan-SDK` (`Release_V1` / `Debug_V1`): kernel driver `HwAcc.sys` (`\\?\GLOBALROOT\Device\HWACC0`) loaded via `kdl.dll` | `RequireAdministrator` | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:149-378`, `alienfan-tools/alienfan-cli/alienfan-tools.vcxproj:202,216,243,271,299,327,354,380,406,432,442-450` |
| RGB lighting CLI | `alienrgb-cli.exe` (`v10.2.1`) | `AlienRGB_SDK_noACPI`: Windows SetupAPI + `hid.dll` (`HidD_SetOutputReport`, `HidD_SetFeature`, `WriteFile`/`ReadFile`) | `alien-LFX` (`LightFX.dll` dynamic `LoadLibrary`) when `highlevel` selected or no USB HID device found | `asInvoker` (standard user) | `alienrgb-cli/alienrgb-cli.cpp:105-411`, `alienrgb-cli/alienrgb-cli.vcxproj:106-260` |
| Shared registry helpers | `RegHelperLib.lib` | Win32 Registry (`RegEnumValue` wrapper + string reader that accepts values with or without a trailing NUL) | — | — | `RegHelperLib/RegHelperLib.h:7-8`, `RegHelperLib/RegHelperLib.cpp:3-24` |
| Shared GUI/service helpers | `Common.lib` | `AWCCService` / `DellClientManagementService` / `DellTechHub` SCM stop-start, Task Scheduler, DPI registry, SRWLOCK, polling thread | — | — | `Common/common.h:15-32`, `Common/Common.cpp:67-209`, `Common/CustomMutex.cpp:3-33`, `Common/ThreadHelper.cpp:5-45` |

### Critical Cross-CLI Subprocess Rules for Rust Parsers

1. **Exit codes are always `0`:** Neither `alienfan-cli` (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:378`, implicit `return 0;`) nor `alienrgb-cli` (`alienrgb-cli/alienrgb-cli.cpp:111,410`, explicit `return 0;`) ever returns a non-zero exit code for unsupported hardware, bad arguments, unknown commands, or failed WMI/HID calls. Non-zero exit statuses only occur if Windows kills or crashes the process (for example, `STATUS_ACCESS_VIOLATION`, `STATUS_INTEGER_DIVIDE_BY_ZERO`, or `CTRL+C`).
2. **All output goes to `stdout`:** Both CLIs use `printf` / `wprintf` exclusively (`stderr` is never written). Every failure must be detected by parsing `stdout` lines (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:30,34,171,220,229,248,312,324,361`; `alienrgb-cli/alienrgb-cli.cpp:56,392,398,405`).
3. **Missing trailing newlines on terminal tokens:**
   - `alienfan-cli setxmp=<level>` prints `XMP switch locked` **without** `\n` on failure (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:324`).
   - `alienrgb-cli` prints `Done.` **without** `\n` after completing its command loop (`alienrgb-cli/alienrgb-cli.cpp:402`), and `printUsage()` ends with `Modes: 1 - global, 2 - keypress.` **without** `\n` (`alienrgb-cli/alienrgb-cli.cpp:48`).
   - `alienrgb-cli probe` prints `Do you want to set devices and lights names?` **without** `\n` and immediately blocks on `gets_s` reading `stdin` (`alienrgb-cli/alienrgb-cli.cpp:327-329`).
4. **Argument tokenization (`command=arg0,arg1,...`):**
   - Both CLIs iterate `argv[1..argc-1]`, split each argument on the first `'='` into `command` and comma-delimited substrings, and convert every comma token with `atoi(str.c_str())` (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:180-191`, `alienrgb-cli/alienrgb-cli.cpp:135-145`).
   - Because `atoi` returns `0` on non-numeric text without reporting errors, `rpm=abc` silently parses as `rpm=0`, and negative or overflowing integers wrap when cast to `byte` (`u8`).

---

## 2. `alienfan-cli` Command Reference & Read/Write Classification

### 2.1 Startup Banner & Argument Validation Mechanics

On every invocation (even with no arguments), `alienfan-cli` executes:

1. Global `AlienFan_SDK::Control acpi;` and `ConfigFan fan_conf;` constructors run before `main()` (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:21-22`):
   - `Control::Control()` initializes COM (`COINIT_MULTITHREADED`) and connects to `ROOT\WMI`, `ROOT\Microsoft\Windows\Storage\Providers_v2`, and `ROOT\LibreHardwareMonitor` in SDK v2 (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:12-39`), or opens `\\?\GLOBALROOT\Device\HWACC0` / loads `HwAcc.sys` via `kdl.dll` in SDK v1 (`alienfan-tools/alienfan-SDK/alienfan-SDK.cpp:14-100`).
   - `ConfigFan::ConfigFan()` opens/creates `HKCU\SOFTWARE\Alienfan` (`KEY_ALL_ACCESS`) and loads saved settings, sensor names, power names, and overboost scales (`alienfan-tools/alienfan-shared/ConfigFan.cpp:6-14`).
2. `main()` prints `AlienFan-CLI v10.2.0\n` (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:151`).
   - **Debug build hazard:** `alienfan-SDK_v2.vcxproj` defines `_TRACE_` in `Debug|x64` and `Debug|Win32` (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK_v2.vcxproj:174,194`), causing `Control::Control()` and `Probe()` to emit `WMI activation started.\n` **before** `AlienFan-CLI v10.2.0\n` and multiple trace lines before `Supported hardware...` (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:15,127,131,147,151,156,165,170,188,196,203,212,118`). `Release` builds omit `_TRACE_`.
3. `acpi.Probe(fan_conf.diskSensors)` runs (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:155`):
   - **If `true`:** allocates `new AlienFan_SDK::Lights(&acpi)` (`#undef NOLIGHTS` is hardcoded at `alienfan-tools/alienfan-cli/alienfan-cli.cpp:12`, overriding `NOLIGHTS` in `Win32`/`Release x86` `.vcxproj` configs) and prints:
     ```text
     Supported hardware (<systemID>) detected, <F> fans, <S> sensors, <P> power states[, G-Mode][, TCC][, XMP][, Lights].
     ```
     (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:159-168`).
   - **If `false`:** prints either `Hardware not compatible.\n` (`!acpi.isAlienware`) or `Alienware system, Hardware not compatible.\n` (`acpi.isAlienware == true`) (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:171`).
   - **Fallthrough quirk on incompatible hardware:** `main()` does **not** return when `Probe()` fails; if `argc >= 2`, it still executes every CLI command against empty `fans`, `sensors`, and `powers` vectors (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:175-373`) and several of them crash. `unlock`, `getpower` (a read) and `setover` reach `CallWMIMethod`, where `sysType` is an unsigned byte, so `sysType >= 0` is always true and `m_InParamaters->Put` is called on `NULL` (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:59-67`, `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.h:49,57`). `setcolor` and `setbrightness` dereference the `NULL` `lights` pointer (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:153,157,286,290`). `rpm`, `maxrpm`, `percent`, `temp`, `getfans` and `setfans` loop over empty vectors; `gmode`, `setpower`, `setgmode`, `gettcc`, `settcc`, `getxmp` and `setxmp` stop before any WMI call. `setperf` does not depend on the probe and still writes the OS power plan. This describes SDK v2; SDK v1 was not checked for these crashes.
4. **`CheckArgs(minArgs, maxZeroArg, print)` quirks (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:28-38`):**
   - Only checks `args.size() >= minArgs` and `0 <= args[0].num < maxZeroArg` (upper bound is **exclusive**: `[0 .. maxZeroArg - 1]`). Arguments `args[1..]` are **never** range-checked by `CheckArgs`.
   - When `args[0].num` is out of range, line 34 prints `%s: Incorrect argument value %d (should be in [0..%zd])\n` even when `print == false` (affecting `getfans` and `setover`).
   - **Double-error fallthrough in SDK v2:** Commands written as `if (command == "X" && CheckArgs(...))` (`setpower`, `setperf`, `setfans`, `setgmode`, `setcolor`, `setbrightness`, `settcc`, `setxmp`, `dump`) do not `continue` when `CheckArgs` or capability guards fail; execution falls through to line 361 and **also** prints `Unknown command - <X>, run without parameters for help.\n` (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:227-361`). In SDK v1 (`ALIENFAN_SDK_V1`), line 361 is compiled out, so unknown commands print nothing (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:301,361-371`).

### 2.2 Complete `alienfan-cli` Command Table

All 21 implemented commands (20 listed in `Usage()` at `alienfan-tools/alienfan-cli/alienfan-cli.cpp:117-147` plus `dump`, which `Usage()` omits, at `alienfan-tools/alienfan-cli/alienfan-cli.cpp:327-333`) are detailed below. Exit code is `0` for all commands unless noted under crash conditions.

| Command & Syntax | Label | Arguments & Accepted Ranges | Stdout Format (Success) | Error / Edge-Case Stdout | Hardware / Firmware / OS Mutation & Risk | Citation |
|---|---|---|---|---|---|---|
| *(no args)* | **READ** | `argc < 2` (still runs `Probe()`) | Banner + probe line + `Usage()` help block | Probe failure line + `Usage()` | **Read-only** hardware probe (creates `HKCU\SOFTWARE\Alienfan` keys if absent via `RegCreateKeyEx`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:117-178` |
| `rpm[=fanID]` | **READ** | Optional `fanID`: `0 .. fans.size()-1`. Out-of-range `fanID` prints nothing. | `Fan[ CPU\| GPU] <idx> RPM: <rpm>\n` per matched fan (`PrintFanType`). | Prints `<rpm>` as `-1` if WMI/ACPI call fails. | **Read-only.** Queries WMI `Thermal_Information`/`GetThermalInfo2` sub `5` (v2) or ACPI `WMAX` `0x14, 5` (v1). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:107-115,192-197`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:239-241` |
| `maxrpm[=fanID]` | **READ** | Optional `fanID`: `0 .. fans.size()-1`. Out-of-range prints nothing. | `Fan[ CPU\| GPU] <idx> Max. RPM: <rpm>\n` per matched fan. | Prints `-1` on WMI/ACPI failure. | **Read-only.** Queries BIOS max RPM via sub `9` (`getMaxRPM`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:198-203`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:242-245` |
| `percent[=fanID]` | **READ** | Optional `fanID`: `0 .. fans.size()-1`. Out-of-range prints nothing. | `Fan[ CPU\| GPU] <idx> Percent: <pct>\n` computed as `(GetFanRPM(i) * 100) / (boosts[i].maxRPM ? boosts[i].maxRPM : GetMaxRPM(i))`. | **Crash hazard:** integer divide-by-zero if both `boosts[i].maxRPM == 0` and `GetMaxRPM(i) == 0`; if `GetFanRPM` returns `-1` the result truncates to `0`; if `GetMaxRPM` returns `-1` without a calibrated value the result is negative. | **Read-only.** Does not call SDK `GetFanPercent` (sub `6`); computes ratio from RPM and max RPM. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:204-211` |
| `temp[=sensorID]` | **READ** | Optional `sensorID`: `0 .. sensors.size()-1`. Out-of-range prints nothing. | `<SensorName>: <degC>\n` per matched sensor. | For AWCC sensors in v2, prints `-1` on read failure or a value `> 150` °C; other sensor types are not checked. | **Read-only.** Queries AWCC WMI sub `4` or cached WMI Refresher snapshot (ESIF/SSD/OHM) in v2; AWCC/EC `SEN*._TMP`/ECDV in v1. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:212-218`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:255-272` |
| `unlock` | **WRITE** | None (extra `=...` tokens ignored). | `Unlocked.\n` | `Unlock failed!\n` when `acpi.SetPower(0) < 0`. | **Firmware/EC write (`SetPower(0)`).** Switches EC thermal controller into manual mode (`0`). **Risk: Medium-High** — may disable automatic BIOS fan curves until a BIOS power preset is restored (inferred, not verified). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:219-222`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:273-278` |
| `gmode` | **READ** | None. | `G-mode is On\n` or `G-mode is Off\n` | Prints `G-mode is Off\n` when `!isGmode`; prints `On` if `isGmode && GetPower(true) < 0`. | **Read-only.** Checks `isGmode` and whether raw power mode equals `0xab` (or `< 0`; v1 also checks `WMAX` `0x25, 2`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:223-226`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:298-304` |
| `getpower` | **READ** | None. | `Power mode: <Name> (<rawHex>)\n` (lowercase hex without `0x`, e.g., `Power mode: Manual (0)` or `Power mode: Level 160 (a0)`). | `Power mode error.\n` when `acpi.GetPower(true) < 0`. | **Read-only.** Queries WMI sub `0x0b` (`Thermal_Information`, or `GetThermalInfo2` on `sysType == 1` desktops; v1 `0x14, 0x0b` / `0x14, 0x01`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:245-252`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:66,279-286` |
| `setpower=<modeIdx>` | **WRITE** | `<modeIdx>`: `0 .. powers.size()-1` (index into `acpi.powers[]`, **not** raw hex code). Validated by `CheckArgs(1, powers.size())`. | `Power mode set to <Name> (<rawHex>)\n` | `Power mode error.\n` if `SetPower < 0`; or `CheckArgs` error + v2 `Unknown command - setpower...`. | **Firmware/EC write (`Thermal_Control` / `SetThermalControl2` sub `1`).** Changes BIOS thermal/PL1/PL2 profile; non-zero modes override manual fan control. **Risk: Medium.** | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:227-233` |
| `setperf=<ac>,<dc>` | **WRITE** | `CheckArgs(2, 5)`: `ac` validated in `0..4`; **`dc` is NOT range-checked**! Modes: `0`=disabled, `1`=enabled, `2`=aggressive, `3`=efficient, `4`=efficient aggressive. | `CPU boost set to <ac>,<dc>\n` | `CheckArgs` error + v2 `Unknown command - setperf...` (Win32 `PowerWrite*` failures are unchecked). | **OS power policy write (`PowrProf.dll`).** Mutates active Windows Power Scheme subgroup `GUID_PROCESSOR_SETTINGS_SUBGROUP` setting `{be337238-0d82-4146-a960-4f3749d470c7}` for AC and DC. **Risk: Medium** (persistent OS power plan change). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:143,234-244` |
| `getfans[=[fanID,]<mode>]` | **READ** | Optional `fanID` (`0 .. fans.size()-1`) and/or `<mode>` (`raw` for raw EC byte; omitted/other for cooked `%`). | `Fan[ CPU\| GPU] <idx> boost: <val>\n` per fan. Cooked `<val> = (raw * 100) / max(boosts[i].maxBoost, 100)`. | If `args[0]` is out of `[0..fans.size()-1]` (and not `"raw"` when `fans.size() > 0`), `CheckArgs` prints `getfans: Incorrect argument value...` and **then prints all fans anyway**. If `GetFanBoost` returns `-1`, raw prints `-1` and cooked prints `-1` (scale `100`) or `0` (larger scale) (e.g., Aurora R7). | **Read-only.** Queries WMI sub `0x0c` (`getFanBoost`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:253-262`; `alienfan-tools/alienfan-shared/ConfigFan.cpp:160-162` |
| `setfans=<f0>[,<fN>][,raw]` | **WRITE** | Requires `>= fans.size()` args (`CheckArgs(fans.size(), 256)`). Only `f0` is checked in `0..255`; `f1..fN` cast to `byte` unchecked. `raw` counts towards the argument total, so with two fans `setfans=50,raw` passes the check and sends `0` to the second fan. Trailing `,raw` sends `args[i].num` directly; otherwise scaled `(args[i].num * GetFanScale(i)) / 100`. | `Fan[ CPU\| GPU] <idx> boost set: <inputArg>\n` for each fan where `SetFanBoost >= 0`. | Silent per fan if `SetFanBoost < 0`; `CheckArgs` error + v2 `Unknown command - setfans...` if arg check fails. | **Firmware/EC write (`Thermal_Control` / `SetThermalControl2` sub `2`).** Directly overrides fan boost targets (requires manual `unlock` mode on most BIOSes). **Risk: High** — setting `0` while unlocked under load can cause overheating; values `>100` engage overboost. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:263-268`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:252-254` |
| `setover[=fanID[,boost]]` | **WRITE** | Optional `fanID` (`0 .. fans.size()-1`; omitted = all fans); optional `boost` (`0..255`, defaults to `100` for full auto-search; if `< 2` args or invalid `fanID`, uses `100`). | Multi-line log with `\r` progress overwrites ending in `Final boost - <maxBoost>, <maxRPM> RPM\n\n` per fan. | **Crash/UB hazard:** if `oldMode = acpi.GetPower()` returns `-1` (e.g., G-Mode `0xab` active), `acpi.powers[oldMode]` at line 275 reads out-of-bounds memory! | **Firmware/EC stress write + Registry write.** Killing the process mid-run leaves the last test boost and manual mode applied. Unlocks manual mode, loops `SetFanBoost` (`100+` binary search) with `Sleep(3000)` per RPM trend check (minutes per fan), writes `HKCU\SOFTWARE\Alienfan` (`Boost-<id>` + full `Save()`), restores old power mode. **Risk: Critical** — blocking multi-minute physical fan stress test. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:40-105,269-277` |
| `setgmode=<0\|1>` | **WRITE** | `<mode>` in `0..1` (`CheckArgs(1, 2)`); requires `acpi.isGmode == true`. | `G-mode On\n` or `G-mode Off\n` | If `!acpi.isGmode` or bad arg: falls through to v2 `Unknown command - setgmode...`. | **Firmware/EC write.** When `1`: calls `SetPower(0xab)` + WMI `GameShiftStatus(sub=1, arg1=1)` (v1 tries `\_SB.PCI0.LPC0.EC0._Q14` first). When `0`: disables GameShift and restores `acpi.powers[fan_conf.prof.powerStage]` without a bounds check on the registry value. **Risk: High** — expected to force full fan speed and maximum thermal/power tables (inferred, not verified). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:278-284`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:288-296`; `alienfan-tools/alienfan-SDK/alienfan-SDK.cpp:413-423` |
| `setcolor=<id>,r,g,b` | **WRITE** | Requires `lights->isActivated` and `CheckArgs(4, 255)`: `id` (bitmask) in **`0..254`** (`255` rejected by exclusive bound!), `r,g,b` cast to `byte` (`0..255`). | `SetColor result <0\|1>.\n` | If `!lights->isActivated` or bad args: falls through to v2 `Unknown command - setcolor...`. | **Firmware/WMI/ACPI LED write (Aurora R6/R7).** Calls WMI `Set24BitsLEDColor` with `{id,0,0,0,b,g,r,0xff}` (`save=false`) in v2, or ACPI `\_SB.AMW1.ICPC` + `SETC` in v1 (v1 omits `RCPC` `Update()`!). **Risk: Low-Medium.** | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:286-289`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:398-401`; `alienfan-tools/alienfan-SDK/alienfan-SDK.cpp:518-533` |
| `setbrightness=<br>` | **WRITE** | Requires `lights->isActivated` and `CheckArgs(1, 15)`: **off-by-one bug** restricts `<br>` to **`0..14`** even though `Usage()` documents `0..15`! | `SetBrightness result <0\|1>.\n` | Passing `15` prints `setbrightness: Incorrect argument value 15 (should be in [0..14])\n` + v2 `Unknown command...`. | **Firmware/WMI/ACPI LED write (Aurora R6/R7).** Calls WMI `LEDBrightness` (v2) or ACPI `\_SB.AMW1.SETB(mode, 1)` (v1). **Risk: Low-Medium.** | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:146,290-293`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:392-396` |
| `toggledisk` | **WRITE (Config)** | None. | `Disk sensors ON\n` or `Disk sensors OFF\n` | None. | **Registry write only.** Flips `fan_conf.diskSensors` and calls `fan_conf.Save()`, rewriting `HKCU\SOFTWARE\Alienfan` (including `RegDeleteTree` + recreate of `Sensors`). Takes effect on next CLI process start. **Risk: Low.** | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:295-300`; `alienfan-tools/alienfan-shared/ConfigFan.cpp:97-140` |
| `gettcc` *(SDK v2 only)* | **READ** | None (`#ifndef ALIENFAN_SDK_V1`). | `Current TCC is <degC> (max <maxTCC>)\n` (`<degC> = maxTCC - curOffset`). | If `!acpi.isTcc`, prints `Current TCC is -1 (max 0)`: `GetTCC()` returns `-1`, and `maxTCC` is zero because `acpi` is a global object (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:21`). | **Read-only.** Calls WMI `TccControl` sub `3` (`getCurrentOffset`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:301-305`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.h:64`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:306-313` |
| `settcc=<level>` *(SDK v2 only)* | **WRITE** | `<level>` in °C: `CheckArgs(1, 255)` (`0..254`), then enforces `level <= maxTCC && maxTCC - level <= maxOffset` (`[maxTCC - maxOffset .. maxTCC]`, e.g., `[85..100]`). | `Current TCC set to <level>\n` (note: `acpi.SetTCC` return code is not checked). | Out-of-window value prints `Incorrect TCC value - should be in [<min>..<max>]\n` (does not fall through). If `!isTcc`, `maxTCC`/`maxOffset` are zero: `settcc=0` prints `Current TCC set to 0` without writing, and other values print `[0..0]`. | **Firmware/BIOS write (`TccControl` sub `4`).** Sets CPU TJMax thermal throttle offset (`maxTCC - level`) in firmware. **Risk: High** — modifies CPU thermal throttling threshold. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:306-315`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:315-322` |
| `getxmp` *(SDK v2 only)* | **READ** | None (`#ifndef ALIENFAN_SDK_V1`). | `Current XMP profile is <val>\n` (`0`..`2`, or `-1` if `!isXMP`). | Prints `-1` when `!acpi.isXMP`. | **Read-only.** Calls WMI `MemoryOCControl` sub `2` (`getXMP`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:316-319`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:324-328` |
| `setxmp=<level>` *(SDK v2 only)* | **WRITE** | `<level>` in `0..2` (`CheckArgs(1, 3)`). | `XMP profile set to <level>\n` when `acpi.SetXMP(level) == 0`. | `XMP switch locked` (**no trailing `\n`**) when `SetXMP` returns non-zero or `!isXMP`; `CheckArgs` error + `Unknown command...` if `<level> > 2`. | **Firmware/NVRAM write (`MemoryOCControl` sub `3`).** Changes BIOS RAM XMP overclocking profile. **Risk: Critical** — unstable memory timings/voltage can prevent POST/boot and require CMOS reset. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:320-326`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:330-337` |
| `dump` *(SDK v2 only, not in `Usage()`)* | **READ** | None; requires `acpi.isAlienware == true` (`#ifndef ALIENFAN_SDK_V1`). Omitted from `Usage()`. | `Names:\n<CIM/MOF text of AWCCWmiMethodFunction>\n` (`wprintf`). | Falls through to `Unknown command - dump...` if `!acpi.isAlienware`. Leaks `BSTR name` (minor, short-lived CLI). | **Read-only.** Calls `IWbemClassObject::GetObjectText(0, &name)` on `AWCCWmiMethodFunction`. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:327-333` |

**Unimplemented / Dead Commands in `alienfan-cli`:**
- `setgpu=<value>`: Documented in `Doc/alienfan-cli.md:15`, **not implemented** in `alienfan-cli.cpp` (`Control::SetGPU` is commented out at `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.h:111` and `alienfan-tools/alienfan-SDK/alienfan-SDK.cpp:406-411`). Invoking it prints `Unknown command - setgpu, run without parameters for help.\n`.
- `probe`, `test`, `getcharge`, `setcharge`: Commented out in `alienfan-tools/alienfan-cli/alienfan-cli.cpp:334-359,363-370`.

---

## 3. `alienrgb-cli` Command Reference & Read/Write Classification

### 3.1 Startup Sequence & Backend Selection (`devType`)

1. Always prints `alienrgb-cli v10.2.1\n` first (`alienrgb-cli/alienrgb-cli.cpp:107`).
2. If `argc < 2`, prints `printUsage()` (whose header text says `Usage: alienfx-cli [command=option,option,option] ... [loop]`) and exits `0` **without** touching registry, USB HID, or `LightFX.dll` (`alienrgb-cli/alienrgb-cli.cpp:36-49,108-112`).
3. If `argc >= 2` (`alienrgb-cli/alienrgb-cli.cpp:114-132`):
   - `afx_map.LoadMappings()` reads `HKCU\SOFTWARE\Alienfx_SDK` (creating the key with `KEY_ALL_ACCESS` if absent) and pre-populates `afx_map.fxdevs`, `groups`, and `grids` (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1067-1126`).
   - `afx_map.AlienFXEnumDevices()` scans active `GUID_DEVINTERFACE_HID` USB interfaces (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:948-991`). Because `alienrgb-cli.vcxproj:257` links `AlienRGB_SDK_noACPI.vcxproj` (`NOACPILIGHTS`) and passes `acc = NULL`, ACPI v0 lights (`Aurora R6/R7`) are **never** enumerated by `alienrgb-cli`.
   - Calls `lfxUtil.InitLFX()` (`LoadLibrary("LightFX.dll")` + `LFX_Initialize()`, `alien-LFX/LFXUtil.cpp:39-78`):
     - If `InitLFX() == -1` (initialized with `>= 1` LightFX device), sets `have_high = true`, `devType = 0`, prints `Dell API ready`.
     - Otherwise prints `Dell API not found` (`devType` stays `-1`).
   - If `afx_map.activeDevices > 0`, sets `devType = 1` (**low-level USB HID overrides Dell LightFX by default**), and prints `, <activeDevices> low-level devices found.\n`.
   - If `devType < 0` (neither LightFX nor active low-level USB HID device found), prints `Light devices not found, exiting!\n` and exits `0` (`alienrgb-cli/alienrgb-cli.cpp:134,404-405,410`).
   - Otherwise processes `argv[1..argc-1]` and prints `Done.` (no newline) at completion (`alienrgb-cli/alienrgb-cli.cpp:135-402`).

### 3.2 Action & Zone Parsing Rules (`ParseActions` & `GetZoneCode`)

- **`GetZoneCode(ARG)` (`alienrgb-cli/alienrgb-cli.cpp:24-34`, `alienrgb-cli/Consts.h:25-32`, `alien-LFX/LFXDecl.h:166-172`):**
  - Low-level (`devType == 1`): returns `arg.num | 0x10000` (matches `Afx_group::gid` in `HKCU\SOFTWARE\Alienfx_SDK\Group<gid>`).
  - High-level (`devType == 0`): maps `"left"` -> `0x01249249`, `"right"` -> `0x04924924`, `"top"` -> `0x070381C0`, `"bottom"` -> `0x001C0E07`, `"front"` -> `0x000001FF`, `"rear"` -> `0x07FC0000`; `"all"` or any unknown string -> `LFX_ALL` (`0x07FFFFFF`).
- **`ParseActions(args, startPos)` (`alienrgb-cli/alienrgb-cli.cpp:82-103`, `alienrgb-cli/Consts.h:34-40`):**
  - Reads groups from `startPos` while `argPos + 2 < args->size()`. If `argPos + 3 < args->size()`, treats `args[argPos].str` as an action name (`"pulse"`, `"morph"`, `"breath"`, `"spectrum"`, `"rainbow"`; `"color"` or any unrecognized token stays `AlienFX_A_Color = 0` / `LFX_ACTION_COLOR = 3`) and consumes `r, g, b` from the next three tokens.
  - Note: in high-level LightFX mode, `"breath"`, `"spectrum"`, and `"rainbow"` all map to `LFX_ACTION_MORPH` (`alienrgb-cli/Consts.h:37-39`).
  - Uses current globals `sleepy` (default `5`) for `Afx_action::time` and `longer` (default `5`) for `Afx_action::tempo` (`alienrgb-cli/alienrgb-cli.cpp:21,94`; note the variable names are swapped relative to struct field names `time` and `tempo` in `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.h:85-90`!).
  - If `< 2` action phases were parsed and the first phase is not static `Color`, automatically appends a second phase `{ type, sleepy, longer, 0, 0, 0 }` (black) so 2-color morph/pulse hardware blocks have an endpoint (`alienrgb-cli/alienrgb-cli.cpp:100-101`).

### 3.3 Complete `alienrgb-cli` Command Table

> **Success output does not prove a write.** When LightFX initialised, `Update()` calls `lfxUtil.Update()` and skips `UpdateColors()` even while `devType == 1` (`alienrgb-cli/alienrgb-cli.cpp:66-72`). `setall`, `setone`, `setzone`, `setaction` and `setzoneaction` then send no commit packet on APIv2 to APIv5 (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:331-356`), except where `SetMultiColor` commits internally for more than 26 APIv4 lights (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:412-420`), and the CLI still prints `Done.`. The effect on hardware is unverified.
>
> On APIv4 a write can also block with no time limit: `Reset()` and `SetPowerAction()` wait in `while (!IsDeviceReady())` (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:844-859,883-896`).

Every entry in `commands[]` (`alienrgb-cli/Consts.h:60-76`, 15 commands total; enum `COMMANDS` skips integer `7`, `Consts.h:42-58`) is listed below. Exit code is always `0` unless a noted null/OOB crash occurs.

| Command & Syntax (`Consts.h`) | `minArgs` | Label | Arguments & Accepted Ranges | Stdout Format | Error / Crash / Edge-Case Behavior | Hardware / Firmware Mutation & Risk | Citation |
|---|---|---|---|---|---|---|---|
| *(no args)* | — | **READ** | `argc < 2` | `alienrgb-cli v10.2.1\n` + `Usage: alienfx-cli ...` block (no trailing `\n`). | Does not probe hardware. | **None.** | `alienrgb-cli/alienrgb-cli.cpp:36-49,107-112` |
| `setall=r,g,b` | `3` | **WRITE** | `r,g,b`: `0..255` (`byte`). | *(silent; `Done.` at exit)* | `setall: Incorrect arguments count (at least 3 needed)\n` if `< 3` args. Changes no light color in low-level if `HKCU\SOFTWARE\Alienfx_SDK` has no mapped lights. **Null-deref crash** if `fxdevs` contains an unplugged registry device (`dev == NULL`). | **Volatile LED write.** Sets all non-power-button mapped lights (`!(flags & 1)`) via USB HID (`SetMultiColor` + `UpdateColors`) or `LFX_Light(LFX_ALL, ...)` + `LFX_Update()`. **Risk: Low-Medium.** | `alienrgb-cli/Consts.h:61`; `alienrgb-cli/alienrgb-cli.cpp:66-72,147-163` |
| `setone=dev,light,r,g,b` | `5` | **WRITE** | `dev`: `0 .. fxdevs.size()-1` (or LFX dev idx); `light`: `0..255`; `r,g,b`: `0..255`. | *(silent)* | Out-of-range `dev` silently ignored (still calls `Update()`). **Null-deref crash** if `fxdevs[dev].dev == NULL`, and `Update()` crashes if **any** registry device is unplugged and LightFX is absent. Works without registry light mappings on present devices. | **Volatile LED write.** Sends per-light color report via USB HID (`SetAction` + `UpdateColors`; on APIv2/v3 a static color is never sent, `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:562-611`) or `LFX_SetLightColor` + `LFX_Update`. **Risk: Low-Medium.** | `alienrgb-cli/Consts.h:62`; `alienrgb-cli/alienrgb-cli.cpp:164-176` |
| `setzone=zone,r,g,b` | `4` | **WRITE** | `zone`: integer group ID (`0..65535`, ORed with `0x10000`) in low-level, or `left\|right\|top\|bottom\|front\|rear\|all` in high-level; `r,g,b`: `0..255`. | *(silent)* | Unknown low-level group ID silently no-ops; unknown high-level zone name defaults to `LFX_ALL`. **Null-deref crash** if any `fxdevs[j].dev == NULL`. | **Volatile LED write.** Updates all lights in group (`i->did == j->pid`) via USB HID or `LFX_Light`. **Risk: Low-Medium.** | `alienrgb-cli/Consts.h:63`; `alienrgb-cli/alienrgb-cli.cpp:24-34,177-196` |
| `setaction=dev,light,action,r,g,b[,action,r,g,b...]` | `6` | **WRITE** | `dev`: `0 .. fxdevs.size()-1`; `light`: `0..255`; 1..9 `(action,r,g,b)` tuples (`color\|pulse\|morph\|breath\|spectrum\|rainbow`, `0..255`). | *(silent)* | Out-of-range `dev` ignored. APIv5 ignores `action` type (static RGB only); APIv2/v3/v6/v8 use only first and last phase; APIv4 supports multi-phase chains. | **Volatile LED effect write.** Programs hardware effect packet via USB HID (`SetAction` + `UpdateColors`) or `LFX_SetLightActionColorEx`. **Risk: Low-Medium.** | `alienrgb-cli/Consts.h:64`; `alienrgb-cli/alienrgb-cli.cpp:197-209`; `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:521-611` |
| `setzoneaction=zone,action,r,g,b[,action,r,g,b...]` | `5` | **WRITE** | `zone`: group ID (low-level) or zone name (high-level); 1..9 `(action,r,g,b)` tuples. *(Enum name is `setzoneact`, CLI token is `setzoneaction`.)* | *(silent)* | Unknown low-level group ID ignored. On APIv2/v3 a static `color` action is never sent (see `setone`). Note: `Doc/alienrgb-cli.md:20` has a typo double-comma `setzoneaction=<zone>,,<action>...`; actual parser requires single comma. | **Volatile LED effect write.** Applies `SetAction` to each light in group (low-level) or `LFX_ActionColorEx` (high-level) + `Update()`. **Risk: Low-Medium.** | `alienrgb-cli/Consts.h:65`; `alienrgb-cli/alienrgb-cli.cpp:210-230` |
| `setpower=dev,light,r,g,b,r2,g2,b2` | `8` | **WRITE (Persistent MCU)** | `dev`: `0 .. fxdevs.size()-1` (**UNCHECKED!**); `light`: `0..255`; `r,g,b` (AC color `0..255`); `r2,g2,b2` (DC/battery color `0..255`). Low-level APIv2/v3/v4 only. | *(silent)* | **Out-of-bounds crash** if `dev < 0` or `dev >= fxdevs.size()` (missing bounds check at line 238) or `fxdevs[dev].dev == NULL`. No-op in high-level or on APIv5–v8. Blocks up to ~10 s in `WaitForBusy()` on APIv4 (`PID != 0x0551`), then in `WaitForReady()` with no limit. | **Persistent AlienFX MCU flash/EEPROM write (`SetPowerAction`).** Programs 6 hardware power-state profiles (AC sleep, AC on, charging, DC sleep, DC on, battery critical: `0x5b..0x60` on v4; save blocks `2,5,6,7,8,9` + `COMMV1_save` on v2/v3). **Risk: High** — writes onboard controller memory; interruption can hang AlienFX MCU. | `alienrgb-cli/Consts.h:66`; `alienrgb-cli/alienrgb-cli.cpp:231-240`; `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:648-730,861-881` |
| `settempo=tempo[,length]` | `1` | **WRITE (State / LFX)** | `tempo`: `0..255` (stored in `sleepy`, sent to `LFX_SetTiming` in high-level, then divided `sleepy /= 50` -> `0..5` for subsequent low-level actions!); optional `length`: `0..255` (`longer`). | *(silent)* | Only affects commands appearing **after** `settempo` in the same CLI invocation (except high-level `LFX_SetTiming` + `LFX_Update`). | **In-process timing state** (low-level) or **LightFX timing update** (high-level). **Risk: Low.** | `alienrgb-cli/Consts.h:67`; `alienrgb-cli/alienrgb-cli.cpp:241-250` |
| `setdim=[dev,]br` | `1` | **WRITE** | 1-arg `setdim=<br>`: sets process-local `globalBright` (`0..255`). 2-arg `setdim=<dev>,<br>`: sets hardware brightness on `fxdevs[dev]` scaled by `globalBright` and `brightnessScale[version]`. | *(silent)* | In 1-arg low-level mode, `globalBright` is **unused** by `ParseActions` (scaling commented out at lines 95-97). In 2-arg mode, if `dev >= fxdevs.size()` or high-level active, falls into `else` and sets `globalBright = dev`! On APIv4, requires mapped lights in `HKCU\SOFTWARE\Alienfx_SDK` (`COMMV4_turnOn` takes explicit light ID list). | **Hardware brightness write** (`COMMV8_setBrightness`, `COMMV5_turnOnSet`, `COMMV4_turnOn`, `COMMV1_dim`; software-only scalar on v6/v7). `power=false` excludes power/indicator lights on v4/v2/v3. **Risk: Low-Medium.** | `alienrgb-cli/Consts.h:68`; `alienrgb-cli/alienrgb-cli.cpp:95-97,251-259`; `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:732-784` |
| `setglobal=dev,type,mode[,r,g,b[,r2,g2,b2]]` | `3` | **WRITE** | `dev`: `0 .. fxdevs.size()-1`; `type`: `0..11` (APIv5) or `0..19` (APIv8); `mode`: `1`=global/permanent, `2`=keypress (APIv8 only; ignored on v5); optional 1 or 2 RGB triplets (`0..255`; 0 triplets = spectrum `cmode=3`, 1 = `cmode=1`, 2 = `cmode=2`). | *(silent)* | Ignored in high-level, out-of-range `dev`, or non-v5/v8 devices. **Null-deref crash** if `fxdevs[dev].dev == NULL`. | **Whole-keyboard hardware effect write** (`COMMV5_setEffect` + `COMMV5_update` on Darfon v5; `COMMV8_effectReady` + `Sleep(20)` on Chicony v8). **Risk: Low-Medium.** | `alienrgb-cli/Consts.h:69`; `alienrgb-cli/alienrgb-cli.cpp:260-269`; `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:786-807` |
| `lowlevel` | `0` | **READ (Mode)** | None. | `USB Device selected\n` if `!fxdevs.empty()`, else silent. | Checks `fxdevs.size()` (includes inactive registry devices) rather than `activeDevices`! | **In-process mode switch (`devType = 1`).** **Risk: None.** | `alienrgb-cli/Consts.h:70`; `alienrgb-cli/alienrgb-cli.cpp:270-276` |
| `highlevel` | `0` | **READ (Mode)** | None. *(Note: `Doc/alienrgb-cli.md:4` misspells as `high-level` in prose; actual token is `highlevel`.)* | `Dell API selected\n` if `have_high`, else silent. | Silent no-op if `LightFX.dll` was not initialized. | **In-process mode switch (`devType = 0`).** **Risk: None.** | `alienrgb-cli/Consts.h:71`; `alienrgb-cli/alienrgb-cli.cpp:277-283` |
| `status` | `0` | **READ or LFX WRITE** *(see note)* | None. | Low-level: `Device #<idx> - <name>, VID#<dec>, PID#<dec>, <APIvN\|Inactive>, <L> lights[ (inactive)]\n`, `  Light ID#<id> - <name>[ (Power button)][ (Indicator)]\n`, `<G> zones:\n`, `  Zone #<gid16> (<L> lights) - <name>\n`. High-level: `Dell API version <ver> detected\n` (or `Old Dell API detected\n`), `Device #<idx> - <desc> (<Type>), <L> lights\n`, `  Light #<idx> - <desc>, Position (<x>,<y>,<z>), Color (<r>,<g>,<b>,<br>)\n`. | In low-level, VID and PID are **decimal** (`%d`), and unmapped devices show `0 lights`. In high-level, `LFXUtilC::GetStatus()` calls `LFX_Update()` (`alien-LFX/LFXUtil.cpp:148`). | **Read-only** in low-level (inspects already-enumerated `afx_map`). Plain `status` takes the high-level path when no low-level device is active and LightFX initialised, and calls `LFX_Update()`. `lowlevel status` avoids that path only if `HKCU\SOFTWARE\Alienfx_SDK` or enumeration gives at least one device, because `lowlevel` is a no-op otherwise. The banner and `status` run in one process, so the adapter cannot check the banner first: it must read the registry before launching, or not run `status`. | `alienrgb-cli/Consts.h:73`; `alienrgb-cli/alienrgb-cli.cpp:284-307`; `alien-LFX/LFXUtil.cpp:137-186` |
| `probe[=[l][d][,lights][,devID[,lightID]]]` | `0` | **INTERACTIVE WRITE** | Optional flags string containing `'l'` (followed by `lights` count; defaults to `136` for VID `0x0d62`, else `23`) and/or `'d'` (followed by `devID` and optional `lightID`). | `===== Device VID_<04x>, PID_<04x> =====\n+++++ Detected as: <desc>, <APIvN\|Inactive> +++++\n` per device, then `Do you want to set devices and lights names?` (waits on `stdin`!). | **Blocks on `gets_s(name, 255)`** while `stdin` is an open pipe or console (closed or null `stdin` behavior not verified). **Bug:** `devID` is parsed at line 318 and **never used** (always loops all devices). **Null-deref crash** at line 325 (`i->dev->description`) if an inactive registry device exists! | If `stdin` receives `y`/`Y`, flashes every light green (`g=255`) then black (`g=0`) via USB HID and calls `SaveMappings()` (`RegDeleteTree` + rewrite of `HKCU\SOFTWARE\Alienfx_SDK`) on every light. **Risk: High** — must never be spawned unattended. | `alienrgb-cli/Consts.h:72`; `alienrgb-cli/alienrgb-cli.cpp:308-383` |
| `loop` | `0` | **CONTROL / CONTINUOUS WRITE** | None. | Repeats prior commands endlessly until killed (`CTRL+C`). | **Off-by-one bug (`cc = 1;`):** `for`-loop `cc++` advances to `cc = 2`, **skipping `argv[1]` on every repeat**! `alienrgb-cli loop` (`argc == 2`) exits immediately; `alienrgb-cli <cmd1> loop` (`argc == 3`) spins at **100% CPU** on `loop` without re-running `<cmd1>`! Only `argv[2..loop_pos-1]` repeat when `argc >= 4`. | **Non-terminating process / continuous USB HID writes or CPU spin.** **Risk: High** — forbid in subprocess adapter. | `alienrgb-cli/Consts.h:74`; `alienrgb-cli/alienrgb-cli.cpp:135,384-386` |
| `reset` *(undocumented in `Doc/alienrgb-cli.md`)* | `0` | **WRITE** | None. | `Reset successful.\n` or `Reset failed!\n` per present `API_V4` device (silent on non-v4 or high-level). | Only targets `i.present && i.dev->version == API_V4`. | **AlienFX APIv4 MCU reset.** Sends raw HID output report `{0x00, 0x03, 0xff}` (`resetCommand = {0x2, 0x3, 0xff}`). **Risk: Medium.** | `alienrgb-cli/Consts.h:75`; `alienrgb-cli/alienrgb-cli.cpp:387-396` |


### 3.4 What the app's lighting writes send

Code: `crates/alien-backend/src/control/lighting/` (rules) and `crates/alien-backend/src/cli/lighting_write.rs` (arguments). Only three invocations exist:

| Invocation | Stored in the device? |
|---|---|
| `lowlevel status` | No write. |
| `lowlevel settempo=<length*50>,<speed> setaction=<dev>,<light>,<name>,r,g,b[,...] ...` | No save command: `SetAction` sends none (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:521-611`), and the command table has no route to `SaveLightsState` (`:613`). Whether APIv5 to APIv8 firmware keeps an effect by itself is not visible in the source. |
| `lowlevel setpower=<dev>,<light>,r,g,b,r2,g2,b2` | **Yes**, on APIv2 to APIv4 (the app uses 3 and 4) (`SetPowerAction`, `AlienRGB_SDK.cpp:648-730`). Two colours only: the tool builds its own effects, speed and length (`alienrgb-cli/alienrgb-cli.cpp:231-240`). |

Not used: `setall`, `setone`, `setzone`, `setzoneaction`, `setdim`, `setglobal`, `reset`, `probe`, `highlevel`, `loop`.

**Timing.** `settempo`'s first value goes into a byte and is divided by 50 (`alienrgb-cli/alienrgb-cli.cpp:21,241-250`), so it gives a length of 0 to 5. The second value is the speed. Both apply to every action of the command (`:94`). The app refuses a chain with a longer length or with mixed timing.

**Per protocol.** A chain that the SDK would cut, round or ignore is refused (`AlienRGB_SDK.cpp:521-611`, `SetMaskAndColor` `:24`, `AddV8DataBlock` `:364`):

| API | Accepted | Why the rest is refused |
|---|---|---|
| 2 | Nothing, effects and power button. | Every colour channel is cut to 4 bits (`SetMaskAndColor`, also used by `SavePowerBlock`). |
| 3 | 1 or 2 pulse or morph actions, or 1 breath action. | No static colour is sent; spectrum and rainbow are sent as morph (`v1OpCodes`, `alienrgb-controls.h:43`); breath drops the second colour. |
| 4 | One colour with speed and length 0, or up to 3 actions that do not start with a colour. | A leading colour drops the other actions and the timing. `SetV4Action` puts 4 actions in a packet at bytes 3, 11, 19 and 27 (`:508-516`); the fourth ends at byte 34 of a report that holds bytes 0 to 33, so its blue is never sent. |
| 5 | One static colour with speed and length 0. | Nothing else is sent. |
| 6 | Nothing. | `SetAction` calls `SetMaskAndColor` without the light number (`index = 0`); only `SetMultiColor` passes it. |
| 7 | One effect per chain (one action if it is a colour), speed and length 0. | No timing is sent. |
| 8 | One colour, or 1 or 2 actions of one effect. | Only the first effect and the first and last colour are sent. |
| Other | Nothing. | Not examined. |

The power button is written on APIv3 and APIv4 only. On APIv4 the charging block has 4 actions and the fourth is the battery colour, so its blue is lost while charging. The write is allowed, and the confirmation says that the button may change between the two colours, because every state holds both (`AlienRGB_SDK.cpp:657-694`).

Two things the tool does are accepted: a single action that is not a colour gets a black second action (`alienrgb-cli/alienrgb-cli.cpp:100-101`), and in an APIv4 chain a later colour action's speed is replaced by `0xfa`.

**Before every write** a fresh status must list the same devices the user chose from, all of them connected, and each written light on exactly one device. The device number comes from that status, because `setaction` and `setpower` index `fxdevs` with it.

A device that leaves between that status and the write can crash the tool, because it addresses devices by number. The app reports this as failed.

**Result.** Only "Sent, not confirmed" or an error. When the banner says `Dell API ready`, the result adds that Dell's lighting software is loaded and the change may not show (see section 3.3). A saved profile with values outside these rules is shown and refused, not repaired.

**Time limit.** The runner kills a tool that runs too long. A power-button write can block for more than 10 s on APIv4, so `CliBackend::new` gives the lighting tool at least 60 s. The wait in the SDK has no limit of its own, so a stuck device still ends in a killed write and an error.

---

## 4. Read-Only Telemetry Catalog & Units

| Telemetry Metric | CLI Command / SDK Method | Type & Unit | Valid Range / Error Sentinel | Source & Hardware Notes | Citation |
|---|---|---|---|---|---|
| Platform `systemID` | `alienfan-cli` banner / `Control::Probe` | `u32` (dimensionless BIOS ID / RAM clock value) | `> 0` when supported | WMI `Thermal_Information(sub=2, arg1=2)` (v2) or ACPI `WMAX(0x14, 2)` (v1; comment notes *"RAM speed in fact"*). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:160`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:149`; `alienfan-tools/alienfan-SDK/alienfan-controls.h:19,22` |
| Capability flags | `alienfan-cli` banner / `Control` fields | Booleans (`G-Mode`, `TCC`, `XMP`, `Lights`) | Presence of comma-prefixed tokens in banner | Probed via `AWCCWmiMethodFunction::GetMethod` for `GameShiftStatus`, `TccControl`, `MemoryOCControl`, `Set24BitsLEDColor` (v2) or ACPI `WMAX`/`AMW1.ICPC` (v1). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:159-168`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:153-167,339-352` |
| Temperature sensors | `alienfan-cli temp[=id]` / `Control::GetTempValue` | `i32`, **°C (degrees Celsius)** | Typically `1..150` °C; `-1` on a failed AWCC read. SDK v2 also maps AWCC `> 150` to `-1`; SDK v1 has no such clamp | `sid = MAKEWORD(index, type)`: `type 1` = AWCC (`Thermal_Information` sub `4`), `type 0` = Intel ESIF (`ROOT\WMI:EsifDeviceInformation.Temperature`, v2) or ACPI EC `SEN0..9._TMP` (`(tenthsK - 2732) / 10`, v1), `type 2` = Windows Storage SSD (`MSFT_PhysicalDiskToStorageReliabilityCounter.Temperature`, v2 when `DiskSensors=1`) or `ECDV` (v1, types `2` and `3`), `type 4` = LibreHardwareMonitor (`ROOT\LibreHardwareMonitor:Sensor.Value` `f32` truncated to `i32`, v2). | `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.h:15-26`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:36-37,77-121,215-221,255-272`; `alienfan-tools/alienfan-SDK/alienfan-SDK.cpp:227-285,340-379` |
| Fan speed (current) | `alienfan-cli rpm[=id]` / `Control::GetFanRPM` | `i32`, **RPM** | `0 .. ~7500` RPM; **`-1` on error** | WMI/ACPI sub `5`. Fan role from `GetFanSensors` (sub `2`): `type == 1` -> `CPU`, `type == 6` -> `GPU`, other -> generic `Fan`. Note: Dell G-series BIOSes intermittently return `< 0` (`MonHelper.cpp:164`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:107-115,192-197`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:186,239-241`; `alienfan-tools/alienfan-mon/MonHelper.cpp:164-165` |
| Fan speed (BIOS max) | `alienfan-cli maxrpm[=id]` / `Control::GetMaxRPM` | `i32`, **RPM** | Typically `4000 .. 6500` RPM; **`-1` on error** | WMI/ACPI sub `9` (`getMaxRPM`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:198-203`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:242-245` |
| Fan speed (% of max) | `alienfan-cli percent[=id]` (or SDK `GetFanPercent`) | `i32`, **% (percent of max RPM)** | `0 .. 100+` % (can exceed `100` in overboost) | CLI computes `(rpm * 100) / (calibrated_maxRPM ? calibrated_maxRPM : bios_maxRPM)`. (SDK `GetFanPercent` queries sub `6`, unused by CLI.) | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:204-211`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:246-248` |
| Fan boost (cooked & raw) | `alienfan-cli getfans[=[id,]raw]` / `Control::GetFanBoost` | Cooked: `i32`, **% of scale** (`0..100`); Raw: `i32`, **EC boost byte** (`0..255`) | **`-1` on error** (unsupported on Aurora R7 desktops) | WMI/ACPI sub `0x0c`. Cooked divides `raw * 100` by `max(boosts[id].maxBoost, 100)`. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:253-262`; `alienfan-tools/alienfan-SDK_v2/alienfan-controls.h:28`; `alienfan-tools/alienfan-mon/MonHelper.cpp:196-197` |
| Thermal / power mode | `alienfan-cli getpower` / `Control::GetPower(true)` | Raw BIOS power byte (`i32` formatted `%x`) + display label | `0x00` (Manual), `0x01..0x02` (desktop), `0xa0..0xaf` (BIOS presets, `0xab` = G-Mode); **`-1` on error** | WMI sub `0x0b` (`GetThermalInfo2` when `sysType == 1`; the `0x0b` to `0x01` remap at `alienfan-SDK_v2/alienfan-SDK.cpp:65-66` tests the second argument, so it does not apply to this read). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:245-252`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:66,174-210,279-286` |
| G-Mode state | `alienfan-cli gmode` / `Control::GetGMode` | Boolean (`On` / `Off`) | `0` (`Off`) or `1` (`On`) | True when `isGmode && (rawPower == 0xab || rawPower < 0)` (v1 also checks `WMAX` `0x25, 2`). | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:223-226`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:298-304` |
| CPU TCC ceiling & limit | `alienfan-cli gettcc` / `Control::GetTCC` | `i32`, **°C (degrees Celsius)** | `[maxTCC - maxOffset .. maxTCC]` °C; **`-1` if `!isTcc`** | `TccControl` sub `1` (`maxTCC`), sub `2` (`maxOffset`), sub `3` (`curOffset`); reports `maxTCC - curOffset` °C. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:302-305`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:159-162,306-313` |
| Memory XMP profile | `alienfan-cli getxmp` / `Control::GetXMP` | `i32`, **profile index** | `0` (off), `1` (XMP1), `2` (XMP2); **`-1` if `!isXMP`** | `MemoryOCControl` sub `2`. | `alienfan-tools/alienfan-cli/alienfan-cli.cpp:316-319`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:324-328` |
| RGB device, light & zone inventory | `alienrgb-cli lowlevel status` (only when the registry lists a device) | Low-level: decimal VID/PID, `APIv2..APIv8`, light IDs (`u8`), flags, 16-bit zone IDs. High-level: LFX 3D position (**cm**) + RGBA (`0..255`). | `0..N` devices | Low-level `status` is side-effect-free on USB HID; high-level `LFXUtilC::GetStatus()` invokes `LFX_Update()` first (`alien-LFX/LFXUtil.cpp:148`). | `alienrgb-cli/alienrgb-cli.cpp:284-307`; `alien-LFX/LFXUtil.cpp:137-186`; `alien-LFX/LFXDecl.h:209-238` |

The app treats a value that does not fit or is not plausible as no reading for that value alone:
temperatures outside 1..150 °C, fan speeds above 20000 RPM, boost above 255, a TCC maximum above 150 and an XMP profile above 2.

---

## 5. Configuration & Profile Storage (Registry & Files)

Neither `alienfan-tools`, `alienrgb-cli`, `AlienRGB-SDK`, `Common`, nor `RegHelperLib` persists JSON/INI/TOML configuration files on disk. All persistent configuration and hardware mappings live in the Windows Registry under `HKEY_CURRENT_USER` (plus OS Power/Task Scheduler settings).

### 5.1 Fan Configuration & Curves: `HKCU\SOFTWARE\Alienfan`

Managed by `ConfigFan` (`alienfan-tools/alienfan-shared/ConfigFan.h:9-98`, `alienfan-tools/alienfan-shared/ConfigFan.cpp:6-140`) using `RegHelperLib` (`RegHelperLib/RegHelperLib.cpp:3-24`). Opened on startup with `RegCreateKeyEx(..., KEY_ALL_ACCESS, ...)`.

| Key Path | Value Name | Type | Default | Binary / Packing Format | Citation |
|---|---|---|---|---|---|
| `HKCU\SOFTWARE\Alienfan` | `StartAtBoot` | `REG_DWORD` | `0` | `0` = disabled, `1` = Task Scheduler logon task enabled (GUI). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:42,100` |
| `HKCU\SOFTWARE\Alienfan` | `StartMinimized` | `REG_DWORD` | `0` | `0` or `1` (GUI). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:43,101` |
| `HKCU\SOFTWARE\Alienfan` | `UpdateCheck` | `REG_DWORD` | `1` | `0` or `1` (GUI GitHub tag check). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:44,104` |
| `HKCU\SOFTWARE\Alienfan` | `LastPowerStage` | `REG_DWORD` | `0` | Little-endian `u32` (`fan_profile::powerSet`): byte `0` = `powerStage` (AC index into `powers[]`), byte `1` = `powerStageDC` (DC index), bytes `2..3` (`u16`) = `gmodeStage` (`0` or `1`). Read by `alienfan-cli setgmode=0` (`prof.powerStage`). | `alienfan-tools/alienfan-shared/ConfigFan.h:19-27`; `alienfan-tools/alienfan-shared/ConfigFan.cpp:45,102`; `alienfan-tools/alienfan-cli/alienfan-cli.cpp:281` |
| `HKCU\SOFTWARE\Alienfan` | `OC` | `REG_DWORD` | `100` | Little-endian `u32` (`fan_profile::ocSettings`): byte `0` = `currentTCC` (°C), byte `1` = `memoryXMP` (`0..2`), bytes `2..3` = `0`. | `alienfan-tools/alienfan-shared/ConfigFan.h:30-36`; `alienfan-tools/alienfan-shared/ConfigFan.cpp:46,103` |
| `HKCU\SOFTWARE\Alienfan` | `DisableAWCC` | `REG_DWORD` | `0` | `0` or `1` (`DoStopAWCC` in GUI). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:47,105` |
| `HKCU\SOFTWARE\Alienfan` | `KeyboardShortcut` | `REG_DWORD` | `1` | `0` or `1` (`VK_F17` G-key + `Ctrl+Alt+0..N` in GUI). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:48,106`; `alienfan-tools/alienfan-gui/alienfan-gui.cpp:54-66` |
| `HKCU\SOFTWARE\Alienfan` | `KeepSystemMode` | `REG_DWORD` | `1` | `0` or `1` (restore previous power mode on GUI exit). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:49,107` |
| `HKCU\SOFTWARE\Alienfan` | `PollingRate` | `REG_DWORD` | `750` | Polling interval in milliseconds (GUI `MonHelper`). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:51,109` |
| `HKCU\SOFTWARE\Alienfan` | `OCEnable` | `REG_DWORD` | `0` | `0` or `1` (apply `OC` TCC/XMP on `MonHelper::Start`). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:52,110` |
| `HKCU\SOFTWARE\Alienfan` | `DiskSensors` | `REG_DWORD` | `1` | `0` or `1` (controls `Probe(diskSensors)`; mutated by `alienfan-cli toggledisk`). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:53,111`; `alienfan-tools/alienfan-cli/alienfan-cli.cpp:155,296-299` |
| `HKCU\SOFTWARE\Alienfan` | `NumLockActive` | `REG_DWORD` | `1` | `0` or `1` (CapsLock LED blink indicator on hotkey switch; note `Blinker` toggles `VK_CAPITAL` despite `NumLock` name!). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:54,112`; `Common/Common.cpp:49-57` |
| `HKCU\SOFTWARE\Alienfan` | `CPUModes` | `REG_DWORD` | `0` | Little-endian `u32` (`fan_profile::cpuModes`): `LOWORD` (`u16`) = `acMode` (`0..4`), `HIWORD` (`u16`) = `dcMode` (`0..4`). | `alienfan-tools/alienfan-shared/ConfigFan.h:37-43`; `alienfan-tools/alienfan-shared/ConfigFan.cpp:55,113` |
| `HKCU\SOFTWARE\Alienfan` | `ForceControl` | `REG_DWORD` | `0` | `0` or `1` (run fan curve thread even in non-manual BIOS power modes). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:56,114`; `alienfan-tools/alienfan-mon/MonHelper.cpp:56` |
| `HKCU\SOFTWARE\Alienfan` | `Boost-<fanID>` | `REG_BINARY` | *(absent)* | **3 bytes**: `[0]` = `u8 maxBoost` (`0..255`; a manual `setover` value below `100` is stored as is and clamped to `100` when read), `[1..2]` = little-endian `u16 maxRPM`. Used by `percent`, `getfans`, `setfans`; written by `setover`. | `alienfan-tools/alienfan-shared/ConfigFan.cpp:72-76,123-129` |
| `HKCU\SOFTWARE\Alienfan\Sensors` | `Fan-<fid>-<sid>` | `REG_BINARY` | *(absent)* | `2 * N` bytes: sequence of `{ u8 temp_celsius, u8 boost_percent }` curve points (`0..100` each; first point clamped to `temp=0`, last to `temp=100` in GUI) for fan `<fid>` (`u8`) and sensor `<sid>` (`u16`, `MAKEWORD(index, type)`). *Subkey is deleted via `RegDeleteTree` and recreated on every `Save()`.* | `alienfan-tools/alienfan-shared/ConfigFan.h:10-12`; `alienfan-tools/alienfan-shared/ConfigFan.cpp:32-38,63-66,86-95,116-121`; `alienfan-tools/alienfan-curve/FanCurve.cpp:279-280` |
| `HKCU\SOFTWARE\Alienfan\Sensors` | `SensorName-<type>-<index>` | `REG_SZ` | *(absent)* | Custom ASCII/ANSI sensor label (saved with `size()` bytes **without** trailing NUL; read safely via `GetRegString`). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:67-70,136-139`; `RegHelperLib/RegHelperLib.cpp:17-24` |
| `HKCU\SOFTWARE\Alienfan\Powers` | `Power-<rawByte>` | `REG_SZ` | `Power-0` = `"Manual"` | Custom ASCII/ANSI power mode name keyed by decimal raw BIOS power byte (saved **without** trailing NUL). | `alienfan-tools/alienfan-shared/ConfigFan.cpp:77-83,131-134` |

### 5.2 RGB Device, Light, Zone & Grid Mappings: `HKCU\SOFTWARE\Alienfx_SDK`

Managed by `AlienRGB_SDK::Mappings` (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1067-1178`). `SaveMappings()` deletes the entire `HKCU\SOFTWARE\Alienfx_SDK` tree via `RegDeleteTree` before rewriting (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1135-1136`).

| Key Path | Value Name | Type | Binary / Packing Format | Citation |
|---|---|---|---|---|
| `HKCU\SOFTWARE\Alienfx_SDK` | `Dev#<vid>_<pid>` | `REG_SZ` | User-assigned device name (`<vid>` and `<pid>` in **decimal**; written without trailing NUL). | `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1082-1085,1140-1143` |
| `HKCU\SOFTWARE\Alienfx_SDK` | `DevWhite#<vid>_<pid>` | `REG_DWORD` | Little-endian `u32` (`Afx_colorcode::cf`): `{ u8 b, u8 g, u8 r, u8 br }` white-balance calibration (default `0xffffffff`). | `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.h:36-46,261`; `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1086-1089,1144-1145` |
| `HKCU\SOFTWARE\Alienfx_SDK` | `DevBright#<vid>_<pid>` | `REG_DWORD` | `u32` device brightness scalar `0..255` (default `255`). | `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1090-1093,1146-1147` |
| `HKCU\SOFTWARE\Alienfx_SDK\Light<devID>-<lightID>` | `Name` | `REG_SZ` | Light name (`<devID>` = `MAKELPARAM(pid, vid)` = `(vid << 16) \| pid`, written as unsigned decimal from a `DWORD` and parsed back with `%d`; `<lightID>` = `0..255`). | `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1095-1100,1148-1155` |
| `HKCU\SOFTWARE\Alienfx_SDK\Light<devID>-<lightID>` | `Flags` | `REG_DWORD` | Packed `u32` (`Afx_light::data`): `LOWORD` (`u16`) = `flags` (`1` = `ALIENRGB_FLAG_POWER`, `2` = `ALIENRGB_FLAG_INDICATOR`), `HIWORD` (`u16`) = `scancode`. | `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.h:30-31,53-63`; `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1097-1099,1153` |
| `HKCU\SOFTWARE\Alienfx_SDK\Group<gid>` | `Name`, `LightList` | `REG_SZ`, `REG_BINARY` | `<gid>` = decimal `u32` (`0x10000 \| zoneId`; negative patched to `0x1ffff` on load). `LightList` = `4 * N` bytes of `Afx_groupLight` (`{ u16 pid, u16 lightId }`; note `did` holds **PID only**). | `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.h:65-76`; `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1110-1124,1158-1165` |
| `HKCU\SOFTWARE\Alienfx_SDK\Grid<id>` | `Name`, `Size`, `Grid` | `REG_SZ`, `REG_DWORD`, `REG_BINARY` | `<id>` = decimal `u8`. `Size` = `((u32)x << 8) \| y` (`x` cols, `y` rows). `Grid` = `x * y * 4` bytes of `Afx_groupLight` (`{ u16 pid, u16 lightId }`). | `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.h:78-83`; `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1101-1108,1167-1175` |

### 5.3 Auxiliary Files & OS-Level Storage

- **Legacy V1 driver files (optional, V1 builds only):** `HwAcc.sys` and `kdl.dll` located next to `alienfan-cli.exe` / `alienfan-gui.exe` (`alienfan-tools/alienfan-SDK/alienfan-SDK.cpp:52-91`, `alienfan-tools/alienfan-SDK/aliefan_v1.md:18-19`).
- **GUI DPI compatibility layer (`Common/Common.cpp:114-127`):** `ResetDPIScale` writes `~ GDIDPISCALING DPIUNAWARE` (`REG_SZ`) for the executable path under `HKCU\SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers` (called by `alienfan-gui`, not by CLIs).
- **GUI Autostart Task (`Common/Common.cpp:193-209`):** `WindowsStartSet` registers/deletes a Windows Scheduled Task named after the executable stem (`-AtLogon -RunLevel Highest`).
- **GUI Preset CSV (`alienrgb-gui/Mappings/devices.csv`):** Static CSV device/key-grid database used only by `alienrgb-gui`, **not** loaded by `AlienRGB-SDK` or `alienrgb-cli`.

---

## 6. System Requirements, Supported Hardware & Missing-Dependency Symptoms

| Requirement | Component | Details | How a Missing / Conflicting Dependency Shows Up | Citation |
|---|---|---|---|---|
| **Administrator elevation (UAC)** | `alienfan-cli.exe`, `alienfan-gui.exe` | Linker sets `<UACExecutionLevel>RequireAdministrator</UACExecutionLevel>` in all configurations. `alienrgb-cli.vcxproj` has no `UACExecutionLevel` element, so the linker default `asInvoker` applies (no admin required). | Spawning `alienfan-cli.exe` from a non-elevated process fails at `CreateProcessW` with Win32 error **`740` (`ERROR_ELEVATION_REQUIRED`)** before any stdout is produced. | `alienfan-tools/alienfan-cli/alienfan-tools.vcxproj:202,216,243,271,299,327,354,380,406,432`; `alienrgb-cli/alienrgb-cli.vcxproj:106-260` |
| **ACPI WMI BIOS interface (`AWCCWmiMethodFunction`)** | `alienfan-cli` (default SDK v2) | Requires Windows inbox `wmiacpi.sys` exposing `ROOT\WMI:AWCCWmiMethodFunction` with `Thermal_Information`+`Thermal_Control` (`sysType 0`: modern laptops/Aurora R8+) or `GetThermalInfo2`+`SetThermalControl2` (`sysType 1`: Aurora R6/R7, Area-51 R2). | Class absent: prints `Hardware not compatible.\n` (exit `0`). Class present without thermal methods: prints `Alienware system, Hardware not compatible.\n` (exit `0`). | `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:27,129-145`; `alienfan-tools/alienfan-SDK_v2/alienfan-controls.h:5-22`; `alienfan-tools/alienfan-cli/alienfan-cli.cpp:171` |
| **Optional WMI temperature providers** | `alienfan-cli` (SDK v2) | Intel DPTF (`ROOT\WMI:EsifDeviceInformation`), Windows Storage (`ROOT\Microsoft\Windows\Storage\Providers_v2:MSFT_PhysicalDiskToStorageReliabilityCounter`), LibreHardwareMonitor (`ROOT\LibreHardwareMonitor:Sensor`). | Silently omitted from `sensors[]` during `Probe()`; sensor count in banner is simply smaller (only AWCC thermistors appear). | `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:36-37,77-121,215-221` |
| **Legacy V1 kernel driver (`HwAcc.sys` + `kdl.dll`)** | `alienfan-cli` (`Release_V1` / `Debug_V1` only) | Direct ACPI evaluation over `\\?\GLOBALROOT\Device\HWACC0` for `\_SB.AMW1.WMAX` (m15/m17, Aurora R7), `\_SB.AMW3.WMAX` (Dell G15), `\_SB.AMWW.WMAX` (G5 SE, m15 R6), `\_SB.WMI2.WMAX` (Area-51 R4). Requires `VulnerableDriverBlocklistEnable = 0` on Win11 + AV exclusion. | `OpenAcpiDevice()` / `LoadKernelDriver` fails -> `Probe()` returns `false` -> prints `Hardware not compatible.\n` (exit `0`). | `alienfan-tools/alienfan-SDK/alienfan-SDK.cpp:14-100`; `alienfan-tools/alienfan-SDK/alienfan-controls.h:53-88`; `alienfan-tools/alienfan-SDK/alienfan-low/alienfan-low.c:606`; `alienfan-tools/alienfan-SDK/aliefan_v1.md:8-24` |
| **Supported USB HID RGB controllers** | `alienrgb-cli` (low-level `AlienRGB_SDK`) | Matched by `(VID, HID Report Length)` via Windows inbox HID driver:<br>• `0x187c` (Alienware): Out `9`B = `APIv2` (4-bit older laptops), Out `12`B = `APIv3` (15R5/17R3), Out `34`B = `APIv4` (Tron/chassis m/x/G-series, Aurora R8+), Out `65`B = `APIv6`<br>• `0x0d62` (Darfon, Usage `0xcc`, Out `0`B; the feature report length is used, not checked) = `APIv5` (per-key RGB laptop keyboards)<br>• `0x0424` (Microchip, `PID != 0x274c`, Out `65`B) = `APIv6` (monitors)<br>• `0x0461` (Primax, Out `65`B) = `APIv7` (mice, e.g. AW610M)<br>• `0x04f2` (Chicony, Out `65`B) = `APIv8` (external keyboards, e.g. AW410K/510K) | Zero matching active USB HID devices: prints `, 0 low-level devices found.\n`. If `LightFX.dll` also absent, prints `Light devices not found, exiting!\n` and exits `0`. If device is present on USB but unmapped in `HKCU\SOFTWARE\Alienfx_SDK`, `status` shows `0 lights` and `setall`/`setzone`/`setzoneaction`/v4 `setdim` affect 0 LEDs while `setone`/`setaction`/`setglobal` still work. | `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:177-257`; `alienrgb-cli/alienrgb-cli.cpp:125-132,404-405` |
| **Dell LightFX DLL (`LightFX.dll`)** | `alienrgb-cli` (high-level mode) | Optional dynamic load of `LightFX.dll` (`LFX_Initialize`). | Missing DLL or `LFX_ERROR_NODEVS`: prints `Dell API not found` on startup line; `highlevel` command becomes a silent no-op. | `alien-LFX/LFXUtil.cpp:39-78`; `alienrgb-cli/alienrgb-cli.cpp:117-124,277-283` |
| **Conflicting Dell / AWCC Windows services** | Both CLIs & GUIs | `AWCCService` (AWCC v5) or `DellClientManagementService` + `DellTechHub` (AWCC v6). `alienfan-gui` can stop them via `DoStopAWCC`, whereas CLIs **do not** stop them. | No CLI error text is printed. The upstream doc warns that other fan-control software makes results incorrect; that AWCC overwrites fan, power or RGB settings is an inference and is not verified. | `Common/Common.cpp:86-112`; `alienfan-tools/alienfan-gui/alienfan-gui.cpp:87,129`; `Doc/alienfan-cli.md:40` |

---

## 7. Reconstructed Sample Outputs for Parser Fixtures

> **IMPORTANT — RECONSTRUCTED FIXTURES:** Every sample output below is **reconstructed strictly from the C/C++ `printf`/`wprintf` format strings** in `alienfan-cli.cpp`, `alienrgb-cli.cpp`, `ConfigFan.cpp`, and `LFXUtil.cpp`. Vendor binaries were **not** executed on live hardware. Note where trailing newlines are absent (`<no-newline>`).

### 7.1 `alienfan-cli` — Full Read-Only Telemetry Batch (Supported Laptop, SDK v2 Release)

Command: `alienfan-cli rpm maxrpm percent getfans getfans=raw temp getpower gmode gettcc getxmp`
*(Reconstructed from `alienfan-tools/alienfan-cli/alienfan-cli.cpp:107-115,151-168,192-218,223-226,245-262,302-305,316-319`)*

```text
AlienFan-CLI v10.2.0
Supported hardware (2933) detected, 2 fans, 5 sensors, 4 power states, G-Mode, TCC, XMP.
Fan CPU 0 RPM: 2400
Fan GPU 1 RPM: 2100
Fan CPU 0 Max. RPM: 5200
Fan GPU 1 Max. RPM: 5000
Fan CPU 0 Percent: 46
Fan GPU 1 Percent: 42
Fan CPU 0 boost: 0
Fan GPU 1 boost: 0
Fan CPU 0 boost: 0
Fan GPU 1 boost: 0
CPU Internal Thermistor: 54
GPU Internal Thermistor: 49
Motherboard Thermistor: 43
ESIF sensor 0: 55
SSD sensor 0: 38
Power mode: Level 160 (a0)
G-mode is Off
Current TCC is 100 (max 100)
Current XMP profile is 0
```

### 7.2 `alienfan-cli` — Unsupported Hardware Variants

*(Reconstructed from `alienfan-tools/alienfan-cli/alienfan-cli.cpp:151,170-172`)*

Non-Alienware machine (`isAlienware == false`):
```text
AlienFan-CLI v10.2.0
Hardware not compatible.
```

Alienware WMI class present, unsupported thermal methods (`isAlienware == true, isSupported == false`):
```text
AlienFan-CLI v10.2.0
Alienware system, Hardware not compatible.
```

### 7.3 `alienfan-cli` — Validation Failures, Double-Error Fallthrough & Missing Newline

Command: `alienfan-cli setpower=9 setbrightness=15 settcc=70 setxmp=1 unknowncmd`
*(Reconstructed from `alienfan-tools/alienfan-cli/alienfan-cli.cpp:28-38,227,290,306-315,320-325,361`)*

```text
AlienFan-CLI v10.2.0
Supported hardware (2933) detected, 2 fans, 3 sensors, 4 power states, G-Mode, TCC, XMP, Lights.
setpower: Incorrect argument value 9 (should be in [0..3])
Unknown command - setpower, run without parameters for help.
setbrightness: Incorrect argument value 15 (should be in [0..14])
Unknown command - setbrightness, run without parameters for help.
Incorrect TCC value - should be in [85..100]
XMP switch lockedUnknown command - unknowncmd, run without parameters for help.
```
*(Notice `XMP switch locked` lacks `\n`, concatenating directly onto the next line of output!)*

### 7.4 `alienfan-cli` — Write Command Success Fixtures

Command: `alienfan-cli unlock setfans=60,65 setpower=1 setperf=2,0 setgmode=1 settcc=90 setxmp=1 toggledisk`
*(Reconstructed from `alienfan-tools/alienfan-cli/alienfan-cli.cpp:219-244,263-268,278-284,295-300,306-315,320-325`)*

```text
AlienFan-CLI v10.2.0
Supported hardware (2933) detected, 2 fans, 5 sensors, 4 power states, G-Mode, TCC, XMP.
Unlocked.
Fan CPU 0 boost set: 60
Fan GPU 1 boost set: 65
Power mode set to Balanced (a0)
CPU boost set to 2,0
G-mode On
Current TCC set to 90
XMP profile set to 1
Disk sensors OFF
```

### 7.5 `alienrgb-cli` — Low-Level `status` (Multi-Device with Flags, Inactive Device & Zones)

Command: `alienrgb-cli status`
*(Reconstructed from `alienrgb-cli/alienrgb-cli.cpp:107,117-132,284-304,402`)*

```text
alienrgb-cli v10.2.1
Dell API not found, 2 low-level devices found.
Device #0 - Tron Lights, VID#6268, PID#1360, APIv4, 4 lights
  Light ID#0 - Rear Ring
  Light ID#1 - AlienHead
  Light ID#2 - Power Button (Power button)
  Light ID#3 - Mute LED (Indicator)
Device #1 - Per-Key RGB Keyboard, VID#3426, PID#51900, APIv5, 2 lights
  Light ID#0 - ESC (Indicator)
  Light ID#42 - Q
Device #2 - AW610M Mouse, VID#1121, PID#20160, Inactive, 2 lights (inactive)
  Light ID#0 - Wheel
  Light ID#1 - Logo
2 zones:
  Zone #1 (2 lights) - Chassis Rear
  Zone #2 (2 lights) - WASD Keys
Done.<no-newline>
```

`alienrgb-cli lowlevel status` prints `USB Device selected` before the first `Device #` line when the device list is not empty (`alienrgb-cli/alienrgb-cli.cpp:270-276`).

### 7.6 `alienrgb-cli` — High-Level LightFX `highlevel status`

Command: `alienrgb-cli highlevel status`
*(Reconstructed from `alienrgb-cli/alienrgb-cli.cpp:107,117-132,277-283,306,402` and `alien-LFX/LFXUtil.cpp:142-181`)*

```text
alienrgb-cli v10.2.1
Dell API ready, 1 low-level devices found.
Dell API selected
Dell API version 2.2.0.0 detected
Device #0 - Alienware Tron (Notebook), 2 lights
  Light #0 - AlienHead, Position (15,20,0), Color (0,255,255,255)
  Light #1 - Left Zone, Position (4,10,12), Color (255,0,128,255)
Done.<no-newline>
```

### 7.7 `alienrgb-cli` — Missing Devices & Error Fixtures

No devices found (`alienrgb-cli status`):
*(Reconstructed from `alienrgb-cli/alienrgb-cli.cpp:107,117-132,405`)*
```text
alienrgb-cli v10.2.1
Dell API not found, 0 low-level devices found.
Light devices not found, exiting!
```

Bad argument count, unknown command, and APIv4 reset (`alienrgb-cli setone=0,1 bogus reset`):
*(Reconstructed from `alienrgb-cli/alienrgb-cli.cpp:56,107,117-132,392,398,402`)*
```text
alienrgb-cli v10.2.1
Dell API not found, 1 low-level devices found.
setone: Incorrect arguments count (at least 5 needed)
Unknown command bogus
Reset successful.
Done.<no-newline>
```

---

## 8. Recommended Rust Trait Split (Read-Only vs. Confirmed Writes)

To guarantee hardware safety (read-only telemetry and `MockBackend` by default, zero automatic firmware writes in startup/tests/CI, and strict input validation where the C++ CLIs omit bounds checks), the Rust adapter should split operations across three capability-segregated traits plus a typed confirmation token.

```rust
/// Proof token constructed only from an explicit, interactive user action in the UI/CLI.
/// Never constructible by startup hooks, background pollers, or automated tests.
pub struct WriteConfirmation {
    _private: (),
}

/// Elevated confirmation token for persistent NVRAM / MCU flash writes (XMP, Power-button flash).
pub struct PersistentWriteConfirmation {
    _private: (),
}

/// 1. Default safe interface: implemented by MockBackend, CliBackend, and future native WMI/HID backends.
/// Safe to pass into UI views, background telemetry pollers, and unit/integration tests.
pub trait TelemetryBackend: Send + Sync {
    /// Runs `alienfan-cli` with no arguments (banner probe) + `alienrgb-cli lowlevel status` + HKCU registry read (KEY_READ).
    fn probe_capabilities(&self) -> Result<SystemCapabilities, BackendError>;

    /// Only after the probe reported supported hardware:
    /// `alienfan-cli rpm maxrpm percent getfans getfans=raw temp getpower gmode [gettcc] [getxmp]`.
    fn read_thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError>;

    /// Runs `alienrgb-cli lowlevel status` merged with read-only `HKCU\SOFTWARE\Alienfx_SDK` mappings.
    /// Plain `status` can call `LFX_Update()`. Run `lowlevel status`, and only when the registry lists a device.
    fn read_rgb_inventory(&self) -> Result<RgbInventory, BackendError>;

    /// Reads `HKCU\SOFTWARE\Alienfan` curves, boost scales, and sensor/power aliases with `KEY_READ` only.
    fn read_fan_config(&self) -> Result<FanConfigSnapshot, BackendError>;
}

/// 2. Volatile / runtime thermal & power mutations (requires Administrator + explicit WriteConfirmation).
pub trait ThermalWriteBackend: TelemetryBackend {
    fn unlock_manual_fans(&self, confirm: WriteConfirmation) -> Result<(), BackendError>;

    /// Validates `targets.len() == fan_count` and every fan boost in `0..=100` (cooked) or `0..=255` (raw)
    /// in Rust before invoking `alienfan-cli setfans=...`, compensating for C++ `CheckArgs` only checking fan 0.
    fn set_fan_boosts(
        &self,
        targets: &[u8],
        mode: BoostScaleMode,
        confirm: WriteConfirmation,
    ) -> Result<(), BackendError>;

    /// Validates `power_index < capabilities.power_states.len()` before `alienfan-cli setpower=<idx>`.
    fn set_power_mode(
        &self,
        power_index: usize,
        confirm: WriteConfirmation,
    ) -> Result<PowerStateRef, BackendError>;

    fn set_gmode(&self, enabled: bool, confirm: WriteConfirmation) -> Result<bool, BackendError>;

    // CPU boost mode does not go through `alienfan-cli setperf`: that cannot be read back. It is the
    // Windows power plan setting PERFBOOSTMODE, read and written with
    // `%SystemRoot%\System32\powercfg.exe` (`ReadBackend::cpu_boost`,
    // `CoolingControl::set_cpu_boost_mode`), and put back when control is turned off.

    /// Validates `celsius` in `tcc_min..=tcc_max` (`[maxTCC - maxOffset .. maxTCC]`) and `capabilities.has_tcc`.
    fn set_tcc_ceiling(&self, celsius: u8, confirm: WriteConfirmation) -> Result<(), BackendError>;

    /// High-risk NVRAM memory timing write (`setxmp=0..2`); checks stdout for `"XMP switch locked"`.
    fn set_xmp_profile(
        &self,
        profile: XmpProfile,
        confirm: PersistentWriteConfirmation,
    ) -> Result<(), BackendError>;
}

/// 3. RGB lighting mutations (standard user `asInvoker`; separated into volatile vs persistent MCU writes).
pub trait RgbWriteBackend: TelemetryBackend {
    /// Refuses low-level writes while ANY registry device is absent: `Update()` walks every device and crashes on a null one.
    /// When `tempo` is non-default, prepends `settempo=<length*50>,<speed>` in the SAME `alienrgb-cli` invocation.
    fn apply_rgb_batch(
        &self,
        commands: &[RgbCommand],
        confirm: WriteConfirmation,
    ) -> Result<(), BackendError>;

    fn reset_v4_controllers(&self, confirm: WriteConfirmation) -> Result<Vec<bool>, BackendError>;

    /// Validates `dev < inventory.devices.len()` and `device.api_version in {V2, V3, V4}` in Rust
    /// (preventing `alienrgb-cli setpower` OOB crash) and requires PersistentWriteConfirmation.
    fn set_power_button_colors(
        &self,
        dev: usize,
        light: u8,
        ac_rgb: [u8; 3],
        dc_rgb: [u8; 3],
        confirm: PersistentWriteConfirmation,
    ) -> Result<(), BackendError>;
}
```

### Adapter Implementation Recommendations for Agent 1

1. **Never shell out to `alienrgb-cli probe`, `alienrgb-cli loop`, or `alienfan-cli setover`:**
   - `probe` blocks on `stdin` `gets_s` (`alienrgb-cli/alienrgb-cli.cpp:329`) and crashes if any unplugged device exists in `HKCU\SOFTWARE\Alienfx_SDK`.
   - `loop` never exits and spins at 100% CPU when passed as `argv[2]` (`alienrgb-cli/alienrgb-cli.cpp:384-386`).
   - `setover` blocks for minutes driving fans above 100%, emits `\r` progress lines, rewrites `HKCU\SOFTWARE\Alienfan`, and indexes `powers[-1]` if G-Mode is active (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:269-277`). If overboost calibration is ever added in a later wave, drive incremental `SetFanBoost`/`GetFanRPM` steps directly from a cancellable Rust task with an explicit stress-test confirmation dialog.
2. **Batch multiple read commands per `alienfan-cli` process:** `Control::Probe()` connects to three WMI namespaces and enumerates WMI refreshers on every process launch (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:25-37,123-222`). First run `alienfan-cli` alone and continue only if it prints `Supported hardware`, because `getpower` crashes otherwise. Then pass `rpm maxrpm percent getfans getfans=raw temp getpower gmode` in a single invocation, adding `gettcc` only when the banner lists `TCC` and `getxmp` only when it lists `XMP`. That amortizes WMI startup to one process spawn per poll tick. Do not rely on partial output from a crashed process (stdout buffering was not verified).
3. **Detect Win32 error `740` (`ERROR_ELEVATION_REQUIRED`) explicitly:** Map `io::Error::raw_os_error() == Some(740)` when spawning `alienfan-cli.exe` to a dedicated `BackendError::ElevationRequired` variant so the UI can degrade gracefully without panicking.
4. **Read `HKCU\SOFTWARE\Alienfan` and `HKCU\SOFTWARE\Alienfx_SDK` with `KEY_READ` in Rust:** Avoids `KEY_ALL_ACCESS` mutations and lets the Rust adapter check whether an RGB device is `Inactive` before calling `alienrgb-cli` write commands that crash on null `Functions*`.

---

## 9. Gaps, Source Bugs, Documentation Mismatches & Unknowns

### 9.1 Verified Source Bugs & Parser Traps

1. **Zero exit codes on all error paths:** Both CLIs return `0` on every hardware, syntax, and runtime failure (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:378`, `alienrgb-cli/alienrgb-cli.cpp:111,410`).
2. **`alienfan-cli` executes commands even after `Hardware not compatible.`:** `main()` does not `return` when `acpi.Probe()` fails (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:170-180`). `unlock`, `getpower` and `setover` then null-dereference `m_InParamaters` (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:59-67`), and `setcolor`/`setbrightness` null-dereference `lights` (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:153,286,290`).
3. **Double-error fallthrough in `alienfan-cli` (SDK v2) vs silent unknown command (SDK v1):** Failed `CheckArgs` or false capability flags on `setpower`, `setperf`, `setfans`, `setgmode`, `setcolor`, `setbrightness`, `settcc`, `setxmp`, and `dump` fall through to `Unknown command - <cmd>...` in v2 (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:227-361`), whereas `#ifdef ALIENFAN_SDK_V1` compiles out line 361 so unknown commands produce zero output (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:301,361-371`).
4. **Off-by-one & missing argument bounds checks in `alienfan-cli`:**
   - `setbrightness` `CheckArgs(1, 15)` rejects `15` (`[0..14]`), contradicting `Usage()` (`0..15`) and `Lights::SetBrightness` (`0..F`) (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:146,290`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.h:158`).
   - `setcolor` `CheckArgs(4, 255)` rejects mask `255` (`0xff`) (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:286`).
   - `setperf` `CheckArgs(2, 5)` validates `ac` (`args[0]`), leaving `dc` (`args[1]`) unchecked (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:28-38,234`).
   - `setfans` `CheckArgs(fans.size(), 256)` validates `args[0]` only; `args[1..N-1]` are unchecked (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:263`).
   - `getfans=<outOfRangeId>` prints `getfans: Incorrect argument value...` (because `CheckArgs` ignores `print = false` on range errors at line 33) and then prints all fans (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:33-34,255-261`).
5. **Memory safety / crash hazards in vendor CLIs:**
   - `alienfan-cli settcc` without TCC support (misleading output, not a crash): `maxTCC` and `maxOffset` are zero in the global `acpi` object, so `settcc=0` reports success although `SetTCC` writes nothing (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:21,306-315`, `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:315-322`).
   - `alienfan-cli percent`: divides by `(boosts[i].maxRPM ? boosts[i].maxRPM : acpi.GetMaxRPM(i))` without zero check (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:207-208`).
   - `alienfan-cli setover`: indexes `acpi.powers[oldMode]` when `oldMode = acpi.GetPower()` can be `-1` (e.g., during G-Mode `0xab`) (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:270,275`).
   - `alienrgb-cli` unplugged registry devices: `LoadMappings()` creates `Afx_device` entries with `dev = NULL` (`AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:1017-1025,1081-1099`); if the USB device is currently unplugged, `setall`, `setone`, `setzone`, `setaction`, `setglobal`, `probe`, and `Update()` dereference `dev` (`inSet` or `description`) and crash (`Update()` only when LightFX is absent) (`alienrgb-cli/alienrgb-cli.cpp:71,156,169,188,201,265,325`).
   - `alienrgb-cli setpower`: lacks `args[0].num < afx_map.fxdevs.size()` bounds check (`alienrgb-cli/alienrgb-cli.cpp:238`).
   - `alienrgb-cli loop`: sets `cc = 1;` so `cc++` restarts at `argv[2]`, skipping `argv[1]` and spinning infinitely if `loop` is `argv[2]` (`alienrgb-cli/alienrgb-cli.cpp:135,384-386`).
   - `alienrgb-cli probe`: parses `devID` into a dead local variable and ignores it (`alienrgb-cli/alienrgb-cli.cpp:310,318,341`).
   - `alienfan-gui` `IDM_SETTINGS_FC` ("Force control" menu toggle): toggles `fan_conf->diskSensors` instead of `fan_conf->forceControl` due to copy-paste bug (`alienfan-tools/alienfan-gui/alienfan-gui.cpp:329-332`).

### 9.2 Upstream Documentation (`Doc/*.md`, `README.md`) vs. Source Mismatches

| Upstream Doc Claim | Actual Source Behavior | Citations |
|---|---|---|
| `Doc/alienfan-cli.md:15` lists `setgpu=<value>` (`0..4`). | Not implemented in `alienfan-cli.cpp`; prints `Unknown command - setgpu...`. | `Doc/alienfan-cli.md:15` vs `alienfan-tools/alienfan-cli/alienfan-cli.cpp:192-360` |
| `Doc/alienfan-cli.md` omits `toggledisk`; `Usage()` omits `dump`. | `toggledisk` is in `Usage()` and active (`295-300`); `dump` is active in SDK v2 (`327-333`) and missing from `Usage()`. | `Doc/alienfan-cli.md:8-26` vs `alienfan-tools/alienfan-cli/alienfan-cli.cpp:133,295-300,327-333` |
| `Doc/alienfan-cli.md:21` says `gmode` prints `error` if unsupported. | Prints `G-mode is Off\n` when `!isGmode`. | `Doc/alienfan-cli.md:21` vs `alienfan-tools/alienfan-cli/alienfan-cli.cpp:224`; `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:298-304` |
| `Doc/alienfan-cli.md:22-23` describes `gettcc`/`settcc` as "TCC offset level". | CLI reads/accepts **absolute TCC temperature ceiling in °C** (`maxTCC - offset`, e.g. `85..100`), converting internally to offset. | `Doc/alienfan-cli.md:22-23` vs `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:306-322` |
| `Doc/alienrgb-cli.md` omits `reset`, writes `high-level` in line 4, and has double-comma `setzoneaction=<zone>,,<action>` in line 20. | `reset` is implemented (`Consts.h:75`, `alienrgb-cli.cpp:387-396`); token is `highlevel` (`Consts.h:71`); parser uses single comma (`alienrgb-cli.cpp:141`). | `Doc/alienrgb-cli.md:4,14-27` vs `alienrgb-cli/Consts.h:65,71,75` |
| `AlienRGB-SDK/README.md:22-23` labels `APIv6` as "Mouses (interrupt)" and `APIv7` as "Monitors (featureID)". | `AlienRGB_SDK.cpp:203-235,113-130` assigns `API_V6` to Alienware/Microchip monitors (`WriteFile`) and `API_V7` to Primax mice (`0x0461`, `WriteFile`+`ReadFile`). | `AlienRGB-SDK/README.md:22-23` vs `AlienRGB-SDK/AlienRGB_SDK/AlienRGB_SDK.cpp:113-130,203-235`; `AlienRGB-SDK/AlienRGB_SDK/alienrgb-controls.h:88,107` |

### 9.3 Runtime Unknowns (Not Verifiable Statically Without Live Execution)

1. **Installed binary flavor on user systems:** Whether an externally supplied `alienfan-cli.exe` was compiled in `Release` (SDK v2 WMI), `Release_V1` (SDK v1 `HwAcc.sys`, no `gettcc`/`settcc`/`getxmp`/`setxmp`/`dump` and no `Unknown command` output), or `Debug` (`_TRACE_` stdout lines interleaved before banner).
2. **Model-specific BIOS enumerations on 2023+ Alienware hardware (e.g., m16/m18 R1/R2):** Exact `systemID`, `powers[]` raw hex codes beyond `0x00` and `0xab`, fan `type` codes beyond `1` (CPU) and `6` (GPU), and whether `AWCCWmiMethodFunction` requires `Set_OCUIBIOSControl` / `Return_OverclockingReport` (hinted by commented-out experimental blocks in `alienfan-tools/alienfan-cli/alienfan-cli.cpp:334-358`).
3. **AWCC v6 (`DellTechHub` / `AWCCService`) contention window:** Whether concurrent AWCC v6 background services merely overwrite fan/RGB settings periodically or cause WMI `argr < 0` / USB HID sharing failures on specific controllers.
4. **Single-invocation sensor freshness in `alienfan-cli`:** `Probe()` refreshes WMI `IWbemRefresher` once (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:84`), while `Control::GetTempValue()` has `m_Refresher->Refresh(0)` commented out (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:265`). Single-shot `alienfan-cli temp` reads the `Probe()` snapshot accurately, whereas repeating `temp` multiple times inside one `alienfan-cli` invocation will see cached ESIF/SSD/LHM values.
