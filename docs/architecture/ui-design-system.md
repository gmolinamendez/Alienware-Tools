# UI design system

Visual system and screen specification for the Rust + GPUI Kit desktop app that replaces
`alienfan-gui` and `alienrgb-gui`. The C++ hardware backend is unchanged.

- All sizes are **logical pixels** (`px()` in GPUI), before Windows display scaling.
- Checked against `gpui-component` 1.1.0 (the styled component library of GPUI Kit).
- Where this file and `Doc/*.md` disagree, the C++ source wins. The user docs are partly stale.
- Visual reference: Argus (`Ray-lea/Argus`, AGPL-3.0), studied from its README and one
  screenshot. Taken from it: graphite surfaces, top tabs with an underline indicator, a strip of
  live metric tiles with sparklines, hairline borders, a status bar. No code, assets or colour
  values are copied.

## 1. Feature inventory

"Home" is the tab and section that owns the feature. **Flag** marks features with no obvious
home in the five tabs; the placement given is a proposal.

### 1.1 Cooling and power (`alienfan-gui`, and the Fans tab of `alienrgb-gui`)

| Feature | Home | Source facts |
|---|---|---|
| Temperature sensors: current and session maximum | Overview, Fans | BIOS sensors, optional disk sensors |
| Rename a sensor; empty name restores the BIOS name | Fans, sensor list | |
| Reset maximum temperatures | Fans, sensor list header | |
| Fan list with RPM and percent of maximum | Overview, Fans | Names: CPU, GPU or Fan, plus index |
| Per fan, choose which sensors drive it | Fans, sensor list | Checkbox per sensor |
| Edit the fan curve per fan and sensor | Fans, curve editor | Section 5 |
| Remove all curves for the selected fan | Fans, curve toolbar | Confirmed |
| Power mode: BIOS modes, G-Mode (Manual only through curves) | Fans, mode bar; Overview, four choices | G-Mode only if supported |
| Rename a power mode (not Manual, not G-Mode) | Fans, mode bar menu | |
| Separate power mode on AC and on battery | Fans, mode bar | Backend field `powerStageDC` |
| CPU boost mode, AC and battery | Fans, Processor speed card. **Flag** (Windows setting, not fan) | Off, Enabled, Aggressive, Efficient, Efficient aggressive |
| CPU temperature limit (TCC), in °C | Fans, Overclocking card. **Flag** | Range `maxTCC - maxOffset` to `maxTCC`. The device reports only the maximum: until a refused write names the range, the value is typed and no lowest value is guessed. A slider covers the range afterwards |
| XMP memory profile | Fans, Overclocking card. **Flag** | 0, 1 or 2 |
| Maximum boost calibration, stoppable | Fans, curve toolbar | Takes minutes; drives the fan |
| Restore default boost | Fans, curve toolbar | Sets the fan's maximum boost to 100 |
| Polling interval | Settings, Monitoring | Default 5 s (legacy 750 ms) |
| Forced control (curves act outside Manual) | Settings, Cooling | Advanced, default off |
| Restore the previous power mode on exit and suspend | Settings, Cooling | Default on |
| Enable overclocking controls | Settings, Cooling | Default off |
| Enable disk sensors | Settings, Monitoring | Default on |
| CapsLock blink on power mode change | Settings, Application | Default on. Legacy calls it "NumLock indicator", but the code toggles CapsLock |

### 1.2 Lighting (`alienrgb-gui`, Lights tab)

| Feature | Home | Source facts |
|---|---|---|
| Zones: add, remove, rename, assign by grid drag or from a list | Lighting, zone rail | Zones can be shared between profiles |
| Gauge behaviour per zone | Lighting, zone inspector | Off, Horizontal, Vertical, Diagonal (left), Diagonal (right), Radial; Reverse; Gradient |
| Hardware effect chain per zone | Lighting, Colour mode | Up to 9 actions; a power-button zone has exactly 2 (AC, battery). Color, Pulse, Morph, Breath, Spectrum, Rainbow; one speed (0-255) and one length (0-5) for the whole chain; follow Windows accent |
| Event monitoring chain per zone | Lighting, Events mode | Performance or Indicator (sources in 1.5); From and To colours; trigger level 0-100; Blink; reorder; "use default colour" |
| Ambient (screen colours) | Lighting, Ambient mode | Primary or secondary displays; Medium or Prevailing; dimming 0-255 (default 40); screen grid 1-22 by 1-10 (default 4 x 3); restart capture |
| Haptics (audio) | Lighting, Haptics mode | Output or input; 20 frequency bands; several groups per zone; low and high levels 0-255; low and high colours; random |
| Grid effects | Lighting, Grid mode | Trigger: Off, Continues, Keyboard, Event, Ambient. Type: Running light, Wave, Gradient, Fill, Star field, Fade. Speed -80..80; width 1..80; global step 5-1000 ms (default 100); colour list; Per-phase, Keep background, Random colours, Random position, Circle |
| Light grid preview with predicted colours | Lighting, centre canvas | |
| Manage several grids (add, remove, rename, resize by row or column) | Lighting, Devices view. **Flag** | Default grid 20 x 8 |
| Devices: list, rename, detect, clear | Lighting, Devices view. **Flag** | Shows VID/PID, light count, API version or "inactive" |
| Map lights: step through, name, capture key code, assign cells, remove | Lighting, Devices view. **Flag** | Selected light is lit on the device in a highlight colour |
| Mark a light as power button or indicator | Lighting, Devices view. **Flag** | Power-button change is risky and needs a light system reset on some devices |
| White balance and device brightness | Lighting, Devices view. **Flag** | R, G, B, brightness, each 0-255 |
| Load and save device/grid mapping (CSV) | Lighting, Devices view. **Flag** | |
| Refresh lights | Lighting, header | |

### 1.3 Profiles

| Feature | Home | Source facts |
|---|---|---|
| Active profile selector | Title bar, every tab | |
| Add (copy of selected), remove, rename | Profiles, list | Default and last profile cannot be removed |
| Default profile, priority profile | Profiles, detail | |
| Dim lights; software effects; keep fan settings in profile | Profiles, detail | |
| Run a script or program on activation | Out of scope for the first version | It launches any program and the app may run as administrator |
| Display refresh rate per profile | Profiles, detail. **Flag** | Keep, 60, 90, 120, 144, 165, 240, 300, 360 Hz |
| Triggers: AC, battery, key, applications or folders, only when active, lock screen | Profiles, Triggers | |
| Copy from active / reset: colours, monitoring, ambient, haptics, grid effects, fans, settings, triggers, applications | Profiles, detail menu | Confirmed |
| Per-device hardware effects (keyboards) | Profiles, Device effects. **Flag** (also lighting) | Hardware effect and key-press effect (lists in 1.5), each with tempo 0-255, two colours and Single-color, Multi-color or Rainbow |

### 1.4 Application

| Feature | Home | Source facts (default) |
|---|---|---|
| Start with Windows, start minimised, check for updates | Settings, Application | off, off, on |
| Profile auto switch; ignore desktop | Settings, Application | off, off |
| Global hotkeys on/off | Settings, Shortcuts. **Flag** | on. List every binding read-only |
| Lights on; keep power/indicator lights on | Settings, Lighting; quick toggle on Overview | on, on. Keep-on is stored inverted: `OffPowerButton = 0` means keep them on |
| Dim lights and level; dim power/indicator too | Settings, Lighting | off, level 0-255 default 164; power/indicator off |
| Lights follow screen state; gamma correction; names on grid; off after N seconds | Settings, Lighting | off, on, off; off-after disabled, 30 s when enabled |
| Software effects master switch | Settings, Lighting | on |
| On battery: lights off, dim, pause fan control, pause effects | Settings, Battery | all off |
| Display refresh rate on battery (`dcFreq`) | Settings, Battery. **Flag** | Keep (default), 60, 90, 120, 144, 165, 240, 300, 360 Hz |
| Read temperatures and fan speeds | Settings, Monitoring | on; needs administrator |
| Disable AWCC service while running | Settings, System. **Flag** | off; needs administrator |
| Save configuration | Title bar Save button, `Ctrl+S` | |
| Manual update check, help, about, homepage | Settings, About. **Flag** | |
| Tray: restore, profiles, power mode, G-Mode, lights on, dim, effects, auto switch, refresh, exit | Tray menu. **Flag** (not a tab) | Both legacy tray menus merge into one |

Global hotkeys to keep: `Ctrl+Shift+F12` lights, `F11` dim, `F10` effects, `F9` auto switch,
`Ctrl+Shift+Plus/Minus` brightness, `Ctrl+Shift+0..9` profile, `Ctrl+Alt+0..9` power mode,
`F18` cycle on/dim/off, `F17` G-Mode.

### 1.5 Option lists (exact legacy strings)

- **Performance sources:** CPU load, RAM load, Storage load, GPU load, Network, Temperature,
  Battery level, Fans RPM, Power usage, Power mode.
- **Indicator sources:** Storage activity, Network activity, System overheat, Out of memory, Low
  battery, Selected language, BIOS Power mode, Power source.
- **Hardware effects, API 8 keyboards:** Off, Color or Morph, Pulse, Back Morph, Breath,
  Spectrum, One key (K), Circle out (K), Wave out (K), Right wave (K), Default, Rain Drop (K),
  Wave, Rainbow wave, Circle wave, Random white (K). "(K)" marks key-press effects.
- **Hardware effects, API 5 keyboards:** Off, Static, Breathing, Side Wave, Dual Wave, Pulse,
  Morph, Bounce, Laser, Rainbow.

The list position is not the device effect code; the backend owns that mapping.

## 2. Design tokens

Dark theme only in v1. A light theme is out of scope.

`theme.rs` sets `gpui_component::Theme` (`cx.theme()`) from these values and adds one
`AlienTokens` global for what the library theme lacks. Components never use literal colours,
sizes or durations. A size used by one page only may be a named constant in that page.

### 2.1 Colour: library theme

`theme.rs` loads this as a `gpui_component` `ThemeConfig` (embedded JSON). Once, after the
library's `init` (which starts in light mode):

```rust
let config = Rc::new(serde_json::from_str::<ThemeConfig>(ALIEN_DARK_JSON)?);
Theme::update(cx, |theme| theme.apply_config(&config));
```

`Theme::update` keeps `colors`, `tokens` and the Base layer (scrollbar, resize handles) in step
and refreshes windows; writing through `Theme::global_mut` does not. `apply_config` registers the
file as the dark theme and switches to dark mode. **Never call `Theme::sync_system_appearance`**:
on a light-mode PC it would load the light theme. Keys that are not listed fall back to the
library's dark values or its derived fallbacks.

```json
{
  "name": "Alien Dark", "mode": "dark",
  "font.size": 14, "radius": 6, "radius.lg": 8, "shadow": true,
  "colors": {
    "background": "#111417", "foreground": "#E8ECEF", "border": "#2A3138",
    "input.border": "#6F7B86", "ring": "#3CCFC0", "caret": "#3CCFC0",
    "selection.background": "#163532", "overlay": "#00000099",
    "muted.background": "#242A30", "muted.foreground": "#A7B1BA",
    "accent.background": "#242A30", "accent.foreground": "#E8ECEF",
    "title_bar.background": "#111417", "title_bar.border": "#2A3138",
    "status_bar.background": "#111417", "status_bar.border": "#2A3138",
    "tab_bar.background": "#111417", "tab.background": "#111417", "tab.foreground": "#A7B1BA",
    "tab.active.background": "#171B1F", "tab.active.foreground": "#E8ECEF",
    "group_box.background": "#171B1F", "group_box.foreground": "#E8ECEF",
    "popover.background": "#1E2328", "popover.foreground": "#E8ECEF",

    "list.background": "#171B1F", "list.hover.background": "#242A30",
    "list.active.background": "#163532", "list.active.border": "#3CCFC0",
    "list.head.background": "#171B1F", "list.even.background": "#171B1F",
    "table.background": "#171B1F", "table.hover.background": "#242A30",
    "table.active.background": "#163532", "table.active.border": "#3CCFC0",
    "table.head.background": "#171B1F", "table.head.foreground": "#A7B1BA",
    "table.even.background": "#171B1F", "table.row.border": "#2A3138",

    "primary.background": "#3CCFC0", "primary.hover.background": "#5BDDD0",
    "primary.active.background": "#31B5A8", "primary.foreground": "#06201D",
    "secondary.background": "#1E2328", "secondary.hover.background": "#242A30",
    "secondary.active.background": "#2A3138", "secondary.foreground": "#E8ECEF",
    "button.primary.background": "#3CCFC0", "button.primary.hover.background": "#5BDDD0",
    "button.primary.active.background": "#31B5A8", "button.primary.foreground": "#06201D",
    "button.secondary.background": "#1E2328", "button.secondary.hover.background": "#242A30",
    "button.secondary.active.background": "#2A3138", "button.secondary.foreground": "#E8ECEF",
    "button.danger.background": "#FF7B86", "button.danger.hover.background": "#FF929B",
    "button.danger.active.background": "#E86C77", "button.danger.foreground": "#2A0509",

    "danger.background": "#FF7B86", "danger.hover.background": "#FF929B",
    "danger.active.background": "#E86C77", "danger.foreground": "#2A0509",
    "warning.background": "#F2B84B", "warning.hover.background": "#F5C56B",
    "warning.active.background": "#D9A43F", "warning.foreground": "#241800",
    "success.background": "#5FD39A", "success.foreground": "#06201D",
    "info.background": "#6CB6FF", "info.foreground": "#06182B",

    "slider.background": "#3CCFC0", "slider.thumb.background": "#E8ECEF",
    "switch.background": "#6F7B86", "switch.thumb.background": "#111417",
    "progress.bar.background": "#3CCFC0", "skeleton.background": "#242A30",
    "scrollbar.background": "#111417", "scrollbar.thumb.background": "#6F7B86",
    "scrollbar.thumb.hover.background": "#A7B1BA", "link": "#3CCFC0",

    "chart.1": "#3CCFC0", "chart.2": "#6CB6FF", "chart.3": "#B79CFF",
    "chart.4": "#F2B84B", "chart.5": "#FF7B86", "chart.grid": "#2A3138"
  }
}
```

The underline `TabBar` variant draws its indicator with `primary`; `tab.active.background` is the
fill of the boxed tab variant only. `border` is for decorative dividers.

### 2.2 Colour: `AlienTokens`

| Name | Hex | Use |
|---|---|---|
| `text_faint` | `#8B96A0` | Units, axis ticks, timestamps |
| `series_cpu` | `#3CCFC0` | CPU temperature, load, fan |
| `series_gpu` | `#B79CFF` | GPU |
| `series_memory` | `#F2B84B` | Memory |
| `series_board` | `#6CB6FF` | Motherboard, disks, other sensors |
| `write_bg` / `write_fg` | `#3A2E14` / `#F2B84B` | "Control enabled" banner and pill |
| `danger_bg` | `#3A1A1F` | Error banner |

### 2.3 Contrast (WCAG 2.x relative luminance, computed)

| Foreground | `background` | `group_box` | `popover` | `list_hover` |
|---|---|---|---|---|
| `foreground` | 15.56 | 14.57 | 13.33 | 12.20 |
| `muted_foreground` | 8.48 | 7.95 | 7.27 | 6.65 |
| `text_faint` | 6.13 | 5.74 | 5.25 | 4.81 |
| `primary` | 9.57 | 8.97 | 8.20 | 7.51 |
| `series_board` | 8.60 | 8.06 | 7.37 | 6.75 |
| `series_gpu` | 8.11 | 7.60 | 6.95 | 6.36 |
| `warning` | 10.33 | 9.67 | 8.85 | 8.10 |
| `danger` | 7.42 | 6.95 | 6.36 | 5.82 |
| `success` | 9.92 | 9.29 | 8.50 | 7.78 |
| `input` (non-text, needs 3) | 4.27 | 4.00 | 3.66 | 3.35 |

Pairs on fills: `primary_foreground` on `primary` 8.83, on `primary_hover` 10.31, on
`primary_active` 6.74; `muted_foreground` on `list_active` 6.07; `text_faint` on `list_active`
4.38, so **never use `text_faint` in a selected row**; `input` on the secondary button fill 3.66;
switch thumb on the off track 4.27; `danger_foreground` on `danger` 7.50; `warning_foreground` on `warning`
9.73; `foreground` on `list_active` 11.12; `write_fg` on `write_bg` 7.42; `danger` on
`danger_bg` 6.26. `border` is about 1.3:1 and must never be the only sign of a control or state.

### 2.4 Type

Family `.SystemUIFont` (Segoe UI on Windows). Mono: the library default (`Consolas`). No fonts
are bundled. Live numbers use the OpenType `tnum` feature so digits do not shift.

| Token | Size / line | Weight | Use |
|---|---|---|---|
| `type_display` | 30 / 36 | 400 | Metric tile value |
| `type_title` | 18 / 24 | 600 | Page titles |
| `type_heading` | 14 / 20 | 600 | Card headers and dialog titles |
| `type_body` | 14 / 20 | 400 | Default; set `Theme::font_size = 14` |
| `type_label` | 12 / 16 | 400 | Labels, units, ticks, status bar |
| `type_mono` | 13 / 18 | 400 | IDs, paths, key codes |

No text below 12.

### 2.5 Spacing, size, radius, elevation

| Token | Value |
|---|---|
| `space_1` `space_2` `space_3` `space_4` `space_5` `space_6` | 4, 8, 12, 16, 24, 32 |
| `control_h` | 32 (compact rows 28) |
| `hit_min` | 24 x 24 minimum pointer target |
| `icon_sm` `icon_md` | 14, 16 |
| `radius` (`Theme::radius`) | 6 |
| `radius_lg` (`Theme::radius_lg`) | 8 |
| `radius_pill` | 999 |
| `border_w` | 1 |
| `focus_w` | 2 |

Elevation: level 0 is `background`; level 1 is `group_box` plus a 1 px `border`; level 2 is
`popover` plus `border` plus the library shadow (`Theme::shadow = true`, popovers, menus,
dialogs and toasts only). Keep `Theme::focus_ring = true`.

Icons: one outline family, the set shipped with `gpui-kit-assets`. No emoji.

### 2.6 Motion: `Theme::motion` (library defaults, kept)

| Token | Value | Use |
|---|---|---|
| `duration_instant` | 0 ms | Live data updates |
| `duration_fast` | 120 ms | Hover, press, switch |
| `duration_normal` | 180 ms | Tab indicator, popover, toast |
| `duration_slow` | 280 ms | Dialog entrance |
| `easing_enter` | cubic-bezier(0.16, 1, 0.3, 1) | |
| `easing_exit` | cubic-bezier(0.4, 0, 1, 1) | |
| `easing_move` | cubic-bezier(0.2, 0, 0, 1) | |

Charts are built with `appear(false)`. New samples replace old ones without interpolation.
Nothing loops while idle: no pulses, glows or shimmer. Spinners appear only during real work.

## 3. Shared components

Every interactive component has: rest, hover, pressed, focus-visible (2 px `ring`), disabled
(45% opacity, not focusable), and where relevant selected, loading and error. A control locked
because control is off is different: it **stays focusable**, ignores activation, and shows a lock
icon and the tooltip "Control is off" on hover and on focus.
Draft editing stays enabled while control is off (section 6).

**Explanations.** Every new control gets one: one or two short sentences in plain words that say
what it does and what changes for the user (noise, heat, speed). It shows on hover and on keyboard
focus, never covers the control, and is also the control's description for a screen reader. Wrap
the control in `components/explain.rs` and add the text to `components/explanations.rs`. A locked
control shows the explanation first, then the lock reason. Never state what the documents do not
prove; write "Estimated" where that applies. Settings rows already have a text under them and get
no explanation.

| Component | Build from | Specification and extra states |
|---|---|---|
| Primary button | `button`, primary | 32 high, padding 12, radius 6. One per region. Loading: spinner replaces the icon, label stays, not clickable |
| Secondary button | `button`, secondary, outlined | 1 px `input` border (the fill alone is too close to a card) |
| Danger button | `button`, danger | Destructive confirmations only |
| Icon button | `button`, ghost | 32 x 32, `icon_md`, tooltip and `accessibility_label` required |
| Text and number input | `input` | 32 high, `input` border, visible label above or left, unit suffix. Number: clamps on blur, `Up/Down` step 1. Invalid: `danger` border and message below |
| Select | `select` | 32 high, menu rows 28, searchable above 12 items. Disabled and empty ("No options") states |
| Checkbox | `checkbox` | 16 box, `input` border, label clickable, checked uses `primary`, mixed state for partial selection |
| Title bar | `title_bar` | 40 high. App name, profile `select`, Save (dot when unsaved), window buttons |
| Navigation | `tab` / `TabBar`, underline variant | 44 high. Overview, Fans, Lighting, Profiles, Settings. Selected: `foreground` text plus 2 px `primary` underline. Warning dot when a tab has a problem |
| Status bar | `status_bar` | 28 high. Left: backend state, elevation, last update. Right: control state pill (section 6) |
| Card | `group_box` | Level 1, radius 8, padding 16, header 24 with optional actions. States: normal, loading (`skeleton`), empty (`empty`), error (inline `alert` with Retry), stale (values in `text_faint` plus "Last update 12 s ago") |
| Metric tile | custom | Label with series dot, `type_display` value and unit, one secondary line, sparkline of 60 samples. Unknown value shows "--", never 0 |
| Meter (gauge) | `progress` | Horizontal bar, 6 high, value text beside it. Thresholds: temperature `warning` from 80 C, `danger` from 95 C, always with an icon and word. No radial dials |
| Line chart | `chart::LineChart` for one series; custom `plot` element for several | Fixed y domain, 4 grid lines, legend with names, distinct dash per series (solid, dashed, dotted). Tooltip on hover and on keyboard focus. Fewer than 2 samples: "Collecting data" |
| Slider | `slider` | Always paired with a numeric input and unit. Arrows step 1, `PageUp/Down` step 10, `Home/End` limits. Shows applied value as a tick when the draft differs |
| Toggle | `switch` | Visible label on the left. State text "On"/"Off". Pending: spinner, control disabled. Failure: returns to previous state plus error toast |
| Colour picker | `color_picker` | Swatch button opens popover: picker, R/G/B inputs 0-255, hex, Windows accent swatch, up to 16 saved colours, Cancel and Done. Done changes the draft only. Device preview happens only when lighting control is enabled, and Cancel restores the previous colour |
| Dialog | `dialog`, `alert_dialog` | 480 wide (confirmations), 640 (pickers). Title, body, footer with Cancel left of the primary action. Focus starts on Cancel. `Esc` cancels. Focus is trapped and returns to the opener. Destructive primary uses `danger` |
| Toast | `notification` | Bottom right, 360 wide, at most 3. Success and info close after 4 s. Errors and warnings stay until dismissed. Never the only record of a failed write: the card also shows it |
| Banner | `alert` | Full width under the tab bar. Kinds: info, control enabled (`write_bg`), error (`danger_bg`) |
| List row | `list` | 32 high. Selected: `list_active` plus 2 px `primary` bar on the left |

## 4. Layouts

Frame: title bar 40, tab bar 44, status bar 28, leaving a content area of height minus 112.
Minimum window 1024 x 640. Default 1280 x 720.

| Size | Content box | Page padding | Usable | Gap |
|---|---|---|---|---|
| 1280 x 720 | 1280 x 608 | 16 | 1248 x 576 | 12 |
| 1920 x 1080 | 1920 x 968 | 24 | 1872 x 920 | 16 |

Below 1280 wide, side rails collapse to 200 and inspectors move under the main area. Content
scrolls vertically inside a tab; the frame never scrolls.

A banner takes 40 from the content. Overview shrinks row B's history chart, Fans the chart plot,
Lighting the grid canvas, and Profiles and Settings scroll.

**Banner priority.** Only one banner shows. This is the only rule for which one; the status pill
still reports control.

1. Manual mode results: from disable (still in manual mode, not set since the app opened, or an
   unreadable mode) and from turning G-Mode off (6.3).
2. Manual mode found at startup (6.4), in the error style.
3. Errors, including the other disable results.
4. Control enabled.

### 4.1 Overview

```
| tile CPU | tile GPU | tile Board | tile Fans |        row A
| four choices                                 |        row B
| > Sensors: 11, hottest CPU at 72 °C          |        row C
| temperature history (8 cols)   | cooling summary |    row D
| lighting summary               | (4 cols)        |    row E
```

| | 1280 x 720 | 1920 x 1080 |
|---|---|---|
| Row A | 4 tiles 303 x 108 | 4 tiles 456 x 108 |
| Row D and E left | width 828 | width 1240 |
| Right column | 408 wide | 616 wide |
| History plot | 173 high | 144 high |

The four choices come second because they matter most. With the sensor list closed, the page fits
a maximised 1920 x 1080 window. At 1280 x 720 the history and cooling
cards start below the fold and the page scrolls.

**Sensor list.** One button, closed at first: "Sensors: 11, hottest CPU at 72 °C", with an arrow
that points right when closed and down when open; a screen reader hears expanded or collapsed. Open,
it lists every sensor, hottest first, name left and temperature right, in 2, 3 or 4 columns by
window width. A sensor without a reading, or with one above 125 °C, says "No reading" and comes
last. Whether it is open is
kept while the app runs.

**Nonsense readings.** A value above 125 °C is never shown: not in a list, a tile, the history, the
line above the choices, the maximum or as a point on the curve plot, and such a sensor is not picked
as a tile. This is a display rule only. The fan loop takes the raw value, so while curves run it
drives every fan to full speed, whether or not the sensor is ticked, and "Curves ask for" still
counts it.

The "Power mode" card holds the four choices of the Fans tab (section 4.2), with the same one
confirmation and result line. Under the cards, "Now:" names the mode the computer is in, also when
it is none of the four. Below it, three short bars rate that mode for noise, performance and heat
out of 5, marked "Estimated" (section 4.2); there are none for Maximum fans, your own curves, a mode
without an estimate or an old reading. "Custom" goes to the Fans tab with its Custom part open. Before the first
reading the card shows why it has nothing yet, and no choice.

A choice card is as high as what is in it, at least 76 px: the name and two short lines. A reason
or a note makes it higher, and on Overview and Fans the other cards of its row with it.

A temperature tile says in words how the value stands, with the meter thresholds (section 3):
"Normal", "Warm" from 80 °C, "Hot" from 95 °C, the last two also with colour and an icon. An
old value gets no such word. "… Internal Thermistor" is shortened on the tile and given in full
with its explanation. A sensor that never had a reading gets no tile.

Cooling summary: G-Mode, each fan with RPM and meter. Lighting summary: device
count; lights on/off, brightness and effects once they can be read. Both link to their tab.

### 4.2 Fans

```
| mode bar: power mode (AC, battery), G-Mode               |
| fans   | curve toolbar + curve editor     | processor    |
| list   | point table                      | overclocking |
| sensors|                                  |              |
```

| | 1280 x 720 | 1920 x 1080 |
|---|---|---|
| Mode bar | 48 | 48 |
| Columns | 280, 700, 244 | 360, 1168, 312 |
| Fans / sensors | 148 / rest of 516 | 200 / rest of 856 |
| Chart plot | 700 x 360 | 1168 x 640 |
| Toolbar / point table | 40 / 92 | 40 / 144 |

The point table is horizontal: a 72 wide label column ("°C", "%"), then one 56 wide column per
point with two 28 high number inputs and a remove button in a 24 high footer. It scrolls
sideways and keeps the selected point visible.

**Sensor list.** Closed at first: the count, the hottest sensor, and only the sensors that drive the
selected fan, without tick boxes. Open, all sensors with their tick boxes, in the order the
computer gives them, so that a tick box never moves. A sensor with a nonsense reading says "No
reading. While curves run, this sensor keeps every fan at full speed." and stays listed when closed.
A ticked sensor without a reading says "No reading. While this sensor drives a fan, all curves stop
after a few tries.", as the fan loop gives the fans back after three steps without it.

**Power mode list.** Names follow the raw firmware ID, never the list position. See
[power-modes.md](power-modes.md) for the ID table and what is not yet proven on the owner's PC.

- Raw ID 0 is always "Manual".
- A known ID reads as the Linux driver name, with the original level still visible in small text:
  "Balanced" over "Level 160".
- An unknown ID stays "Level N".
- An entry whose ID has not been read yet reads "Power state 2".

The current mode line follows the same rules for the ID read from the machine, or shows "--" if it
could not be read.

**Power mode ratings.** One scale for noise, performance and heat, 1 to 5: 5 is the loudest,
fastest and hottest. Ratings say "Estimated" until measured on this machine. An unknown ID has no
rating. "Max" is G-Mode, shown as "Max (G-Mode)" and only if supported; it is not a separate mode.

**Fan readings.** A fan reads "2400 RPM · 46 % of listed speed". The percentage is speed
relative to the maximum the BIOS lists. Fans can spin faster than that, so from 100 on a fan reads
"8982 RPM · Full speed" and no percentage, and its explanation says why. It is not the boost value,
and the interface never calls it calibrated. Without a maximum, show the RPM alone.

**CPU boost mode** is a Windows power plan setting with one value plugged in and one on battery.
It is read with `powercfg`, read back after a write, and turning control off puts the old values
back unless something else changed them. Windows has values beyond the five offered; show one of
those as it is, without offering it. The safety helper of 6.6 does not put it back after a crash.
Before writing, the app saves the old values in `cpu-boost.json` in its data folder, and writes
nothing if that fails. After a crash nothing is changed at startup: while the plan still holds what
the app set, the Processor speed card says so and offers one button that puts the old mode back, with
control on.
A write runs beside the other control requests, so a slow `powercfg` never holds up turning control
off.

**Temperature limit and XMP** stay as set when control is turned off. Each is refused if the
overclocking setting is off, now or when control was turned on, and neither is sent once a sleep is
coming.

The Fans centre column (toolbar, plot, point table) is **not** a padded card: it has no padding or
header of its own, because the heights above only fit that way. The side columns are cards.

### 4.3 Lighting

The app cannot write effects yet, so the zones rail, the editor strip and the inspector are hidden.
The page shows the "Change lights" card and, under it, the lights:

- Six colour buttons (White, Red, Orange, Green, Blue, Purple), each with a square of the colour and
  its name, and "Own colour" with a picker. The chosen one has a tick and a thicker edge.
- A brightness slider from 0 to 100 %. At 0 it says "Off". No mark claims what the lights show now:
  the app cannot read it.
- One button, "Change lights". The first press asks "Change the lights?": the present colours cannot
  be read, so they cannot be put back; each light that is left out, with its reason; and, where the
  names come from a list for the model, that they may not match. Later presses do not ask while the
  permission holds. If what would change differs from what the question showed, nothing is written
  and the next press asks again with the new list.
- While it writes the button is off and says "Changing...", then the result shows beside it.
- Where nothing can be changed the card says why and has no controls.

Nothing is saved, and nothing is sent at startup.

```
|                                                              [Refresh] |
| zones rail  | light grid canvas                        | inspector         |
|             | editor strip                             |                   |
```

| | 1280 x 720 | 1920 x 1080 |
|---|---|---|
| Header | 40 | 40 |
| Columns | 220, 704, 300 | 280, 1200, 360 |
| Grid canvas / editor strip | 300 + 12 gap + 212 = 524 | 560 + 16 gap + 288 = 864 |

Grid cells are square: the smaller of width / columns and height / rows, with a 2 px gap. The
Devices view replaces the rail with a device list and the inspector with light properties.

The strip has padding 12, a 24 header and an 8 gap below it, leaving 156 (four 32 rows with 8
gaps) at 720 and 232 (six rows) at 1080. Inspector and strip scroll vertically on their own;
the canvas does not scroll. Once gauges can be sent, every mode inspector starts with the zone's
gauge type, Reverse and Gradient.

**What the page shows today.** Only what works: Colour mode without a mode switch, no Devices view
button, and no gauge, Reverse or Gradient, because the lighting writes cannot send them. Each
comes back with the thing it controls. The inspector holds the power button and is left out when
there is none.

**Power button colour.** Under "Change lights", a section of its own, closed until opened, only on a
laptop whose power button the app can name and write. Two rows, "Plugged in" and "On battery",
with the same colours as Change lights and none chosen beforehand. "Save to power button" stays
off until both are chosen. Every save asks, naming both colours, and says that they are kept in
the laptop, are also used for charging, sleep and low battery, and that the old ones cannot be
read or put back. On API 4 the button may change between the two colours, so the section says
beforehand, and the question again, to choose the same colour twice for one steady colour.
The result is only "Sent. Look at the button to check." or why it was not.

| Mode | Editor strip | Inspector |
|---|---|---|
| Colour | Row 1: a menu of the steps (1 to 9) with Add step and Remove step. Row 2: effect menu, colour. Row 3: speed and length, shown only when an effect uses them | Power button: two colours and the confirmation wording |
| Events | Left: chain list (scrolls) with Add, Remove, Up, Down. Right: type, source, From, To, trigger level, Blink | "Use default colour", current source value |
| Ambient | Screen zone grid with column and row steppers | Display choice, Medium or Prevailing, dimming, Restart capture |
| Haptics | 20 band level display, full strip height, drag sets low and high; level inputs in one row under it | Output or input, group list (scrolls), Add and Remove group, low and high colours, Random |
| Grid | Three columns: trigger, type, global step; speed, width; colour list (scrolls) | Per-phase, Keep background, Random colours, Random position, Circle |
| Devices | Row 1: first, previous, next, last, light name, key code. Row 2: highlight colour, assign, remove light, power button, indicator | Light list (scrolls); device actions: detect, balance and brightness, load, save, clear |

At 720 the Haptics display is 116 high above its input row.

Colour mode offers only what can be sent: speed and length belong to the whole chain, and length
stops at 5. When a connected device cannot take the chain, the reason stands next to Apply. When
saved profiles are loaded into this page, a chain with other values must be shown as it is and
refused, never changed. Follow Windows accent has no
control until it works. The page states no limits that the controls already enforce. A refusal
says what to change, in the user's words, not the write guard's.

### 4.4 Profiles

| | 1280 x 720 | 1920 x 1080 |
|---|---|---|
| List rail | 280 | 360 |
| Detail | two columns of 472: general, operations / triggers, applications | two columns of 740 |

Device effects is a section under the general column.

**Power and fans.** A profile keeps one cooling choice, shown as the four cards of the Fans tab,
two by two: Quiet, Balanced, Maximum fans, Custom. The marked card is what the profile keeps,
never what the computer is doing, and picking one changes nothing on the computer. Until a choice
is made no card is marked and the page asks for one. Quiet and Balanced set the plugged-in mode
and leave the profile's curves where they are. Custom opens the plugged-in mode menu and lists the
profile's curves, or says that the shared ones are used. No battery mode is offered until it can
be applied.

### 4.5 Settings

One scrolling form column, maximum 720 wide, at both sizes, with the sections under their headings
(Application, Monitoring, Cooling, Lighting, Battery, Shortcuts, System, About). There is no section
list. Each row is 48 high: label and help text left, control right. The homepage is copied, not
opened: the app runs as administrator, and a browser it starts would too.

A row that nothing acts on yet is not shown, nor is a section without rows. The page
shows the saved settings; while they load, or when the file cannot be used, it says so and changes nothing.

### 4.6 States

Tabs are never hidden. A missing capability shows an empty state in place.

| State | Overview | Fans | Lighting | Profiles | Settings |
|---|---|---|---|---|---|
| Loading (probing) | skeleton tiles; if monitoring is off, one banner with "Open Settings" and "No reading" in the cards | skeleton lists and plot | skeleton grid | skeleton list | renders at once |
| Empty | "No history yet" | No curve: "Select a sensor to create a curve" | No zones: "Add a zone" | only Default: hint to add one | n/a |
| Read error | last values with their age, a gap in the chart; "--" plus Retry before the first reading | banner, last values marked stale | banner, preview frozen | inline error | row error |
| Backend unavailable | banner "Hardware tool not found" | read and write disabled | same | profiles still editable | hardware rows disabled |
| No fan device | cooling card: "No supported fan hardware" | full-page empty state | normal | fan options disabled with reason | Cooling disabled |
| No light device | lighting card: "No lights found" plus Detect | normal | full-page empty state plus Detect | lighting options disabled | Lighting disabled |
| Lighting cannot be read safely | lighting card: "Lighting unavailable" | normal | full-page empty state, text below | lighting options disabled with reason | Lighting disabled |
| Not administrator | banner "Fan data needs administrator" | empty state with "Restart as administrator" | normal | fan options disabled | system rows disabled |

Lighting that cannot be read safely is its own state, not an error and not "no lights". The text
is "Lighting is unavailable. It cannot be read on this computer without risking a change to the
lights." There is no Detect or Retry button.

While calibration runs: Fans shows progress, current boost and RPM, elapsed time and a Stop
button; mode bar and curve are disabled; the status bar shows it from every tab. If the backend
is lost while cooling control is enabled, the app turns control off through disable and shows the
result from 6.3, adding "The hardware service stopped responding." It never only drops the
permit.

## 5. Fan curve editor

Custom GPUI element (paint quads and paths). The library charts are not editable.

**Data.** Points are integer pairs: temperature 0-100 C, boost 0-100 %. Boost is not RPM. One
curve per (fan, sensor). A new curve is (0, 0) and (100, 100). Minimum 2 points. The first point
stays at 0 C and the last at 100 C.

**Axes.** X "Temperature (°C)", ticks every 10. Y "Boost (%)", ticks every 10. Plot margins:
left 48, bottom 36, top 12, right 16.

**Drawing.** Selected sensor: 2 px solid in its series colour with 8 px round handles; selected
point 12 px with a `ring` outline. Other sensors driving the same fan: 1 px dashed, no handles,
listed in the legend. Live marker per sensor: diamond at (current temperature, computed boost);
the winning sensor's marker is filled. Applied hardware boost: horizontal dotted line with a
text label. Draft differing from applied: applied curve stays visible in `text_faint`.

**Behaviour shared with the backend.** Boost is linear between points with integer division. With
several active sensors the highest boost wins. The raw value sent is scaled by the calibrated
maximum, so 100 % may exceed the BIOS value 100: show "scale N" in the header.

**Pointer.** Click empty plot space to add a point. Drag a handle to move it (hit radius 12 px).
Right-click or `Delete` removes it; endpoints cannot be removed.
Clicking at a temperature that already has a point selects that point and sets its boost.
Endpoints move vertically only. A hover readout shows "62 °C, 45 %". Double-click does nothing.

**Editing rule.** New edits keep temperatures strictly increasing: a point stops 1 C short of its
neighbours. Boost is unrestricted; if a later point is lower than an earlier one, show the
warning "Boost drops as temperature rises". Imported curves with equal temperatures or other
shapes are shown unchanged until edited. A saved curve that is refused (below) is never
editable in place. The first edit of a point that shares a temperature may
change its boost only, or move it away from the shared value; other points are not altered. (Legacy lets points cross and re-sorts them; this is a
deliberate change.)

**Refused saved curve.** A saved curve that breaks the curve rules is shown, not used. Its points
appear locked in the plot and the point table, **Apply** is locked, and no automatic path
applies it. The app does not sort, clamp or complete it. A warning above the plot reads "This
saved curve is not used: {reason}. It will not be applied." The only action is "Replace with a new
curve", which asks for confirmation before the saved points are discarded.

| Problem | {reason} |
|---|---|
| Fewer than 2 points | "it has fewer than 2 points" |
| A value outside 0 to 100 | "a temperature or boost is outside 0 to 100" |
| Temperature goes down | "its temperatures go down" |
| Does not run from 0 to 100 °C | "it does not start at 0 °C and end at 100 °C" |

**Keyboard.** The plot is one tab stop.

| Key | Action |
|---|---|
| `Ctrl+Left` / `Ctrl+Right` | Select previous / next point |
| `Home` / `End` | Select first / last point |
| Arrows | Move 1 C or 1 % |
| `Shift` + arrows | Move 5 |
| `Insert` | Add a point halfway to the next one (rounded down). From the last point, use the previous gap. No action with an announcement if the gap is 1 C |
| `Delete` | Remove the point |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Esc` | Discard the draft after confirmation |

**Point table.** Numeric inputs for every point, with Add and Remove buttons. It is the full
non-drag alternative and the screen-reader view of the curve.

**Toolbar.** Sensor name, Undo, Redo, Revert, **Apply** (primary), and a menu: clear all curves
for this fan, calibrate maximum boost, restore default boost. Deactivating a sensor keeps its
curve in the draft for the session; legacy does not save inactive curves, so the label says
"Switched-off curves are not saved".

Applying curves puts the computer in Manual mode. A note under the editor says so while the mode is
not Manual: "Apply switches to Manual mode, which the app watches."

## 6. Safety: read-only first

The legacy apps write on launch (`MonHelper::Start` sets TCC, XMP and power mode; CPU boost
modes are set; lights are applied; AWCC may be stopped). The new app **writes nothing** until the
user enables control. This is a deliberate change of behaviour.

**Control domains**, enabled separately, for the current session only:

- **Cooling and power:** power mode, G-Mode, fan boost, TCC, XMP, CPU boost mode.
- **Lighting:** every write to a light device.
- **System:** display refresh rate, AWCC service, start with Windows.

**Four choices** (`components/simple_choices`), at the top of the Fans tab under the readings:
Quiet, Balanced, Maximum fans and Custom, each with an icon, its name and one sentence. The mark
follows what the computer is doing, never the last press; the one in force is not greyed even when it
cannot be pressed. A press asks once, and with control off also turns it on. Quiet (code 163) and
Balanced (160) work only once their power state has been seen. While a card is off for that, or
Maximum fans for want of a mode to go back to, and a power state is still unknown, the card says
"Not set up yet." (the card of the mode in use shows only that it is in use) and one line under the row says how, with "Set up power modes". That button opens
the Fans tab with Custom open and the power mode list focused; the user picks and confirms each mode,
and the app never tries them by itself. Where control can never be turned on in this run, the line
says only why, without the button. Other reasons are written inside the card. With every power state known and none of them Quiet or
Balanced, that card says "This laptop has no Quiet mode." (or Balanced), and Profiles the same. With control off Maximum fans is offered when a way back
is expected, and is checked again once control is on. Everything else
opens under Custom and can be closed again; running user curves open it.

**Saved curves.** A curve in use is saved by itself a moment after a change, as part of the shared
fan settings. Opening the app puts it back and applies nothing. A damaged one, or one whose sensor
has moved, is named on the page, left out, and kept in the file until a new curve takes its place.

**First version.** Curve Apply is locked while a fan has no curve.

**CPU settings.** The Overclocking card shows only with the setting on, on a computer that has a
temperature limit or XMP. Each of its confirmations says that the value stays after control is
turned off, that whether it stays after a restart is not known, and how to put the old value back.
The old value is remembered while the app runs.

**Power mode menu.** The modes the machine reports, without Manual: manual fan mode is reached only
through Maximum fans and curves. While curves run nothing is preselected.

**What the computer is doing** is written beside the mode menu: "Now: Maximum fans" while every fan
runs the full curve, "Now: Your fan curves" while other curves run, else the power mode. A locked
"Maximum fans" says why beside it.

**Fans strip.** While control is off the Fans tab says "You can look, but not change anything yet."
with "Turn control on", in a neutral colour, and gives the reason there when a start failed. While it
is on it says so, with "Turn control off". While starting or stopping there is no button. A service
banner takes its place.

**Status pill** (status bar, always visible): "Fan control off" (lock icon) or "Control: cooling,
lighting" (`write_fg`). Clicking it opens a popover with "Turn control on" or "Turn control off".
While a domain is enabled, its tab shows a slim `write_bg` banner with "Turn control off".

**Turn-on dialog.** Three short lines: nothing changes until you apply something; turning control off
or closing the app gives the fans back to the computer and says so if it cannot; choose a normal
power mode before manual fans or curves. Buttons "Cancel" and "Turn control on". Saved
preference never enables a domain. The promises behind the second line: the app leaves manual fan
mode and resets fan boost, the previous power mode is restored if that setting is on, and the CPU
boost mode goes back to what it was, unless something else changed it. Listing the active profile's
settings, and applying them on enable, is not built.

**Two-step editing.** Edits to curves, TCC, XMP, power mode and CPU boost are drafts. **Apply**
opens a confirmation listing each change as old → new. Lighting edits preview on screen; with
lighting enabled they apply to devices as they are made, because the dialog already granted
continuous writes. Power-button lights are the exception (below).

**Always confirmed, even when enabled:** TCC, XMP, G-Mode from the UI, maximum boost
calibration, power-button light settings, clearing a device or all curves.

**Guarded settings: TCC, XMP and power-button light settings.** Each is written only after that
action's own confirmation. No automatic path ever writes them: not enabling a domain, profile
auto switch, AC/battery change, resume from sleep, hotkeys, tray, a settings toggle or restarting
monitoring. TCC and XMP also need the "Enable overclocking controls" setting, without which they
cannot be written at all. When a profile holds such values, these paths apply the rest, skip the
guarded ones and show it: "Skipped: TCC, XMP. Apply them from Fans." The skipped values stay
marked as not applied until the user applies and confirms them. Any colour or effect write to a
light flagged as power button counts as a power-button setting, so those lights are left
unchanged.

**Paths with no dialog** (hotkeys, F17, F18, tray, profile auto switch, AC/battery change, resume
from sleep, settings toggles that restart monitoring) act only inside enabled domains. Otherwise
they change nothing and raise a notification: "Ignored: cooling control is off." Switching
profile while control is off changes what is shown, not the hardware.

**Failure.** A failed or unconfirmed write is reported in place and by a persistent toast; the UI
shows the value read back from hardware, not the requested one.

Confirmation text names the action: "Apply fan curve", "Set TCC to 95 °C". Never "OK" or "Yes".

Interface text writes temperatures as "°C" and a change as "old → new", never "C" or "->".

The rules below follow `crates/alien-backend/src/control/`. Text in quotes is shown to the user
as written; `{...}` is filled from what the machine reports.

### 6.1 Return mode

The user cannot choose Manual as a power mode: the service refuses it, because nothing would watch
the fans. Manual mode is reached only through fan curves, which the fan loop watches.

Curves and fan boost are refused until the app knows a normal power mode to go back to, that is
one that is neither manual nor G-Mode, with a known index. There are two ways to one:

- The user applies such a mode and the machine confirms it.
- The reading made when control is turned on shows such a mode, and its index is already known.
  It then counts at once.

The app learns which index leads to which mode from confirmed writes, and saves that in the
settings file with the model name, BIOS version and number of power states. It is used only if all
three are the same, and only entries that can be true are read back. A table of measured modes per
model gives the same from the first start; so far it holds the m16 R1 with BIOS 1.37.0. The app
never tries power states on its own to find one.

An entry is dropped when the tool announces another mode for its index, or when a restore moves the
machine to another normal mode. A write that did not land drops nothing.

Until then, the boost inputs and curve **Apply** are locked, with this
line above them on the Fans tab: "Before using manual fan control, choose a normal power mode. The
app returns to it when you turn control off." This lock has its own tooltip, "Choose a normal power mode first.", not the
one with control off. A profile applied by enabling control or by an automatic path skips its fan boost
and reports: "Skipped: fan boost. Choose a normal power mode on the Fans tab."

### 6.2 Turning control off

Disable and exit always try to leave manual mode if this session changed the mode or the boost, even with
"Restore previous power mode" off. That setting only chooses between normal modes. The Settings
help text reads: "When off, the app goes to the power mode you picked. It always tries to leave manual fan mode, and says so if it could not."

On success a notification reads "Cooling control is off. Power mode: {mode}." When disabling had
to change the mode, add "Your previous mode was restored." or "Returned to the mode you picked."

If disable fails while the window is closing, the window stays open with the message. What a
second close does depends on whether the computer may still be in manual fan mode (still in manual
mode, manual mode not set since the app opened, or an unreadable mode). If it may, the second close
opens the confirmation "Quit while manual fan mode may still be on?" with focus on "Cancel" and a danger
button "Quit anyway", so a double click cannot skip the warning. For the other results the second
close quits.

Closing with unsaved profiles or curves asks "Save your changes before closing?" (Cancel, Discard
changes, Save), and a failed save asks again with "Try again". If the settings file cannot be used,
trying again cannot help: "Your changes cannot be saved" offers Cancel and "Quit without saving".
`Esc`, a click beside the question and its cross all cancel the close.

### 6.3 Messages

**After disable.** A persistent error banner on every tab, placed by the banner priority in section
4. It stays until a retry succeeds; only the message with "Dismiss" can be closed by hand. Control is already off; "Try again" repeats the restore only
and writes nothing else.

| Result | Banner text | Action |
|---|---|---|
| Manual or unconfirmed mode, fans at full | "The computer may be in manual fan mode: no normal power mode could be confirmed. The fans are set to full." | Try again |
| Manual or unconfirmed mode, full not confirmed | "The computer may be in manual fan mode, and neither a normal power mode nor fans at full could be confirmed. Watch the temperatures, and shut down if they keep rising." | Try again |
| Manual mode not set since the app opened | "Manual fan mode is on, but was not set since the app opened. Nothing was changed; another program may control the fans." | Dismiss |
| Same, mode unreadable | "The power mode could not be read, so the app cannot tell whether manual fan mode is on. Nothing was changed." | Try again |
| Manual mode the app did not set, noticed by a later reading while control is on and no curves run | "Manual fan mode is on, but the app did not set it, and nothing is watching the fans. Another program may be controlling them." | Dismiss |
| G-mode needs the keyboard key | "G-Mode is still on. Turn it off with the G-Mode key on the keyboard." plus "No fan boost from this app remains." or "Fan boost could not be reset." | Try again |
| Restore incomplete: mode | "The power mode was not restored. No fan boost from this app remains." | Try again |
| Restore incomplete: boost | "Fan boost could not be reset." | Try again |
| Restore incomplete: both | "The power mode and fan boost were not restored." | Try again |

**Refusals before a write.** Nothing was sent. Shown in place, next to the control that was used.

| Reason | Text |
|---|---|
| Control off | "Cooling control is off." |
| Manual chosen as a power mode | "Manual mode is used only by fan curves." |
| Old fan app running (checked before control, curves or a power mode are written, with real hardware) | "Close Alienware Fan Control and AlienRGB Control first. Two programs would fight over the fans." |
| Running programs could not be listed | "The running programs could not be checked, so nothing was started." |
| A power mode change still running | "The power mode is still changing." |
| G-Mode on | "Turn G-Mode off first." |
| G-Mode needs the keyboard key | "Turn G-Mode off with the G-Mode key on the keyboard." |
| No return mode | "Choose a normal power mode first." |
| Not supported | "This computer has no {feature}." |
| Invalid value | "That value cannot be used." plus the allowed range when known |
| State unreadable, or the hardware tool failed during the check before a write | "{what} could not be read, so nothing was changed." |
| No fan device | "No supported fan hardware." |
| Not administrator | "Fan control needs administrator rights." |
| Backend unavailable or busy | "The hardware service did not respond. Nothing was changed." |

The old app check never holds back a way back: turning control off, every restore, and a normal power
mode chosen while the machine is in the manual mode that curves put it in. It has two accepted limits: a renamed program is not seen, and a program
that starts while curves run is noticed only when it changes something the curves depend on, or when
this app next writes something new.

On the R6 and R7 desktops and the Area-51 R2 the tool lists two power states and no manual state, so
there index 0 is a normal mode, which the app neither offers nor accepts. That is safe, and none of
them is a target machine.

**After a write was sent.** The interface shows the value read back, never the value requested.

| Outcome | Text |
|---|---|
| Confirmed | "{setting}: {value}." |
| Differs | "{setting} was not applied. The computer reports {value}." |
| Cannot be read back | "{setting} could not be confirmed. Check the current value before trying again." |
| Tool refused, crashed, failed to run (`BackendError::Process`), timed out or gave unreadable output | "The change may not have been applied. Check the current value." |
| TCC outside the tool's range (sent, then rejected by the tool) | "The temperature limit must be between {min} and {max} °C." |

A failure after a write was sent never says "Nothing was changed".

**A G-Mode write after which a normal mode cannot be confirmed.** Cooling control is still on, so this has its own
banner with one button, "Turn off cooling control". The button runs disable and then shows its
result as above. Until then no curve or fixed boost is written over the fans.

| Fans | Banner text |
|---|---|
| At full | "The computer is, or may be, in manual fan mode: the power mode after the G-Mode change could not be confirmed. The fans are set to full. Turn cooling control off to return to a normal power mode." |
| Full not confirmed | "The computer is, or may be, in manual fan mode. Neither the power mode after the G-Mode change nor fans at full could be confirmed. Turn cooling control off now. Shut the computer down if temperatures keep rising." |

**Turning G-Mode off** reports the mode that was reached: "G-Mode is off. Power mode: {mode}." If
it is not the mode the app asked for: "G-Mode is off, but the computer is in {mode}, not the mode
asked for." If it is still on: "G-Mode is still on."

### 6.4 Manual mode found at startup

If the first reading shows manual fan mode, every tab shows a banner in the error style: "The computer is in
manual fan mode, which was not set since the app opened. The app changes nothing. If no other fan program is
running, turn on cooling control and choose a normal power mode." The app never fixes this on its
own. The banner can be dismissed and goes away when a later reading shows another mode.

### 6.5 While manual mode is held

From the moment this session puts the computer in manual mode until it has left it, these rules
override every other rule in this document, including the pause-when-hidden rules in section 8.

- **Reading and curve control continue** whether the window is visible, hidden, minimised or in
  the tray. Only painting may stop.
- **The control interval is separate** from the display interval and is still to be measured. The
  5 s display default must not be assumed safe for it, and the polling setting does not change it.
- **An unread sensor may only raise a fan, never lower it.** A sensor is needed if an active curve
  uses it. While it cannot be read, a boost computed from the remaining sensors is applied only if
  it is higher than the current one. After 3 failed
  reads in a row (a proposal, to be checked against the measured interval) it leaves manual mode
  through disable and shows the matching banner from 6.3, plus "Fan control stopped because a
  needed reading failed." If the time since the last good reading passes a set limit, the app
  leaves manual mode. The limit must be longer than the control interval plus the longest possible
  read. The value is a proposal until measured. If disable cannot leave manual mode, the fans are
  set to full (6.3). Once the control interval is measured, this document must also state the
  longest time without a reading.
- **A fixed boost with no curve** follows the same 3-failures rule for the power mode and
  temperature readings.
- **Before the computer sleeps**, the app leaves manual mode through disable. Whether Windows
  allows enough time for this is unverified.
- **"Pause fan control" on battery** leaves manual mode through disable. It never just stops the
  loop with the last boost in place.
- After either of these, cooling control is off and stays off until the user enables it again. A
  notification says why: "Cooling control was turned off before sleep." or "Cooling control was
  turned off on battery power."

**Applying a curve** asks first and needs a normal power mode to go back to (6.1). The CPU boost
Apply needs a mode for both supplies, and is locked while a boost write runs.

**Turning off "Read temperatures and fan speeds"** (Settings) while cooling control is enabled
first turns control off through disable. Monitoring stops only after the computer has left manual
mode. If disable fails, the setting stays on and the 6.3 result shows.

The setting stays locked on for as long as the computer is, or may be, in manual mode because of
this session, also after a failed disable, when control already reads off. Its tooltip reads
"Monitoring stays on until a normal power mode is confirmed." It unlocks when a retry of disable
succeeds or a later reading shows a normal power mode.

### 6.6 If the app dies or hangs

When control is turned on with real hardware, the app starts a second process of itself that only
watches. It gets its orders from the pipe it was started with and nothing else. The fan loop, not
the window, tells it before manual mode is set and then at every step.

It leaves manual mode, the same way turning control off does, if the app dies while manual mode is
held or the app says nothing for 30 seconds. A sleep starts that count again. It writes only if
the machine is in manual mode at that moment, and after the
app's death leaves the machine to a new copy that has control on. When control ends normally it
writes nothing and ends.

While it gives the fans back, after a death or a hang, the helper holds a lock of its own. Turning
control on, and starting or changing curves, waits a few seconds for that lock and is otherwise
refused with a reason. A second lock, held by a copy while control is on, keeps the helper of a dead
app away from a new copy's fans.

After a hang the helper stays. It watches again as soon as the app speaks, and leaves only when the
app's pipe closes. If the way back fails while the app hangs, it tries again after the same silence.
Without a helper that has said it watches, control stays off. One that died is
replaced when curves next start or change, or control is next turned on, and is told what is held.
A helper that dies while curves run steadily is not noticed until then.

## 7. Accessibility

- **Tab order:** title bar, tab bar, banner, page regions left to right then top to bottom,
  status bar. Inside lists, tab bars and grids, arrows move and `Tab` leaves.
- **Shortcuts in window:** `Ctrl+1..5` tabs, `Ctrl+S` save, `F5` refresh lights, `F1` help,
  `Esc` closes the top layer.
- **Light grid:** arrows move the cursor cell, `Space` toggles it in the zone, `Shift+arrows`
  extends a block, `Delete` removes. "Select from list" is the non-grid alternative.
- **Drag alternatives** exist for every drag: curve table, frequency level inputs, ambient
  checkboxes, light list, up/down buttons for chains.
- **Focus:** always visible; 2 px `ring`; never removed. Dialogs restore focus.
- **Colour is never alone:** series use names and dash styles; status uses icon and word; light
  zones show name and selection outline as well as colour.
- **Names:** every icon button has a tooltip and `accessibility_label`; charts expose a text
  summary ("CPU 62 degrees, maximum 81").
- **Announcements:** errors and control-state changes go to the `live_region` component. Live
  sensor values are not announced.
- **Reduced motion:** when `cx.reduce_motion()` is true all durations are 0. Whether GPUI reads
  the Windows animation setting automatically is unverified; the shell must check it.
- **Scaling:** layouts hold at 100 to 200 % Windows scaling down to the minimum window.

## 8. GPUI limits and performance

No web techniques: no CSS, DOM, media queries, web fonts, SVG filter effects, backdrop blur or
scroll-driven animation. Breakpoints are window-width checks in `render`. Effects are solid
fills, 1 px borders and the library shadow.

Targets (not yet measured): **under 80 MB private working set, under 1 % CPU when idle.**

Measured on the owner's m16 R1: a probe takes 288 to 348 ms (median 304), a full reading in one
run of the tool 473 to 604 ms (median 527), and first runs 315 to 1457 ms. The 3 s tool limit,
12 s reading gap and 1 s loop interval fit these.

- Repaint only when data or input changes. No continuous animation frames.
- Poll at the configured interval while the window is visible, default 5 s, and stop when it is
  hidden or minimised, **except while manual mode is held: section 6.5 then applies and nothing
  here may pause reading or curve control.** 5 s replaces the legacy 750 ms until polling cost is measured. Skip a tick
  while the previous read is still running. Notify only views whose values changed.
- History: ring buffers of 60 samples (tiles) and 300 samples (history chart) per series.
- Paint the light grid and curve as custom elements, not one view per cell.
- Virtualise any list over 50 rows.
- Minimised or in tray: stop all painting and UI timers (never the control loop of section 6.5). Screen and audio capture run only while
  an enabled effect needs them.
- Build a tab's view state when first opened.
- Ambient, haptics and grid effects are exempt from the idle CPU target while running; show
  their step interval so the user can lower the cost.

## 9. Design research record (`ui-ux-pro-max` 2.15.0)

| Query | Result | Used | Rejected |
|---|---|---|---|
| design system: "desktop hardware monitoring utility dark", density 8, motion 2 | Minimalism and Swiss; blue/orange light palette; Inter | Minimal grid-based style, dense spacing, visible focus, reduced motion | Hero/CTA page pattern, light palette, Inter and CSS import, GSAP scroll reveal, web breakpoints |
| style: "dark mode OLED technical dashboard" | Dark Mode (OLED) | Dark surfaces, no pure white, contrast and focus requirements | Pure black, neon glow, text shadow |
| color: "gaming hardware control dark" | Purple/rose gaming palettes | Semantic token roles | All values: purple-neon look clashes with a utility and the Argus reference |
| typography: "technical dashboard tabular data" | Fira Code / Fira Sans and others | Tabular digits for data | Bundled or web fonts (memory, native look) |
| chart: "real-time sensor monitoring line gauge" | Streaming area, bullet gauge | Value beside gauge, dash styles, bounded buffer, table fallback | 60 fps streaming, pulse colour, D3/Canvas libraries, zoom |
| ux: "keyboard drag alternative chart editing" | WCAG 2.2 dragging movements | Point table and keyboard editing | Web skip links |
| ux: "destructive action confirmation dialog" | Confirm destructive actions | Section 6 | none |
| ux: "toast notification status feedback" | Auto-dismiss 3-5 s | 4 s for success and info | Auto-dismiss for errors |
| ux: "reduced motion animation" | Respect preference; limit motion | `reduce_motion`, shared tokens | `prefers-reduced-motion` media query |
| stack `winui` (closest native match): "keyboard focus dialog" | Standard modal dialog, keyboard access | Library dialog, full keyboard paths | XAML APIs |

`impeccable` was used for direction (a utility to operate, so scanability comes first). Its
`init` step was skipped because `PRODUCT.md` is outside this document's scope.

## 10. Owner decisions (2026-12-26)

1. One confirmation per session is approved. Once a domain is enabled, lighting edits, hotkeys and
   tray actions apply without another dialog. The "always confirmed" list in section 6 still
   applies.
2. The first version has no option to enable control at startup.
3. The run action is out of scope for the first version: it launches any program and the app may
   run as administrator.
4. Dark theme only.
