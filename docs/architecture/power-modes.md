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
| **Backend** | `crates/alien-backend/src/control/g_mode.rs`, `crates/alien-core` (`PowerMode`). | High for what this app does |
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
| `0x00` | Manual (tool) / Custom (Kernel) | The only mode where this tool controls the fans. Fixed first entry (`alienfan-SDK_v2/alienfan-SDK.cpp:179`) |
| `0xA0` | Balanced | Default-style mode. The tool also uses `0xA0` as the mode it returns to when leaving G-Mode (`MonHelper.cpp:105`) |
| `0xA1` | Balanced Performance | |
| `0xA2` | Cool | |
| `0xA3` | Quiet | |
| `0xA4` | Performance | |
| `0xA5` | Low Power | |
| `0xAB` | G-Mode | Special. Not listed in every model's ID list; the kernel handles it through a per-model flag |
| `0x96`-`0x99` | Legacy Quiet, Balanced, Balanced Performance, Performance | Older models only |

Which of these exist on the owner's Alienware m16 R1 is **unknown until the probe in test T1 runs**.
The kernel marks the m16 R1 as a model with G-Mode support (`g_series_quirks`, `gmode = true`).

> The sample output in `backend-contract.md` section 7.1 (`Power mode: Level 160 (a0)`, 4 power
> states) is **reconstructed from format strings**, not captured. Do not treat it as the owner's list.

## 3. Ratings

Scale: 1 to 5. Noise: 5 is loudest. Performance: 5 is fastest. Heat: 5 is hottest.
All ratings are relative to the other modes on the same PC.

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

Only G-Mode has any documented rating. The rest is an ordering guess from names. Do not show these
numbers in the app as facts. Test T2 replaces them with measured values.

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
4. Label power-mode ratings in the UI as "typical", and replace them with measured values only after
   T2.

## 5. Test plan for the owner's PC (not run)

Do not run any of this without the owner's approval for each test. `AGENTS.md` forbids running the
vendor tools or `CliBackend` on real hardware without it, and some commands that look read-only
write. Leave other fan or light tools running; do not stop them.

Setup: AC power, laptop on a hard flat surface, room quiet, a phone sound meter 30 cm from the
keyboard, a temperature and clock logger already trusted by the owner. Record the starting mode with
`alienfan-cli getpower gmode` so it can be restored.

Abort at once, and restore the starting mode, if any CPU or GPU temperature stays above 95 °C for
10 seconds, a fan reads 0 RPM under load, or a command prints an error.

| Test | Steps | Writes? | Output |
|---|---|---|---|
| T1. Probe | Run `alienfan-cli` with no action to print the detected power states and features. Run `getpower`, `gmode`, `rpm`, `maxrpm`, `temp` | Read-only in intent. Owner confirms first | The real mode ID list and which friendly names apply. Confirms G-Mode support |
| T2. Mode sweep | For each mode from T1: apply with `setpower=<index>`; idle 3 min; then a fixed 5 min CPU plus GPU load; log RPM, temps, clocks, package power, and noise in dB | Yes (power mode) | Replaces every "estimated" rating with "measured". Finish by restoring the starting mode |
| T3. G-Mode | `setgmode=1`; read `getpower`, `gmode`, `rpm`, `maxrpm`; run the T2 load for 5 min; `setgmode=0`; read back `getpower` | Yes (G-Mode) | Whether G-Mode RPM equals `maxrpm`. Whether turning it off returns to the starting mode |
| T4. Extra fan outside Manual | Only after T3. In Balanced mode, run `setfans=100,100` for at most 60 s with no load. Compare `rpm` before and after. Then `setfans=0,0` and read back | Yes (fan boost) | Yes or no: does the BIOS obey fan writes outside Manual. Skip `ForceControl` entirely; this test calls the CLI directly |

Pass criteria: every test ends with the starting mode restored and read back; T2 and T3 numbers
logged; T4 result recorded as "obeyed", "ignored" or "unclear", never guessed.

## 6. Follow-ups

- Run the plan, then update the ratings and tags in section 3.
- Backend: map known raw IDs to the kernel names for display; keep `Level N (hex)` for unknown IDs.
- UI: show the BIOS mode list as read, hide modes the BIOS does not list.
