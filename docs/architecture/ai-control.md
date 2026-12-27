# AI control: design

An AI agent (Claude, Gemini or another) asks the running app to change fans, power modes and the
CPU boost mode:
"make a quiet plan", "speed up the fans". This is a design. Nothing here is built.

## 1. Rules

| # | Rule | From |
|---|---|---|
| R1 | AI control is off at every app start. Only a click in the app window switches it on: no command, setting, saved file, hotkey or tray entry. It needs cooling control to be on. | Orchestrator |
| R2 | While it is on, an agent's changes apply at once, with no dialog. | Owner |
| R3 | The running app is the only program that writes to hardware. Requests pass the same guarded types as a click. | Orchestrator |
| R4 | TCC, XMP, power-button lights, G-Mode and turning control on are never available to an agent. Turning control off always is. | Orchestrator |
| R5 | The app shows that AI control is on, lists what the agent changed, and has one button that stops it and puts things back. | Orchestrator |
| R6 | Reading state and preparing drafts work without AI control. A draft changes nothing. | Orchestrator |
| R7 | Each new agent connection also needs a click on "Allow" in the app, once per connection. The app shows the connecting program's path with "Allow" and "Refuse". Without it, every program under your Windows account could send the same requests while AI control is on. A program that is not elevated cannot click that button. | Owner |

R4 is read strictly: the decision says these are confirmed by the owner in the app, never by an
agent. This design has no request for them at all, so an agent cannot even raise the dialog. The
owner does them in the app as today.

AI control also does not include lighting, the display refresh rate, or any system setting. It
does include the CPU boost mode, which `feat/cpu-controls` (not merged yet) reads and writes through
the Windows power plan and puts back when control is turned off.

## 2. How an agent connects

```
agent  ──MCP over stdio──>  alienctl mcp  ──named pipe──>  the app  ──>  CoolingControl
person ──command line────>  alienctl      ──named pipe──>
```

- `alienctl` is a small program that is not elevated. It holds no hardware code and starts no
  vendor tool. `alienctl mcp` is an MCP server on stdin and stdout with the commands of section 4
  as tools.
- The pipe is `\\.\pipe\alienware-tools-ai-<Windows session number>`. Messages are JSON, one per
  line. Nothing listens on the network.
- The request types live in one crate shared by both ends. They have no case for anything R4
  forbids, so such a request cannot be expressed, only rejected as unknown.

## 3. Who may connect

**Assumption:** the app and the agent run under the same Windows account. Elevating with a
different administrator account is not supported.

The app is elevated, so the pipe is a boundary between a normal program and an administrator one.

| Threat | Protection |
|---|---|
| Another user on the PC | A protected access list: the signed-in user, SYSTEM and Administrators only |
| Another computer | `PIPE_REJECT_REMOTE_CLIENTS` |
| Sandboxed (low integrity) program | Medium integrity label with no-write-up and no-read-up |
| The user adding their own server instance to the pipe | Grant the user the single rights only, not `FILE_GENERIC_WRITE`, which includes `FILE_CREATE_PIPE_INSTANCE` |
| A fake pipe made before the app starts | The app creates it with `FILE_FLAG_FIRST_PIPE_INSTANCE`; if that fails it says so and offers no AI connection. It never joins an existing pipe |
| `alienctl` talking to that fake pipe | Before sending anything, `alienctl` requires the pipe's owner to be Administrators or SYSTEM |
| A fake server borrowing the client's identity | `alienctl` opens with `SECURITY_SQOS_PRESENT \| SECURITY_IDENTIFICATION` |
| Flooding | At most 4 connections, 16 KiB per message, 10 requests per second in total; an unapproved connection is closed after 60 s |

Proposed security descriptor, to be proven by tests on Windows before use:
`O:BAG:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x12019B;;;<user SID>)S:(ML;;NWNR;;;ME)`.
`0x12019B` is generic read plus generic write without the create-instance right. Microsoft's pages
do not say whether a normal process can make Administrators the owner of its own object; the fake
pipe test must show it cannot.

**Session token.** The app gives an approved connection a random token, and every change except
`off` must carry it. `off` needs an approved connection but no token, so it works when AI control
is already off. A token is issued when a connection is approved while AI control is on, and a new
one each time AI control is switched on while an approved connection stays; the agent gets it with
its next `status`. A token is kept in memory only and stops working when AI control goes off, so a
request queued before Stop cannot run after it. It is **not** a defence against other programs of
the same user: they can run `alienctl` themselves. The real limits are the closed command set, the
server-side checks and the approval click.

## 4. Commands

Every change answers with one of:

- `confirmed`: the app read the new value back from the computer.
- `sent, not confirmed`: it was sent; the value differs or cannot be read. The answer includes
  what was read, if anything. Do not retry blindly.
- `refused, because <reason>`: nothing was sent.

A change with several parts answers for each part. Asking for what is already in effect answers
`confirmed` without a write.

| Command | Needs AI control | Input limits | Refused when | Agent gets |
|---|---|---|---|---|
| `status` | No | none | never | The app's latest readings **and their age**, how many power modes there are, the raw codes already seen with whether each can be chosen, CPU boost values, cooling and AI state. It never starts a hardware read |
| `profiles list`, `profile show <name>` | No | name up to 64 characters | unknown name | Names, power modes, curves. No application paths or triggers |
| `draft set` | No | name up to 40 letters, digits, spaces, `-`, `_`; at most 10 drafts; per curve 2 to 16 points; one curve per fan and sensor | a limit is broken, unknown fan or sensor | The stored draft and why it could not be applied now, if so |
| `apply <draft or profile>` | Yes | name as above | see below | One result for the power mode, one for the curves, and a list of skipped parts |
| `boost set <plugged in> <on battery>` | Yes | two codes, 0 to 4 | a code outside 0 to 4, plan unreadable | Result and both values read back |
| `mode set <raw code>` | Yes | a code from `status` | Manual, G-Mode, G-Mode currently on, code not yet chosen in the app | Result and the mode read back |
| `curve set` | Yes | as for `draft set` | see section 5.1, or no normal mode chosen in the app yet | Result after the first boost write is read back |
| `off` | No | none | never | What disable reports |

Notes:

- **No fixed fan boost command.** "Speed up the fans" is a curve, so the control loop's limits
  always apply.
- **Power modes** are addressed by raw code. The app knows the tool's index for a code only after
  the owner has chosen that mode (`control/session.rs`, `known_modes`), so an agent can use only
  modes the owner has used since the app started. Index guessing is never done. For the same
  reason `status` can list only codes already seen; the other modes appear in its count only.
- **An agent's mode change must not become the return mode.** `set_power_mode` records every
  confirmed normal mode as `return_mode` and `known_modes`, both documented as the user's own
  choices (`control/session.rs:133-156`). The agent path must record neither.
- **`apply`** uses only the cooling part of a profile. Lights, refresh rate, dimming and software
  effects are skipped and listed. A profile file can be edited by a normal program, so all checks
  run when it is applied, not when it was saved.
- **Drafts** hold a name, power modes and curves: no triggers, applications, lights or paths, so
  automatic profile switching can never apply an agent's work. They stay in memory, are shown as
  "Proposed by AI", and only the owner saves one. An agent cannot change a saved profile.
- **CPU boost mode** is set in the active Windows power plan, for plugged in and battery. An error
  after the first value was stored answers `sent, not confirmed`, never `refused`.
- **`off`** turns cooling control off through the existing disable path, which also ends AI
  control.

## 5. Limits

### 5.1 Fan curves from an agent

Checked when applied, and enforced while the curve runs:

1. Every fan has a curve. A plan that leaves fans out is refused and names them ("CPU fan 2, GPU
   fan 4").
2. Each fan's curves include the CPU and the GPU sensor, when both are recognised.
3. No curve falls as temperature rises (`FanCurve::boost_drops`).
4. While an agent's curve runs, every fan is at least at this boost, whatever the curve says:

   | Temperature | under 60 °C | 60 °C | 70 °C | 80 °C | 90 °C and up |
   |---|---|---|---|---|---|
   | Least boost | 0 % | 30 % | 50 % | 75 % | 100 % |

   The table is stepped: each value holds from its temperature up to the next one, so 85 °C still
   means 75 %.

   **Below 80 °C** the table is read with the hotter of the CPU and GPU sensors. **From 80 °C** it
   is read with the hottest of every readable sensor. Some other sensors run warm at light use (on
   the owner's PC one reads 64 °C with the CPU at 59 °C), and would spoil every quiet plan.
5. The existing rules stay: every fan goes to full at 90 °C, and an unread sensor in the plan can
   raise a fan but never lower it (`control/fan_loop/step.rs`).

**Which sensors are the CPU and GPU** comes from `featured_sensors`
(`crates/alien-core/src/sensors.rs`), which reads names the user can change and gives each
featured sensor a kind: `Processor`, `Graphics` or `Other`. Only the kind counts, never the place.
If no featured sensor is `Processor`, or none is `Graphics`, the table uses every readable sensor at all temperatures, rule 2 cannot apply, no fan
is lowered while any sensor is unread, and the app and the answer say why. A sensor wrongly named
"CPU" by the user would be believed below 80 °C.

The numbers are proposals until measured: none is tested on hardware. Rules 4 and 5 belong in the
control loop, not only in the input check.

### 5.2 Speed and number of changes

Counted for the whole app, so reconnecting does not reset them:

- at least 10 seconds between two agent changes to hardware;
- at most 6 such changes in 10 minutes;
- refused requests are not counted as changes, but do count against the request rate;
- `off` and the Stop button are never limited.

A refusal for speed says how many seconds to wait.

## 6. When AI control is on

- The window shows a banner on every page: "AI control is on", the connected program, and the
  button **"Stop AI and restore"**.
- A list shows each change: time, program, request and result, including refusals. It is kept in
  memory. Text from an agent is shown as plain text, shortened, and marked as the agent's.
- **Baseline:** the power mode, curves and CPU boost values (with their power plan) in effect when
  AI control was switched on. A change by the owner while it is on becomes the new baseline, so
  Stop never undoes the owner.
- **Stop** switches AI control off first, drops queued requests, then puts the baseline back. If
  the baseline cannot be restored and read back, it turns cooling control off through disable,
  which already handles every failure and leaves the fans at full if it must. This also covers a
  boost value outside 0 to 4, which only disable can put back.
- AI control ends by itself when cooling control goes off for any reason: the owner, `off`, the
  end of the fan loop (failed reads or writes, another program changing the mode, G-Mode), sleep,
  battery pause or app exit. Turning cooling control on again does not turn AI control on.
- An agent that disconnects changes nothing: the app keeps holding the curve with all its rules.

## 7. A misled agent

Text from a web page can tell an agent to do something. Profile names and other text the app
returns can carry such instructions too, so agents should treat them as data.

| Worst it can try | What stops it | What is left |
|---|---|---|
| Fans low while hot | 5.1: a curve for every fan, the least-boost table, full at 90 °C | In a BIOS mode the BIOS controls the fans, not this app |
| CPU boost off during heavy work, or aggressive boost all day | Codes 0 to 4 only; the BIOS and CPU limits stay; Stop puts the values back | Lower performance, or more heat and noise |
| Quiet or slow mode during heavy work | Only BIOS modes the owner has used; the BIOS still protects the machine | Lower performance until changed back |
| Loud, fast fans | Nothing needed for safety | Noise |
| Switch modes over and over | 5.2 | 6 changes in 10 minutes |
| TCC, XMP, power button, G-Mode, enabling control | No request type exists | none |
| Persist something for later | Drafts are in memory and carry no triggers; no setting or profile is written | A draft the owner could save without reading it |
| Take over elevated rights | Closed command set; no paths, commands or files in any request | Faults in the parsing code, so it needs review and limits |

"Never low while hot" holds only while the app is running and reading. A frozen or killed app
leaves the last boost in place; that risk exists today with manual curves, and AI control does not
remove it.

## 8. What the control service must provide

Today's code cannot do the first two:

1. **Replace the plan of a running loop.** `FanLoop` takes the plan at `start` and `stop` turns
   control off (`control/fan_loop/runner.rs:110-177,323-331`).
2. **Go from a curve to a BIOS mode while control stays on.** A mode change under a running loop
   ends it with `ModeChanged` (`control/fan_loop/step.rs:85-87`).
3. An origin on each request, so an agent's mode change leaves `return_mode` and `known_modes`
   alone.
4. The least-boost rule of 5.1 as an option of the loop. It takes the CPU and GPU from the
   `SensorKind` of `featured_sensors`.
5. One queue for owner and agent writes. AI state is checked when a request runs, not when it
   arrives. Owner actions go first.
6. AI state that starts off, is never saved, and ends on the events of section 6.
7. The baseline, the change list and the limits of 5.2.
8. Cached readings and CPU boost values with their age, and an event for the first confirmed write
   of a new plan.
9. From the CPU boost control: whether anything was stored before an error.
10. A read of the power-mode codes already seen, for `status`. `known_modes` is private to
    `alien-backend` (`control/session.rs`), and capabilities only count the power states.

**Code and dependencies.** The workspace denies `unsafe`, and a pipe with its own security
descriptor needs Windows calls. Candidates, to be approved before use: `interprocess`
(0BSD or Apache-2.0) for the pipe, if it can set this descriptor and these flags; `rmcp`
(Apache-2.0), the official Rust MCP SDK, for `alienctl mcp`. Neither has been tried.

**Later document changes**, when this is built: `ui-design-system.md` section 6 must name AI
control as a path that applies without a dialog, add it to the status pill, and record the owner
decision in section 10.

## 9. Tests

All with `MockBackend`, a scripted writer or a test pipe. No vendor tool.

| Rule | Test |
|---|---|
| R1 | A new app state has AI control off; no request, saved file or setting turns it on; it cannot be on with cooling off |
| R2, R3 | An agent change reaches the writer once, through `CoolingControl` |
| R4 | Unknown and forbidden request kinds are rejected and nothing is written; Manual and G-Mode codes are refused |
| R5 | Every change and refusal is listed; Stop restores the baseline, and runs disable when the restore fails |
| R6 | With AI control off, `status` and `draft set` work and the writer records nothing |
| Cached reads | 100 `status` calls start no backend read |
| Return mode | After an agent mode change, disable returns to the owner's mode |
| Missing fans | A plan without a curve for every fan is refused and names them |
| Cold sensor | A plan without the CPU or GPU sensor is refused |
| Least boost | A plan of zeros: CPU 59 °C with another sensor at 64 °C writes 0 %; another sensor at 85 °C writes 75 %; 90 °C writes 100 % |
| Unrecognised names | With no CPU sensor by name, the table uses every sensor and the answer says why |
| CPU boost | Code 5 is refused; Stop puts both values back; a change counts in the limits |
| Edited profile | A saved profile with Manual, or a falling curve, is refused when applied |
| Rate limit | A second change within 10 s is refused, also from a new connection; `off` is not |
| Stale request | A request queued before Stop does not run after it |
| Loop end | When the fan loop ends, AI control is off |
| Pipe name taken | The app offers no AI connection and `alienctl` sends nothing to the other pipe |
| Pipe access | Another user, a remote client and a low integrity process are refused (on Windows, by hand if CI cannot) |
| Approval | Without the click, no request is served |
