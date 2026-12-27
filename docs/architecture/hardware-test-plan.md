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
2. **Owner closes other fan tools first.** Before Step 1, **the owner closes `alienfan-gui.exe`**
   (and any other fan- or lighting-control program) so two programs do not fight over power modes or
   fan speeds (`Doc/alienfan-cli.md:40`). Agents and the app never close or stop `alienfan-gui.exe`
   themselves (`AGENTS.md`).
3. **Environment.** Connect AC power, place the laptop on a hard flat surface, open an elevated
   Administrator PowerShell (`alienfan-cli.exe` embeds `RequireAdministrator`; non-elevated launches
   fail with Win32 error `740`, `crates/alien-backend/src/cli/mod.rs:19,165-167`), and keep a
   trusted external temperature monitor visible.
4. **Exit codes prove nothing.** `alienfan-cli` and `alienrgb-cli` return exit code `0` on every
   error (`docs/architecture/backend-contract.md` §1). Every write must be confirmed by reading the
   state back (`getpower`, `gmode`, `getfans`, `rpm`).
5. **Global emergency stop.** Stop immediately if any CPU or GPU temperature stays above **95 °C**
   for 10 seconds, if any fan reads **0 RPM** under load, or if `alienfan-cli` prints
   `Hardware not compatible.`, `Power mode error.`, `Unlock failed!`, or crashes. On any abort after
   a write:
   - **Not in G-Mode:** apply the starting normal BIOS power mode recorded in Step 1
     (`alienfan-cli setpower=<starting_index>`) and read `alienfan-cli getpower` back.
   - **In G-Mode:** `setpower` alone does not turn G-Mode fully off, and `gmode` still prints `Off`
     afterwards. Use the keyboard G-Mode key, or the guarded `setgmode=0` sequence in
     [`power-modes.md` §5](./power-modes.md#5-test-plan-for-the-owners-pc-not-run).
   - If `getpower` still reports `Manual (0)` or cannot be read, immediately run
     `alienfan-cli setfans=100,100` (`AGENTS.md`; `crates/alien-backend/src/control/restore.rs:78-80,152-159`)
     and leave the fans at 100 % until a normal mode is restored.

---

## Ordered checklist

### Phase A — Read-only checks (run first)

#### Step 1. Baseline probe, tool response time, and RGB read-safety check

Measures single-invocation latency of the vendor tools so `ProcessLimits::timeout`
(`crates/alien-backend/src/process.rs:16-20`), `BUSY_WAIT` (`crates/alien-backend/src/cli/write.rs:14`),
and the fan-control loop deadline (`docs/architecture/ui-design-system.md` §6.5) can be set from
real numbers, and records the starting normal power mode and `powers[]` index table for Phase B.

- **What it runs:**
  1. Time one cold probe run and 20 sequential warm runs (`Measure-Command`) of `alienfan-cli` with
     no arguments (`PROBE_ARGS`, `crates/alien-backend/src/cli/mod.rs:25,84-87`). Record banner
     capabilities (`<F> fans, <S> sensors, <P> power states[, G-Mode][, TCC][, XMP][, Lights]`) and
     min / median / p95 / max wall-clock duration in milliseconds.
  2. Time 20 sequential runs of the full snapshot batch used by `CliBackend::snapshot`
     (`crates/alien-backend/src/cli/mod.rs:26-33,89-100`):
     ```powershell
     alienfan-cli rpm maxrpm getfans getfans=raw temp getpower gmode
     ```
     Add `gettcc` and `getxmp` to the end only if the Step 1.1 banner listed `TCC` and `XMP`.
     Record min / median / p95 / max duration, the starting power mode line (`Power mode: <Name> (<rawHex>)`),
     and G-Mode state (`G-mode is Off` expected before writes).
  3. Query `ROOT\WMI:AWCCWmiMethodFunction.Thermal_Information` read-only with `sub = 3`
     (`alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp:178-195`,
     `alienfan-tools/alienfan-SDK_v2/alienfan-controls.h:25`) to record the exact `powers[]`
     index-to-raw-ID table (`0 -> 0x00` Manual, plus each normal BIOS mode index such as
     `1 -> 0xA0`, `2 -> 0xA1`, ...), and note `<starting_index>` for the active normal mode.
  4. Check `reg query HKCU\SOFTWARE\Alienfx_SDK` read-only (`crates/alien-backend/src/cli/registry.rs:14-31,52-76`).
     **Only if** at least one `Light<dev>-<id>` subkey or `Dev#<vid>_<pid>` / `DevWhite#...` /
     `DevBright#...` value exists (with all names and values under 255 bytes), time 5 runs of
     `alienrgb-cli lowlevel status` (`crates/alien-backend/src/cli/mod.rs:34,127-136`). If no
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
  (ask the owner to select a normal BIOS mode first), if `gmode` reports `On` (ask the owner to turn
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
> exact `powers[]` index `<starting_index>`. Step 5 runs before Step 6 so the `setfans=100,100`
> full-speed failsafe and `setfans=0,0` reset are proven at the desktop before testing suspend.

#### Step 4. Return to a normal BIOS power mode

Verifies that entering `Manual` (`0x00`) and returning to `<starting_index>` via `setpower` works
reliably and measures total restore + readback time (`CoolingControl::disable`,
`crates/alien-backend/src/control/restore.rs:61-97,170-182`).

- **What it runs:**
  1. Confirm the machine is idle (CPU and GPU < 65 °C) and read `alienfan-cli getpower gmode rpm temp`.
  2. Enter Manual mode: `alienfan-cli unlock`, then immediately read `alienfan-cli getpower` and
     verify `Power mode: Manual (0)`.
  3. Wait 5 seconds at idle (do **not** start any workload and do **not** set low fan boosts).
  4. Time the restore + readback: run `alienfan-cli setpower=<starting_index>`, then immediately run
     `alienfan-cli getpower gmode rpm getfans` and verify `getpower` reports the exact starting raw
     hex ID (not `Manual (0)`).
- **Writes?** **Yes** — EC/BIOS thermal mode (`unlock` -> `0x00`, then `setpower=<starting_index>`).
- **How to undo:** Run `alienfan-cli setpower=<starting_index>` and confirm with
  `alienfan-cli getpower`. If `getpower` still reports `Manual (0)` or fails, run
  `alienfan-cli setfans=100,100` and try another normal index confirmed in Step 1.3.
- **When to stop:** Stop Phase B immediately if `unlock` fails to report `Manual (0)`, if
  `setpower=<starting_index>` does not restore the exact starting mode on the first attempt, or if
  `getpower` returns `Power mode error.`.

---

#### Step 5. Fan response in Manual mode (step up, 100 % failsafe, and clean reset)

Measures physical fan spin-up latency, cooked/raw boost readback rounding (`boosts_match` accepts
the sent value or one less, `crates/alien-backend/src/control/session.rs:260-266`), full-speed failsafe RPM
(`hold_fans_full`, `crates/alien-backend/src/control/restore.rs:152-159`), and safe boost reset
(`reset_boost`, `crates/alien-backend/src/control/restore.rs:101-111`).

- **Boost scaling:** plain `setfans` values are multiplied by the stored boost calibration
  (`GetFanScale`, at least 100), so `setfans=100,100` can write a raw boost above 100 and reach more
  than the BIOS `maxrpm`. Record `getfans=raw` as well as `getfans`.
- **What it runs:**
  1. Confirm idle temperatures (< 65 °C). Run `alienfan-cli unlock` and confirm `Manual (0)` with
     `alienfan-cli getpower`.
  2. Run `alienfan-cli setfans=50,50` (adjusting argument count to match `<F>` fans from Step 1.1 if
     `<F> != 2`). Poll `alienfan-cli rpm getfans getfans=raw temp getpower` every 1 s for 15 s to
     record dead-time until RPM changes, settled RPM at 50 %, and cooked vs raw boost readback.
  3. Run `alienfan-cli setfans=100,100` and poll `alienfan-cli rpm maxrpm getfans getfans=raw temp`
     every 1 s for 15 s to verify the 100 % failsafe reaches ~`maxrpm`.
  4. Leave Manual mode **before** zeroing boost: run `alienfan-cli setpower=<starting_index>`, then
     **read `alienfan-cli getpower` back and confirm it is NOT `Manual (0)`**.
     - If `getpower` reports `Manual (0)` or cannot be read, run `alienfan-cli setfans=100,100` and
       **stop** (never send `setfans=0,0` in Manual mode).
  5. Once `getpower` confirms `<starting_index>`, run `alienfan-cli setfans=0,0`, then immediately
     read `alienfan-cli getpower getfans getfans=raw rpm` back. (If `getpower` unexpectedly became
     `Manual (0)`, immediately run `alienfan-cli setfans=100,100` and stop.)
- **Writes?** **Yes** — Manual mode (`unlock`), fan boost (`setfans=50,50`, `100,100`, `0,0`), and
  power mode restore (`setpower=<starting_index>`).
- **How to undo:**
  1. `alienfan-cli setpower=<starting_index>`
  2. Confirm `alienfan-cli getpower` is **not** `Manual (0)` (if it is `Manual` or unreadable, run
     `alienfan-cli setfans=100,100` and stop).
  3. `alienfan-cli setfans=0,0` and confirm with `alienfan-cli getpower getfans rpm`.
- **When to stop:** Stop immediately if any temperature exceeds 85 °C during this idle test, if fans
  fail to spin up within 10 s of `setfans=100,100`, if `getfans` reads neither the sent boost
  nor one less, or if `setpower=<starting_index>` fails to leave `Manual (0)`.

---

#### Step 6. Time available before Windows sleep to leave Manual mode

Measures whether Windows gives user-mode processes enough wall-clock time on suspend to finish an
in-flight read plus `CoolingControl::disable` (`setpower` + readback + `setfans=0,0` + readback)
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
  3. Enter `Manual` mode **with a high safe fan floor** (`alienfan-cli unlock`, then
     `alienfan-cli setfans=100,100`, confirmed via `alienfan-cli getpower getfans rpm`) so that even
     if Windows freezes the restore mid-flight, the machine is never left with low fans.
  4. Trigger **Sleep** from the Windows Start menu, wait 20 seconds after fans/screen sleep, wake
     the PC, and immediately run `alienfan-cli getpower gmode getfans rpm`.
  5. Inspect the flushed log timestamps to see whether `setpower=<starting_index>`, `setfans=0,0`,
     and their readbacks finished **before** the multi-second suspend gap or only completed **after**
     resume, and compare total elapsed pre-suspend time against Step 1.2 + Step 4.4 latencies.
- **Writes?** **Yes** — Manual mode (`unlock`), safe 100 % fan floor (`setfans=100,100`), sleep
  entry, and restore (`setpower=<starting_index>`, `setfans=0,0`).
- **How to undo:** After wake, verify `alienfan-cli getpower getfans rpm`. If the machine woke in
  `Manual (0)` or with non-zero fan boost, run `alienfan-cli setpower=<starting_index>`, confirm
  `alienfan-cli getpower` is not `Manual (0)` (else `setfans=100,100` and stop), then run
  `alienfan-cli setfans=0,0` and read back `getpower getfans`. Stop the test harness process.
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
  obeys `setfans` outside `Manual`, guarding `setfans=0,0` with a prior non-Manual `getpower`
  readback).
- **Writes? / How to undo / When to stop:** Follow the per-test rules, abort thresholds, and
  readback guards in [`docs/architecture/power-modes.md` §5](./power-modes.md#5-test-plan-for-the-owners-pc-not-run)
  and the global emergency stop rules at the top of this document.

---

## Recording results

After the owner runs any subset of Steps 1–7, record the measured numbers (command latencies,
sleeping-GPU `temp` output, CPU % per cadence, restore duration, pre-sleep window, and `T2`–`T4`
outcomes) in `docs/architecture/power-modes.md` and `docs/architecture/ui-design-system.md` (§6.5
and §8) before enabling `CliBackend` in `src-gpui`.
