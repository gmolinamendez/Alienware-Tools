# Hardware test plan for the owner's PC

Status: **not run**. Documentation only; no vendor CLI (`alienfan-cli`, `alienrgb-cli`), legacy GUI,
or `CliBackend` was executed while writing this plan.

Purpose: one ordered checklist for the owner to measure real hardware behaviour on this PC before
wiring `CliBackend` and the manual-mode fan control loop into the app. Read-only measurements run
first (steps 1–3), followed by guarded write checks (steps 4–6), and finally the power-mode and
G-Mode tests linked in step 7.

## Preconditions and global safety rules

1. **Owner approval per step.** Every step below requires the owner's explicit approval before it is
   run (`AGENTS.md`). Never automate or chain write steps unattended.
2. **Leave the computer in a normal mode, then close other fan tools.** Before Step 1, **the owner
   does this in `alienfan-gui`, in this order:**
   1. In **Settings**, untick **Restore power mode**.
   2. In **Power mode**, choose **Level 160**.
   3. Close the app with **Exit**.

   The order matters. With "Restore power mode" on, as it is on this PC (`KeepSystemMode` 1), the
   app returns on exit to the mode it found when it started (`MonHelper.cpp:27,90-91`), whatever was
   picked since, and that can be `Manual`. It also sets every fan boost to 0. **In `Manual` nothing
   then controls the fans.** The first command after closing it is therefore `getpower`: if it shows
   `Manual` or cannot be read, stop and open the old app again at once.

   The owner also closes AlienRGB Control (`alienrgb-gui`), which drives the fans too and which the
   app refuses to work beside, and any other fan- or lighting-control program, so two programs do not fight
   over power modes or fan speeds (`Doc/alienfan-cli.md:40`). The old app starts at logon by a
   scheduled task named `alienfan-gui`, so check that it has not come back after a restart. Agents
   and the app never close or stop `alienfan-gui.exe` themselves (`AGENTS.md`).

   **Afterwards** the owner opens the old app again, and may tick "Restore power mode" and pick
   their own mode again (normally `Manual` with the fans at their highest).
3. **Environment.** Connect AC power, place the laptop on a hard flat surface, open an elevated
   Administrator PowerShell (`alienfan-cli.exe` embeds `RequireAdministrator`; non-elevated launches
   fail with Win32 error `740`, `crates/alien-backend/src/cli/mod.rs:22,175-176`), and keep a
   trusted external temperature monitor visible.
4. **Exit codes prove nothing.** `alienfan-cli` and `alienrgb-cli` return exit code `0` on every
   error (`docs/architecture/backend-contract.md` §1). Every write must be confirmed by reading the
   state back (`getpower`, `gmode`, `getfans`, `rpm`).
5. **Global emergency stop.** Stop immediately if any CPU or GPU temperature stays above **95 °C**
   for 10 seconds, if a fan that was spinning before reads
   **0 RPM** under load (Step 1.2 records which fans already read 0 at the start; they do not count),
   or if `alienfan-cli` prints
   `Hardware not compatible.`, `Power mode error.`, `Unlock failed!`, `Incorrect arguments count`,
   `Incorrect argument value`, or crashes. On any abort after
   a write:
   - **Not in G-Mode:** apply the starting normal BIOS power mode recorded in Step 1
     (`alienfan-cli setpower=<starting_index>`) and read `alienfan-cli getpower` back.
   - **In G-Mode, on this PC:** leave it **only with the keyboard G-Mode key**. `LastPowerStage` is
     256, so its byte 0 is 0, and `setgmode=0` would apply mode 0, which is `Manual`. The same holds
     for test `T3` in [`power-modes.md` §5](./power-modes.md#5-test-plan-for-the-owners-pc-not-run).
     This is for commands typed by hand. The app's Full Gaming does send `setgmode=0` on such a
     PC: it tells the crash helper first and applies a normal mode right after (Phase G).
   - If `getpower` still reports `Manual (0)` or cannot be read, immediately run
     `alienfan-cli setfans=100,100,100,100` (`AGENTS.md`; `crates/alien-backend/src/control/restore.rs:89-92,180-189`)
     and leave the fans at 100 % until a normal mode is restored.
6. **Calling the tool.** `alienfan-cli.exe` is not in this repository. On this PC it is in
   `%LOCALAPPDATA%\Alien Tools`, with the same SHA-256 as the official release 10.2.1. PowerShell
   does not run a program from the current folder by its bare name, so in each new window set an
   alias with the full path, and check that the file exists:
   ```powershell
   Set-Alias alienfan-cli "$env:LOCALAPPDATA\Alien Tools\alienfan-cli.exe"
   Test-Path (Get-Alias alienfan-cli).Definition
   ```
   Do the same for `alienrgb-cli` if Step 1.4 needs it.
7. **One value per fan.** `setfans` needs one value for each fan the tool reports. **The commands
   here are for this PC, which has four fans** (CPU 1, CPU 2, GPU 3 and GPU 4 in the old app), so
   every `setfans` has four values. With too few values it writes nothing and prints
   `setfans: Incorrect arguments count`. Extra values are ignored without a message
   (`alienfan-tools/alienfan-cli/alienfan-cli.cpp:28-38,263-267`).
8. **Check every `setfans`.** The tool must print one `boost set` line for each of the four fans.
   If any line is missing, that fan was not written, and with a wrong argument count nothing was
   written at all: apply the starting mode at once (`alienfan-cli setpower=<starting_index>
   getpower`) and stop. A fan floor that was never written does not protect the PC in Manual mode.

---

## Ordered checklist

### Running Phase A with the script

[`scripts/hardware-check.ps1`](../../scripts/hardware-check.ps1) runs the read-only commands of
Steps 1 to 3 in two to three minutes and writes one text file on the Desktop. Its first two lines
say how to start it. It refuses to run a tool that is not the release 10.2.1 file, refuses while
`alienfan-gui` runs, reads `getpower` first, and stops on `Manual`, on `G-Mode`, on an unreadable
mode or at 85 °C. Before it, do the three steps of precondition 2. After any result, **open the old AlienFan app
again**.

It differs from the manual steps below: it never runs `alienrgb-cli` (Step 1.4), so lighting is not
checked, and it measures for a shorter time (Step 2 waits 15 s for the graphics card; Step 3 takes
6 readings at 5 s and 10 at 2 s, with no 1 s run). Run the manual step if a longer measurement is
needed.

### Phase A — Read-only checks (run first)

#### Step 1. Baseline probe, tool response time, and RGB read-safety check

Measures single-invocation latency of the vendor tools so `ProcessLimits::timeout`
(`crates/alien-backend/src/process.rs:16-20`), `BUSY_WAIT` (`crates/alien-backend/src/cli/write.rs:14`),
and the fan-control loop deadline (`docs/architecture/ui-design-system.md` §6.5) can be set from
real numbers, and records the starting normal power mode and `powers[]` index table for Phase B.

- **What it runs:**
  1. Time one cold probe run and 20 sequential warm runs (`Measure-Command`) of `alienfan-cli` with
     no arguments (`PROBE_ARGS`, `crates/alien-backend/src/cli/mod.rs:26,90-93`). Record banner
     capabilities (`<F> fans, <S> sensors, <P> power states[, G-Mode][, TCC][, XMP][, Lights]`) and
     min / median / p95 / max wall-clock duration in milliseconds.
     **The banner must report exactly 4 fans. If it does not, stop the whole plan:** the `setfans`
     commands here do not fit that machine.
  2. Time 20 sequential runs of the full snapshot batch used by `CliBackend::snapshot`
     (`crates/alien-backend/src/cli/mod.rs:27-34,95-107`):
     ```powershell
     alienfan-cli rpm maxrpm getfans getfans=raw temp getpower gmode
     ```
     Add `gettcc` and `getxmp` to the end only if the Step 1.1 banner listed `TCC` and `XMP`.
     Record min / median / p95 / max duration, the starting power mode line (`Power mode: <Name> (<rawHex>)`),
     and G-Mode state (`G-mode is Off` expected before writes). Record which fans read `0 RPM` at
     the start (the old app shows 0 for CPU 2 and GPU 4). Do not assume why.
  3. Record the exact `powers[]` index-to-raw-ID table with this read-only WMI call, which asks
     what the vendor tool asks at start (`arg2 = 3 + 256 * i`;
     `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:59-75` and the `getPowerID` scan in
     `Probe()`):
     ```powershell
     $awcc = Get-CimInstance -Namespace root\WMI -ClassName AWCCWmiMethodFunction | Select-Object -First 1
     $index = 1
     '0 -> 0x00 (Manual)'
     for ($i = 0; $i -lt 64; $i++) {
         $value = (Invoke-CimMethod -InputObject $awcc -MethodName Thermal_Information -Arguments @{ arg2 = [uint32](3 + 256 * $i) } -ErrorAction Stop).argr
         if ($null -eq $value -or $value -eq 0 -or $value -eq -1 -or $value -eq [uint32]::MaxValue) { break }
         if ($value -ge 0xA0 -and $value -lt 0x100) {
             '{0} -> 0x{1:X2}' -f $index, $value
             $index++
         }
     }
     ```
     The scan ends at `0` or `-1`. Values below `0xA0` (and `0x132`) are fans, `0xA0` to `0xFF` are
     power modes (the low byte is the raw ID), and higher values are sensors. A mode's index is its
     position among the power modes, starting at 1, because 0 is Manual. Note `<starting_index>`
     for the active normal mode. If the call fails or the class or method is missing, stop: the
     table is unknown and no later step may run.
  4. Check `reg query HKCU\SOFTWARE\Alienfx_SDK` read-only (`crates/alien-backend/src/cli/registry.rs:14-31,52-76`).
     **Only if** at least one `Light<dev>-<id>` subkey or `Dev#<vid>_<pid>` / `DevWhite#...` /
     `DevBright#...` value exists (with all names and values under 255 bytes), time 5 runs of
     `alienrgb-cli lowlevel status` (`crates/alien-backend/src/cli/mod.rs:35,133-142`). If no
     registry device is listed, **skip `alienrgb-cli` entirely**: without a mapped device `lowlevel`
     is a no-op and `status` falls back to `LightFX`, calling `LFX_Update()` (`alien-LFX/LFXUtil.cpp:148`).
  5. Record `reg query HKCU\SOFTWARE\Alienfan /v LastPowerStage`. Byte 0 (the last two hex digits)
     is the power mode index `setgmode=0` applies; a missing value means `0`, which is `Manual`.
- **Writes?** **No hardware or firmware writes.** Side effect to note: `ConfigFan::ConfigFan()`
  creates `HKCU\SOFTWARE\Alienfan` (`Sensors`, `Powers`) if the key does not already exist
  (`alienfan-tools/alienfan-shared/ConfigFan.cpp:6-14`).
- **How to undo:** None required on hardware. (If `HKCU\SOFTWARE\Alienfan` did not exist prior to
  testing and clean removal is desired afterwards, export/delete that HKCU key.)
- **When to stop:** Stop the entire plan immediately if Step 1.1 does not print
  `Supported hardware (...) detected`, if `getpower` prints `Power mode error.` or `Manual (0)`
  (the owner opens `alienfan-gui` again at once, does the three steps of precondition 2, and Step 1
  starts over), if `gmode` reports `On` (ask the owner to turn
  G-Mode off with the keyboard key first), if any single read exceeds 5 seconds, or if
  `alienfan-cli` or `alienrgb-cli` exits with a non-zero status code (crash).

---

#### Step 2. Whether a sleeping discrete GPU reports `0` °C

Checks how `alienfan-cli temp` reports the discrete GPU thermistor while the dGPU is powered down in
Optimus / D3cold sleep, so the app never displays a sleeping sensor as `0 °C` (`AGENTS.md`: *"Show a
missing value as "--", never as 0"*).

- **Why this check is needed:** `Control::GetTempValue` maps AWCC WMI temperatures `> 150` to `-1`
  (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:258-261`), leaving `0` unchanged, and
  `parse_temperatures` (`crates/alien-backend/src/cli/fan_output.rs:185-204`) maps only `-1` to
  `None` (`0` parses as `Some(0.0 °C)`).
- **What it runs:**
  1. Disconnect external displays wired directly to the dGPU (or ensure hybrid / Optimus mode is
     active) and close GPU-resident apps so the discrete GPU enters D3cold / idle sleep. Wait 60 s.
  2. Run `alienfan-cli temp` three times, 5 s apart, and record every sensor line verbatim
     (especially `GPU Internal Thermistor` and any ESIF/LHM GPU sensors).
  3. Wake the discrete GPU briefly with a read-only GPU query (for example `nvidia-smi -q -d TEMPERATURE`)
     and immediately run `alienfan-cli temp` once more to compare the awake reading against the
     sleeping reading.
- **Writes?** **No.**
- **How to undo:** None required (reconnect any external display unplugged for Step 2.1).
- **When to stop:** Stop and investigate before proceeding to Phase B if `alienfan-cli temp` hangs,
  crashes, or causes repeated undesired dGPU wakeups that prevent idle operation; record whether a
  sleeping dGPU prints `0`, `-1`, or a last-known temperature so `fan_output.rs` can handle it.

---

#### Step 3. CPU cost and memory cost per poll

Measures steady-state CPU usage (including `WmiPrvSE.exe` provider overhead) and memory footprint of
repeated `alienfan-cli` snapshot spawns against the `< 1 %` idle CPU and `< 80 MB` working-set
targets (`AGENTS.md`; `docs/architecture/ui-design-system.md` §8) and tests candidate control-loop
cadences (§6.5).

- **What it runs:**
  1. Record 60 s of baseline idle CPU % for `WmiPrvSE.exe` and total system idle with no polling
     running (`Get-Counter '\Process(WmiPrvSE*)\% Processor Time'`).
  2. Run a non-overlapping PowerShell loop that invokes the Step 1.2 snapshot command once every
     **5 seconds** (display polling default, `docs/architecture/ui-design-system.md` §8) for
     **2 minutes** (24 polls). Sum user + kernel CPU time of the PowerShell host, spawned
     `alienfan-cli.exe` processes, and the `WmiPrvSE.exe` delta over the 120 s window, and record
     peak private working set.
  3. Repeat for **2 minutes** at **2 seconds** between polls (60 polls), and — only if Step 1.2 p95
     latency was under 400 ms — for **2 minutes** at **1 second** between polls, to measure the CPU
     cost of faster manual-mode fan control ticks.
- **Writes?** **No.**
- **How to undo:** Stop the PowerShell loop (`Ctrl+C` or normal completion); no state is changed.
- **When to stop:** Stop the faster cadence immediately if polls begin overlapping (duration
  approaches the interval), if combined CPU usage exceeds **3 %** sustained during candidate control
  polling (or **1 %** at the 5 s display interval), or if `WmiPrvSE.exe` memory grows monotonically
  (WMI handle leak).

---

### Phase B — Guarded write checks (run only after Phase A passes)

> **Prerequisite for all Phase B steps:** Step 1 confirmed a normal starting BIOS power mode (neither
> `Manual` `0x00` nor `G-Mode` `0xAB`, for example `Level 161 (a1)` or `Level 160 (a0)`) and its
> exact `powers[]` index `<starting_index>`. Step 5 runs before Step 6 so the `setfans=100,100,100,100`
> full-speed failsafe and `setfans=0,0,0,0` reset are proven at the desktop before testing suspend.

#### Step 4. Return to a normal BIOS power mode

Verifies that entering `Manual` (`0x00`) and returning to `<starting_index>` via `setpower` works
reliably and measures total restore + readback time (`CoolingControl::disable`,
`crates/alien-backend/src/control/restore.rs`).

- **What it runs:**
  1. Confirm the machine is idle (CPU and GPU < 65 °C) and read `alienfan-cli getpower gmode rpm temp`.
  2. Prove the index **before** entering Manual mode. While still in the normal mode, run
     `alienfan-cli setpower=<starting_index> getpower` and confirm that `getpower` shows the same raw
     ID as in 4.1. If it does not, stop: the index is wrong. If `getpower` shows `Manual (0)`, run
     `alienfan-cli setfans=100,100,100,100` before stopping.
  3. Enter Manual mode with a full-speed fan floor, in one call:
     `alienfan-cli unlock setfans=100,100,100,100 getpower getfans rpm`. Verify `Power mode: Manual (0)`.
  4. Wait 5 seconds at idle (do **not** start any workload).
  5. Time the restore + readback in one call:
     `alienfan-cli setpower=<starting_index> getpower gmode rpm getfans`, and verify that `getpower`
     reports the exact starting raw ID. If it reports `Manual (0)` or cannot be read, run
     `alienfan-cli setfans=100,100,100,100` and **stop** (never send `setfans=0,0,0,0` in Manual mode).
  6. Only after 4.5 confirmed the starting mode, remove the fan floor:
     `alienfan-cli setfans=0,0,0,0 getpower getfans getfans=raw rpm`. If `getpower` here reports
     `Manual (0)` or cannot be read, run `alienfan-cli setfans=100,100,100,100` and stop.
- **Writes?** **Yes**: thermal mode (`setpower`, `unlock`) and fan boost (`setfans=100,100,100,100`,
  `setfans=0,0,0,0`).
- **How to undo:** Run `alienfan-cli setpower=<starting_index> getpower`. If `getpower` still reports
  `Manual (0)` or fails, run `alienfan-cli setfans=100,100,100,100` and try another normal index confirmed
  in Step 1.3. Only once a normal mode is confirmed, run 4.6.
- **When to stop:** Stop Phase B if 4.3 does not report `Manual (0)` (finish with 4.5 and 4.6), if
  `setpower=<starting_index>` does not restore the exact starting mode on the first attempt, or if
  `getpower` returns `Power mode error.`.

---

#### Step 5. Fan response in Manual mode (step up, 100 % failsafe, and clean reset)

Measures physical fan spin-up latency, cooked/raw boost readback rounding (`boosts_match` accepts
the sent value or one less, `crates/alien-backend/src/control/session.rs:302-308`), full-speed failsafe RPM
(`hold_fans_full`, `crates/alien-backend/src/control/restore.rs:180-189`), and safe boost reset
(`reset_boost`, `crates/alien-backend/src/control/restore.rs:129-143`).

- **Boost scaling:** plain `setfans` values are multiplied by the stored boost calibration
  (`GetFanScale`, at least 100), so `setfans=100,100,100,100` can write a raw boost above 100 and reach more
  than the BIOS `maxrpm`. Record `getfans=raw` as well as `getfans`.
- **What it runs:**
  1. Confirm idle temperatures (< 65 °C). Enter Manual mode with a full-speed floor in one call,
     `alienfan-cli unlock setfans=100,100,100,100 getpower getfans rpm`, and confirm `Manual (0)`.
  2. Run `alienfan-cli setfans=50,50,50,50` (four values: Step 1.1 confirmed four fans). Poll `alienfan-cli rpm getfans getfans=raw temp getpower` every 1 s for 15 s to
     record dead-time until RPM changes, settled RPM at 50 %, and cooked vs raw boost readback.
     Record for each fan that read 0 at the start whether it reacts to a boost.
  3. Run `alienfan-cli setfans=100,100,100,100` and poll `alienfan-cli rpm maxrpm getfans getfans=raw temp`
     every 1 s for 15 s to verify the 100 % failsafe reaches ~`maxrpm`.
  4. Leave Manual mode **before** zeroing boost: run `alienfan-cli setpower=<starting_index>`, then
     **read `alienfan-cli getpower` back and confirm it is NOT `Manual (0)`**.
     - If `getpower` reports `Manual (0)` or cannot be read, run `alienfan-cli setfans=100,100,100,100` and
       **stop** (never send `setfans=0,0,0,0` in Manual mode).
  5. Once `getpower` confirms `<starting_index>`, run `alienfan-cli setfans=0,0,0,0`, then immediately
     read `alienfan-cli getpower getfans getfans=raw rpm` back. (If `getpower` unexpectedly became
     `Manual (0)`, immediately run `alienfan-cli setfans=100,100,100,100` and stop.)
- **Writes?** **Yes** — Manual mode (`unlock`), fan boost (`setfans=50,50,50,50`, `100,100,100,100`, `0,0,0,0`), and
  power mode restore (`setpower=<starting_index>`).
- **How to undo:**
  1. `alienfan-cli setpower=<starting_index>`
  2. Confirm `alienfan-cli getpower` is **not** `Manual (0)` (if it is `Manual` or unreadable, run
     `alienfan-cli setfans=100,100,100,100` and stop).
  3. `alienfan-cli setfans=0,0,0,0` and confirm with `alienfan-cli getpower getfans rpm`.
- **When to stop:** Stop immediately if any temperature exceeds 85 °C during this idle test, if a fan that
  was spinning at the start fails to reach a higher speed within 10 s of
  `setfans=100,100,100,100` (fans that read 0 at the start do not count; only record what they do), if `getfans` reads neither the sent boost
  nor one less, or if `setpower=<starting_index>` fails to leave `Manual (0)`.

---

#### Step 6. Time available before Windows sleep to leave Manual mode

Measures whether Windows gives user-mode processes enough wall-clock time on suspend to finish an
in-flight read plus `CoolingControl::disable` (`setpower` + readback + `setfans=0,0,0,0` + readback)
before freezing threads (`docs/architecture/ui-design-system.md` §6.5; compare legacy in-process
`WM_POWERBROADCAST` / `PBT_APMSUSPEND` in `alienfan-tools/alienfan-gui/alienfan-gui.cpp:536-550`).

- **Prerequisite:** the suspend-listener test harness in item 2 does **not exist yet**. It must be
  written and approved by the owner before this step can run.
- **What it runs:**
  1. Run `powercfg /a` (read-only) to record whether this PC uses **Modern Standby (`S0 Low Power Idle`)**
     or **S3 Standby**, since Modern Standby may require `RegisterSuspendResumeNotification` in
     addition to `WM_POWERBROADCAST`.
  2. Start a minimal timestamped suspend-listener test harness (listening to both
     `WM_POWERBROADCAST` / `PBT_APMSUSPEND` and `RegisterSuspendResumeNotification`) configured to
     execute the Step 5.4–5.5 restore sequence on suspend and write monotonic `Instant` / UTC
     timestamps to a flushed log file before and after each `alienfan-cli` subprocess.
  3. Enter `Manual` mode **with a high fan floor** in one call,
     `alienfan-cli unlock setfans=100,100,100,100 getpower getfans rpm`, so that a freeze before the restore
     leaves the fans at full. This does not cover every case: a freeze between the `getpower` check
     and `setfans=0,0,0,0` can send the zero after wake, so check the state as soon as the PC wakes.
  4. Trigger **Sleep** from the Windows Start menu, wait 20 seconds after fans/screen sleep, wake
     the PC, and immediately run `alienfan-cli getpower gmode getfans rpm`.
  5. Inspect the flushed log timestamps to see whether `setpower=<starting_index>`, `setfans=0,0,0,0`,
     and their readbacks finished **before** the multi-second suspend gap or only completed **after**
     resume, and compare total elapsed pre-suspend time against Step 1.2 + Step 4.5 latencies.
- **Writes?** **Yes** — Manual mode (`unlock`), safe 100 % fan floor (`setfans=100,100,100,100`), sleep
  entry, and restore (`setpower=<starting_index>`, `setfans=0,0,0,0`).
- **How to undo:** Stop the test harness process, then run `alienfan-cli getpower getfans rpm`. If
  `getpower` reports `Manual (0)` **or cannot be read**, first run `alienfan-cli setfans=100,100,100,100`.
  Then, in that case or with non-zero fan boost, run `alienfan-cli setpower=<starting_index> getpower`.
  If the result is `Manual (0)` or still unreadable, leave the fans at 100 % and stop. Only once a
  normal mode is confirmed, run `alienfan-cli setfans=0,0,0,0 getpower getfans`.
- **When to stop:** Stop if the suspend notification does not fire at all on sleep entry, if the
  restore sequence is cut off mid-subprocess before suspend, or if the BIOS resets into an unknown
  or `Manual (0)` state on wake — record the exact timestamps and wake state so the app's sleep
  handler and `BUSY_WAIT` budget can be designed around the measured window.

---

### Phase C — Power-mode ratings, G-Mode, and non-Manual fan boost

#### Step 7. Power-mode sweep, G-Mode check, and fan boost outside Manual (`T1`–`T4`)

Once Steps 1–6 pass and the baseline timings and restore path are confirmed, run the dedicated
power-mode and G-Mode test plan in
[`docs/architecture/power-modes.md` §5 (`T1`–`T4`)](./power-modes.md#5-test-plan-for-the-owners-pc-not-run)
(do not duplicate those steps here):

- **What it runs:** `T1` (mode table verification, shared with Step 1 above), `T2` (approved sweep
  of the exact confirmed normal BIOS mode IDs only, excluding `Manual`), `T3` (`G-Mode` on/off with
  immediate normal-mode restore or keyboard key fallback), and `T4` (60 s check of whether the BIOS
  obeys `setfans` outside `Manual`, guarding `setfans=0,0,0,0` with a prior non-Manual `getpower`
  readback).
- **Writes? / How to undo / When to stop:** Follow the per-test rules, abort thresholds, and
  readback guards in [`docs/architecture/power-modes.md` §5](./power-modes.md#5-test-plan-for-the-owners-pc-not-run)
  and the global emergency stop rules at the top of this document.

---

### Phase D — Find the keyboard light (only for an m16 R1 with a one-zone keyboard)

#### Step 8. Find the light number of the keyboard

The app knows lights `0`, `1`, `2` and the power button `4` of this model from
`alienrgb-gui/Mappings/devices.csv`. That list comes from units with a per-key keyboard, so the number of
a one-zone keyboard is not known, and the names of `0` to `2` are not confirmed on it.

- **What it runs:**
  1. Run `alienrgb-cli lowlevel status`, only after Step 1 found it safe. Write down the device number of
     the `VID#6268, PID#1361` controller (`<dev>`) and its protocol version (`APIv4` is expected).
  2. Set **one light at a time** to red: `alienrgb-cli lowlevel setone=<dev>,3,255,0,0`. Note which part
     of the laptop changed. Then try `0`, `1`, `2`, and, if the keyboard has not changed yet, `5` to `15`.
     **Never send number `4`: it is the power button.**
  3. Record the number that lit the keyboard, and what `0`, `1` and `2` lit.
- **Writes?** **Yes**: lighting. `setone` sends a colour effect and no save command.
- **How to undo:** `alienrgb-cli lowlevel setone=<dev>,<light>,0,0,0` turns that light off. The colour it
  had before cannot be read back; set it again by hand. A restart is expected to bring back the
  controller's stored colours, which is not verified.
- **When to stop:** Stop if the status read shows a device as `(inactive)` (the write commands can crash
  then), if the protocol version is `APIv2` or `APIv3` (they never send a static colour), or if the power
  button changes colour at any number. A number that lights nothing is not a failure.

- **Result (m16 R1, one-zone keyboard, `APIv4`, no per-key device, 2026-12-29):** the keyboard is light
  `3`, by a live test that the orchestrator ran with the owner approving and watching. The owner confirmed the lid logo and the rear ring; ring
  bottom and ring top were not told apart. The app adds light `3` as "Keyboard" on this model when no
  per-key keyboard is found.

---

### Phase E: first start of the preview app

The release package (`scripts/package/`) is the first build that uses the real hardware as soon as it
opens. **Only the owner starts it.** No agent and no CI job runs a packaged build; it is tested by
its contents, its manifest and unit tests of its start checks. Do this step only after Phase A has
passed.

**This version is for testing with the owner at the computer, not for everyday fan control.** The
package `v0.1.0-preview.1` has no helper that gives the fans back after a crash. If that version
crashes or is killed while Maximum fans or curves run, **open the old AlienFan app at once, or
restart the computer.** Later builds have the helper, which is tested in Phase F.

1. **Before.** Close the old AlienFan app with the three steps of precondition 2, and close the old
   lights app (AlienRGB Control) too. Keep a temperature monitor visible.
2. **Install.** Unzip the package, open "Terminal (Admin)" in that folder and run
   `powershell -ExecutionPolicy Bypass -File .\install.ps1`. It checks the file hashes and installs
   into `C:\Program Files\Alienware Tools`. Nothing is set to start with Windows.
3. **First start.** Open "Alienware Tools (preview)" from the Start menu and allow the administrator
   prompt. The name in the prompt says it is unofficial.
4. **What to expect.** The status bar says the hardware is used, not test data. Overview shows the
   four fans, the temperatures and the current power mode, and they match the temperature monitor.
   Control is off ("Read-only"): nothing changes on the computer.
5. **Stop** and close the app if a value is plainly wrong, the power mode reads `Manual`, or a
   temperature stays above 85 °C. Then open the old app again.
6. **When done**, close this app and open the old AlienFan app again.
7. **Uninstall.** Close the app, then run in "Terminal (Admin)":
   `powershell -ExecutionPolicy Bypass -File "$env:ProgramFiles\Alienware Tools\uninstall.ps1"`.
   It asks before it removes the settings. Open the old app again.

---

### Phase F: the crash helper

**Not run.** The helper is a second `alienware-tools.exe` process, started with `--watch` when
control is turned on. If the app dies while the computer is in manual fan mode, the helper leaves
manual mode. So far it was tested only with made-up hardware. Do this phase only after Phase E and
Steps 4 and 5 have passed (Step 10 leaves the computer in manual mode on purpose, so leaving it and
the fans-at-full fallback must be proven first), with a package that contains the helper
(`v0.1.0-preview.1` does not).

**What Task Manager can do to it.** Task Manager's **End task** on the one app row on the
**Details** tab ends only the app, and the helper stays to do its work. **End process tree ends the
helper too**, together with any tool command still running. Then **nothing gives the fans back**:
the computer stays in manual fan mode with the fan boost last written, and nothing adjusts it as the
temperature changes. With Maximum fans that is loud but cool; with your own curve the fans can be
too slow for the next heavy task. Never use End process tree on this app. The **Processes** tab may
show both as one group and end both; this was not checked, so use the Details tab. If both were
ended, go straight to "Back to Balanced by hand". Opening the app again and turning control on and
off does not leave a manual mode that this new start did not set.

**Before both steps.** Do the three steps of precondition 2, close the old lights app, keep a
temperature monitor visible, and check that the computer is in Balanced. Write down the Balanced
index from Step 1.3 (in the report file, the line that ends in `0xA0`). Use **Maximum fans** and
not your own curve: if something fails, the fans stay at full. Stop at once, and use "Back to
Balanced by hand" below, if a temperature stays above 95 °C for 10 seconds or a spinning fan stops.

#### Step 9. Turn control off the normal way

1. Open the app. On **Fans**, press **Maximum fans** and confirm with **Turn control on**. If the
   card asks for a power mode first: press the status bar button **Read-only**, then **Turn control
   on**; under **Custom**, apply Balanced; then press **Maximum fans** and confirm with **Use
   Maximum fans**.
2. See: the status bar says **Control: cooling**, the fans speed up to their highest, **Fans** says
   **Now: Maximum fans**, and the Power mode card on **Overview** says **Manual**.
3. In Task Manager, **Details** tab, add the **Command line** column (right-click a column header,
   **Select columns**). See: two `alienware-tools.exe` rows, one of them with `--watch`.
4. In the app, press the status bar button **Control: cooling**, then **Turn control off**.
5. See: the status bar says **Turning control off…** and then **Read-only**, the Power mode card on
   **Overview** says **Balanced**, the fans slow down, and the row with `--watch` is gone.

If the power mode is not Balanced or the fans stay at full, press **Try again** if the app offers
it. Otherwise use "Back to Balanced by hand". **Do not go on to Step 10.**

#### Step 10. Kill the app while Maximum fans run

1. Turn **Maximum fans** on again as in Step 9. Wait until **Fans** says **Now: Maximum fans**, and
   check in Task Manager that both rows are there.
2. On the **Details** tab, right-click the `alienware-tools.exe` row **without** `--watch` and choose
   **End task**. **Not End process tree.** Confirm.
3. Wait, and watch the fans and the temperature monitor. Expected, not yet measured: within a few
   seconds the fans slow down, and then the `--watch` row disappears. Give it one minute.
4. Open the app again. See: the status bar says **Read-only** and the Power mode card on **Overview**
   says **Balanced**.

It failed if after one minute the fans are still at full, or the card says **Manual**. Use "Back to
Balanced by hand", and write down whether the `--watch` row was still there.

#### Back to Balanced by hand

**First, let the helper finish**, so that two programs do not write at once. In Task Manager, wait
until the `--watch` row is gone. If it is still there after two minutes, choose **End task** on it.
Skip the wait if the temperature limit above was reached and the fans are **not** at full.

**First way: the old app.** Close the new app (close its window). Open the old AlienFan app and,
in **Power mode**, choose **Level 160**. Check that its fans slow down.

**Second way: the tool**, if the old app does not help. In "Terminal (Admin)":

```powershell
Set-Alias alienfan-cli "$env:ProgramFiles\Alienware Tools\alienfan-cli.exe"
alienfan-cli getpower
```

1. Set Balanced with its index from Step 1.3, the line that ends in `0xA0`:
   `alienfan-cli setpower=<balanced_index> getpower`.
2. Only if `getpower` now shows level `a0`, remove the fan boost:
   `alienfan-cli setfans=0,0,0,0 getpower getfans`.
3. If it shows `Manual` or cannot be read, run `alienfan-cli setfans=100,100,100,100`, leave the fans
   at full and restart the computer. **Never send `setfans=0,0,0,0` in Manual mode.** After the
   restart, check the power mode before any heavy work.

---

### Phase G: first use of Full Gaming

With the owner at the PC, after Phase F. Not run yet.

1. Turn control on in Balanced, then press Full Gaming. The card is marked only once G-Mode is
   read as on. Check by ear and by the RPM readings that both fans really reach full speed.
2. Leave it by another card. The app turns G-Mode off, which on this PC passes through `Manual`
   for a moment, and applies the chosen mode. Check that the power mode reads as chosen, G-Mode as
   off, the fans slow down and the CPU boost mode is the one from before.
3. Press Full Gaming again and close the app. Check the same things with `alienfan-cli getpower`
   and `alienfan-cli gmode`.
4. If `getpower` reads `Manual` or cannot be read at any step, follow the global emergency stop.

## Open question for lighting writes

Does a colour sent by the app show on this PC while Dell's LightFX library is loaded? The source says
the commit packet may be skipped (`backend-contract.md`, section 3.3). Answer it only with a lighting
write the owner approves; the app reports "Sent, not confirmed" either way.

#### Step 11. A light change while fan curves run

The light tool and the fan tool have not been run at the same moment on this PC. With the owner at
the PC and the fan curves running, change the light colour once. Check that the lights change, that
the fan speeds still follow the curve and that neither tool reports an error. If the fans stop
following, turn control off.

---

## Recording results

After the owner runs any subset of Steps 1–11, record the measured numbers (command latencies,
sleeping-GPU `temp` output, CPU % per cadence, restore duration, pre-sleep window, and `T2`–`T4`
outcomes) in `docs/architecture/power-modes.md` and `docs/architecture/ui-design-system.md` (§6.5
and §8) before enabling `CliBackend` in `src-gpui`.
