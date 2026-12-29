# Power modes, G-Mode and the "Max" plan

Status: research only. **No command in this document was run on real hardware.** Nothing here is
"measured" yet; the test plan in section 5 is how the owner's PC gets measured.

Scope: what the BIOS power modes mean, how loud, fast and hot each one is, whether G-Mode already
gives a "Max" mode, and whether extra fan speed works outside Manual mode. If this document and the
C++ source disagree, the source wins (see `AGENTS.md`).

## 1. Sources

| Tag | Source | Trust |
|---|---|---|
| **Kernel** | Linux `drivers/platform/x86/dell/alienware-wmi-wmax.c` (`AWCC_PROFILE_*` constants, `awcc_profile_to_pprof`, `awcc_dmi_table`). It talks to the same AWCC WMI interface as this tool, and the Linux driver authors name the profiles. | High for names and IDs |
| **Upstream doc** | `Doc/alienfan-gui.md` and `Doc/alienfan-cli.md` in this repository. | High for what the tool does, not a measurement |
| **Upstream code** | `alienfan-tools/alienfan-SDK_v2/alienfan-SDK.cpp`, `alienfan-tools/alienfan-mon/MonHelper.cpp`, `alienfan-tools/alienfan-shared/ConfigFan.cpp`. | High |
| **Backend** | `crates/alien-backend/src/control/g_mode.rs`, `crates/alien-backend/src/control/restore.rs`, `crates/alien-core` (`PowerMode`). | High for what this app does |
| **Owner report** | Modes listed by `alienfan-gui` on the owner's PC: `Manual`, `Level 160` to `Level 164`, and `G-Mode`, with `Level 161` active when reported. | High for which mode IDs exist on this PC; does not prove friendly names |
| **Dell AWCC summary** | General descriptions of Alienware Command Center thermal modes. Found through a web summary, not checked against a primary Dell page. | Low. Used only as a hint for ratings |

Every rating below is tagged:

- **documented**: a source above states it.
- **estimated**: inferred from the mode name and typical laptop behaviour. Not checked.
- **measured**: taken from a test on the owner's PC. There are none yet.

## 2. What the modes are

The BIOS reports a list of mode IDs. The tool shows them as `Manual` (always first, raw `0`) followed
by the IDs the BIOS lists, and `G-Mode` last when supported
(`alienfan-SDK_v2/alienfan-SDK.cpp:175-194`, `Doc/alienfan-gui.md:10-11`). Which IDs exist differs by
model, so the app must read the list from the BIOS and never assume it.

The tool does **not** know friendly names. For an unnamed mode it prints `Level N`
(`alienfan-shared/ConfigFan.cpp:149-153`), for example `Level 160 (a0)`. The friendly names below
come from the kernel driver.

| Raw ID | Name (Kernel) | Notes |
|---|---|---|
| `0x00` | Manual (tool) / Custom (Kernel) | The app reads "Manual"; "Custom" is the kernel's own name. The only mode where this tool controls the fans. Fixed first entry (`alienfan-SDK_v2/alienfan-SDK.cpp:179`) |
| `0xA0` | Balanced | Default-style mode. The tool also uses `0xA0` as the mode it returns to when leaving G-Mode (`MonHelper.cpp:105`) |
| `0xA1` | Balanced Performance | |
| `0xA2` | Cool | |
| `0xA3` | Quiet | |
| `0xA4` | Performance | |
| `0xA5` | Low Power | |
| `0xAB` | G-Mode | Special. Not listed in every model's ID list; the kernel handles it through a per-model flag |
| `0x96`-`0x99` | Legacy Quiet, Balanced, Balanced Performance, Performance | Older models only |

On this PC, the mode list is **reported by the owner** (from `alienfan-gui`, which lists
`acpi->powers` followed by `G-Mode` at `alienfan-curve/FanCurve.cpp:351-358`): `Manual` (`0x00`),
`Level 160` (`0xA0`), `Level 161` (`0xA1`, active when reported), `Level 162` (`0xA2`),
`Level 163` (`0xA3`), `Level 164` (`0xA4`), and `G-Mode` (`0xAB`). While those raw IDs match the
table above, **the friendly names from the Linux kernel driver (`Balanced`, `Balanced Performance`,
`Cool`, `Quiet`, `Performance`) are not proven on this PC**.

> The sample output in `backend-contract.md` section 7.1 (`Power mode: Level 160 (a0)`, 4 power
> states) is **reconstructed from format strings**, not captured. Do not treat it as the owner's list.

## 3. Ratings

Scale: 1 to 5. Noise: 5 is loudest. Performance: 5 is fastest. Heat: 5 is hottest.
The app uses this same scale (5 = loudest, fastest, hottest). All ratings are relative to the other
modes on the same PC.

| Mode | Noise | Performance | Heat | Basis |
|---|---|---|---|---|
| Low Power (`0xA5`) | 1 (estimated) | 1 (estimated) | 1 (estimated) | Name only |
| Quiet (`0xA3`) | 1 (estimated) | 2 (estimated) | 2 (estimated) | Name only |
| Cool (`0xA2`) | 2 (estimated) | 2 (estimated) | 2 (estimated) | Name only. Dell summary says it targets chassis surface temperature |
| Balanced (`0xA0`) | 3 (estimated) | 3 (estimated) | 3 (estimated) | Name only |
| Balanced Performance (`0xA1`) | 3 (estimated) | 4 (estimated) | 4 (estimated) | Name only |
| Performance (`0xA4`) | 4 (estimated) | 4 (estimated) | 4 (estimated) | Name only |
| G-Mode (`0xAB`) | 5 (documented) | 5 (documented) | 4 (estimated) | `Doc/alienfan-gui.md:10`: "accelerate performance ... but set fans to maximal RPMs". Heat is lower than the performance gain suggests because the fans run at maximum |
| Manual (`0x00`) | depends on curve | depends on BIOS limits | depends on curve | Fans follow the user curve. Performance limits come from the BIOS |

Only G-Mode has any documented rating. The rest is an ordering guess from names; show them in the
app only when marked "Estimated", never as measured facts. Test T2 replaces them with measured
values.

## 4. The "Max" plan

### 4.1 Does G-Mode already do it?

**Yes, as far as the sources go.**

- Upstream doc: G-Mode "accelerate[s] performance of the system, but set[s] fans to maximal RPMs
  available" (`Doc/alienfan-gui.md:10`).
- Upstream code: `SetGMode(true)` first sets raw mode `0xAB`, then calls the G-Mode WMI method
  (`alienfan-SDK_v2/alienfan-SDK.cpp:288-296`). `GetGMode()` reports on when the raw mode is `0xAB`
  (`:298-304`).
- Kernel: G-Mode is the Game Shift toggle (WMI method `0x25`) plus profile `0xAB`, and it maps to the
  "performance" profile.
- Backend: `CoolingControl::set_g_mode` already exists with a permit, a readback and a rule that it
  never ends in Manual without an error (`crates/alien-backend/src/control/g_mode.rs`). Leaving G-Mode
  can need the keyboard key (`BackendError::GModeNeedsKeyboard`).

**Not known:** whether "maximal RPMs available" means 100 % or the extra range above 100 % that
`Check Max. boost` can find in Manual mode (`Doc/alienfan-gui.md`, "Check Max. boost"; `Doc/alienfan-cli.md`, `setover`). Test T3 measures it.

### 4.2 Does extra fan speed work outside Manual?

**Documented answer: no.** `Doc/alienfan-gui.md:13`: "Fans can only be controlled if Power Mode set
to "Manual", and will be defined by BIOS value at other modes!"

**What the code does anyway:** the fan-curve thread starts only in Manual, unless the registry value
`ForceControl` is `1` (default `0`): `MonHelper.cpp:56`, `:72`, `:218`; `ConfigFan.cpp:56,114`.
`ForceControl` makes the tool *send* boost values in other modes. Nothing in the repository shows
that the BIOS *obeys* them. That is **unknown**, and a failed attempt is silent: the tool's exit
codes prove nothing (`AGENTS.md`). Test T4 checks it with a RPM readback.

### 4.3 Options

| Option | What it does | Risk |
|---|---|---|
| A. "Max" is G-Mode | One guarded call that already exists. BIOS decides fans and limits | Lowest. BIOS keeps its own thermal protection. Leaving G-Mode may need a key press |
| B. Manual + fans at 100 % | Fan floor 100 % through the existing guarded fan path. Performance limits stay as the BIOS sets them | Low. Loud, but the app controls it. Must always restore a normal mode |
| C. G-Mode + `ForceControl` extra boost | Try fan boost above what G-Mode gives | Unverified. If the BIOS ignores it, nothing changes; if it half-obeys, fans and mode state can disagree |

### 4.4 Recommendation

1. **Ship "Max" as an alias of G-Mode (option A)**, shown only when `capabilities.g_mode` is true.
   No new write path. Reuse `CoolingControl::set_g_mode`, its permit, and its readback.
2. If the owner wants more fan than G-Mode, offer **option B** as a separate explicit choice, never
   automatic, and keep the existing rule: if returning to a normal mode fails, set every fan to 100
   and report it.
3. **Do not build option C** and do not set `ForceControl` from the app until T4 shows the BIOS
   obeys fan writes outside Manual. If T4 passes, record the result here first and decide again.
4. Label unmeasured power-mode ratings in the UI as "Estimated" (the exact word the app shows), and
   replace them with measured values only after T2.

## 5. Test plan for the owner's PC (not run)

Do not run any of this without the owner's approval for each test. `AGENTS.md` forbids running the
vendor tools or `CliBackend` on real hardware without it, and some commands that look read-only
write. Before starting, **the owner closes `alienfan-gui.exe`** (and any other fan-control program)
first, because two programs would fight over the fans and power modes (`Doc/alienfan-cli.md:40`).
We never close or stop `alienfan-gui.exe` ourselves (`AGENTS.md`).

Setup: AC power, laptop on a hard flat surface, room quiet, `alienfan-gui.exe` closed by the owner,
a phone sound meter 30 cm from the keyboard, and a temperature and clock logger already trusted by
the owner. Record the starting mode in T1 with `alienfan-cli getpower gmode` (expected normal mode,
such as the owner-reported `Level 161 (a1)`) and its verified index so it can be restored.

Abort at once if any CPU or GPU temperature stays above 95 °C for 10 seconds, a fan that was
spinning before reads 0 RPM under load (T1 records which fans already read 0; they do not
count), or a command prints an error (a missing `LastPowerStage` value in T1 is not one). Then restore the starting mode according to the state:

- **Not in G-Mode:** `setpower=<starting_index>`, then read `getpower` back.
- **In G-Mode:** `setpower` alone does **not** turn G-Mode fully off. Use the keyboard G-Mode key.
  Only if the T3 preconditions hold (known starting index, and `LastPowerStage` byte 0 at least 1
  and below the number of power states; 0 is Manual) may you instead run, in one call,
  `alienfan-cli setgmode=0 setpower=<starting_index> getpower gmode`. A readback cannot catch a
  skipped `setgmode=0`:
  `GetGMode()` only checks whether the raw power mode is `0xAB` (or the read failed)
  (`alienfan-SDK_v2/alienfan-SDK.cpp:298-304`), so `gmode` prints `Off` after `setpower` alone.

If `getpower` then reports `Manual (0)` or cannot be read, set every fan to `100`
(`setfans=100,100,100,100`). These commands are for this PC, which has four fans; `setfans` needs
one value per fan, and with too few it writes nothing and prints `Incorrect arguments count`. After
every `setfans`, check for one `boost set` line per fan; if any is missing, apply the starting mode
at once and abort. How to call the
tool is in [`hardware-test-plan.md`](./hardware-test-plan.md#preconditions-and-global-safety-rules).

| Test | Steps | Writes? | Output |
|---|---|---|---|
| T1. Probe | Owner approves first. Run `alienfan-cli` with no action to print detected counts and feature flags, `alienfan-cli getpower gmode rpm maxrpm temp` for the baseline snapshot, and a read-only `ROOT\WMI:AWCCWmiMethodFunction.Thermal_Information` (`sub = 3`, matching `Probe()` at `alienfan-SDK_v2/alienfan-SDK.cpp:178-195` and `alienfan-SDK_v2/alienfan-controls.h:25`) query to record the exact `powers[]` index-to-raw-ID table without writing (the exact call is in [`hardware-test-plan.md`](./hardware-test-plan.md) Step 1.3). Record `LastPowerStage` with `reg query HKCU\SOFTWARE\Alienfan /v LastPowerStage`: byte 0 is the lowest byte (last two hex digits), and a missing value means the tool uses `0`, which is `Manual` | Read-only in intent (creates `HKCU\SOFTWARE\Alienfan` if absent). Owner approves first | Confirms the exact mode IDs and their `powers[]` indexes on this PC (owner-reported: `0xA0` Level 160, `0xA1` Level 161, `0xA2` Level 162, `0xA3` Level 163, `0xA4` Level 164, plus `0x00` Manual and `G-Mode`) and records the starting normal mode, `LastPowerStage` byte 0 and which fans read 0 RPM. Stop unless the tool reports exactly 4 fans |
| T2. Mode sweep | Test **only** the exact normal BIOS mode IDs confirmed in T1 (on this PC: `0xA0` / `Level 160`, `0xA1` / `Level 161`, `0xA2` / `Level 162`, `0xA3` / `Level 163`, `0xA4` / `Level 164`). **`Manual` (`0x00`) is excluded** (`G-Mode` is tested in T3). **Never step through indexes** (`0, 1, 2, ...`). **The owner approves each test** before it runs. For each approved mode ID: apply its verified T1 index with `setpower=<verified_index>` and immediately confirm the expected raw hex ID with `getpower`; idle 3 min; run a fixed 5 min CPU plus GPU load; log RPM, temps, clocks, package power, and noise in dB | Yes (power mode) | Replaces every "Estimated" rating for `0xA0`–`0xA4` with "measured" and checks whether behaviour matches the Linux kernel names. Finish by restoring and reading back the starting normal mode |
| T3. G-Mode | Owner approves first. Leaving G-Mode via `setgmode=0` applies `acpi.powers[fan_conf.prof.powerStage]` (`HKCU\SOFTWARE\Alienfan` `LastPowerStage` byte 0; `alienfan-cli.cpp:280-282`), which defaults to index `0` and **can land in `Manual` mode** (or read out of bounds if byte 0 `>= powers.size()`). **If there is no known normal starting mode** (with a verified index from T1 and the `LastPowerStage` byte 0 recorded in T1 at least 1 and `< powers.size()`; byte 0 `0` is `Manual`), **do not turn G-Mode off by command; use the keyboard G-Mode key**. Otherwise: `setgmode=1`; read `getpower gmode rpm maxrpm`; run the T2 load for 5 min; **leave G-Mode and apply the known starting normal mode in one call: `alienfan-cli setgmode=0 setpower=<starting_index> getpower gmode`** (if the mode is `Manual (0)` or unreadable, run `setfans=100,100,100,100` and stop) | Yes (G-Mode and power mode) | Whether G-Mode RPM equals `maxrpm`, and confirmed return to the known normal mode without remaining in `Manual` |
| T4. Extra fan outside Manual | Only after T3; owner approves first. Confirm a normal mode with `getpower` (for example `Level 160 (a0)`, not `Manual`), run `setfans=100,100,100,100` for at most 60 s with no load, and compare `rpm` before and after. A `setfans` value of 100 is scaled by the stored boost calibration (`GetFanScale`, `max(stored maxBoost, 100)`; `alienfan-cli.cpp:263-267`, `ConfigFan.cpp:160-162`), so with a stored `Boost-<fan>` value the raw boost written can be above 100. Plain `getfans` hides this, so also record `getfans=raw`. **Before `setfans=0,0,0,0`, read `getpower` back and confirm that the power mode is not `Manual (0)`. If it is `Manual` or cannot be read, set the fans to `100` (`setfans=100,100,100,100`) and stop.** Only if `getpower` confirms a non-Manual mode, run `setfans=0,0,0,0` and read `getpower` and `getfans` back (if `Manual` or unreadable afterwards, set `setfans=100,100,100,100` and stop, matching `crates/alien-backend/src/control/restore.rs:129-143`) | Yes (fan boost) | Yes or no: does the BIOS obey fan writes outside Manual. Skip `ForceControl` entirely; this test calls the CLI directly |

Pass criteria: every test ends with the starting mode restored and read back; T2 and T3 numbers
logged; T4 result recorded as "obeyed", "ignored" or "unclear", never guessed.

## 6. Follow-ups

- Run the plan, then update the ratings and tags in section 3.
- Backend: map known raw IDs to the kernel names for display; keep `Level N` for unknown IDs.
- UI: show the BIOS mode list as read, hide modes the BIOS does not list.

## 7. Full Gaming

The fifth choice turns G-Mode on, which runs the fans itself, and sets the CPU boost mode to
Aggressive while plugged in. The app writes no fan curve and no fan value with it.

- Order: running curves end first, by a change to a normal power mode. Then the boost mode, then
  G-Mode. A boost mode that fails does not hold G-Mode back; each part is reported.
- Any other choice, a profile, and turning control off leave it: G-Mode goes off through its own
  command, then the chosen mode is written. A boost mode that is still the one Full Gaming wrote
  goes back to what it was. Turning control off puts back the values from before control.
- It counts as on only while the computer reports G-Mode on.
- The app cannot read the power source. On battery the boost part has no effect.
- With index 0 stored by the vendor tool, turning G-Mode off passes through manual mode. Before
  that command, whether a choice, control off, sleep or closing sends it, the crash helper is told,
  and it is released once a normal mode is read.
- If the app dies while G-Mode is on, G-Mode stays on: it is a firmware mode that cools itself, so
  the crash helper does nothing. The raised boost mode is offered back by the boost crash record.
- A profile may keep this choice. Such a settings file has version 5, so that an app that does not
  know the value leaves the file alone.
