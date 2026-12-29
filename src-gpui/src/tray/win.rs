//! The Windows calls behind the icon next to the clock. A hidden window of our
//! own receives the icon's messages. Everything here runs on the UI thread.

// The notification area has no safe Windows API.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DestroyWindow, HICON, IDI_APPLICATION, LoadIconW, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MSGFLT_ALLOW, PostMessageW, RegisterClassW, RegisterWindowMessageW,
    SW_HIDE, SW_SHOW, SetForegroundWindow, ShowWindowAsync, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, WINDOW_STYLE, WM_APP, WM_CONTEXTMENU, WM_NULL, WNDCLASSW, WS_EX_TOOLWINDOW,
};
use windows::core::{PCWSTR, w};

use super::menu::{Command, Entry};

const CLASS: PCWSTR = w!("AlienwareToolsTray");
const ICON_MESSAGE: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
/// The package's icon resource. Other builds have none.
const ICON_RESOURCE: usize = 1;
/// Enter or Space on the icon, which the `windows` crate does not name.
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;

struct Shown {
    hover: String,
    entries: Vec<Entry>,
    on_command: Rc<dyn Fn(Command)>,
    /// Sent by Explorer when the taskbar is made again.
    taskbar_created: u32,
    /// Whether the taskbar has the icon.
    up: bool,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

/// The icon is there for as long as this is.
pub(super) struct Icon {
    window: HWND,
}

impl Icon {
    pub(super) fn add(
        hover: String,
        entries: Vec<Entry>,
        on_command: impl Fn(Command) + 'static,
    ) -> windows::core::Result<Self> {
        // SAFETY: the name is a constant, null-terminated string.
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        SHOWN.set(Some(Shown {
            hover,
            entries,
            on_command: Rc::new(on_command),
            taskbar_created,
            up: false,
        }));
        let icon = Self {
            window: message_window()?,
        };
        // Explorer does not run as administrator, so without this its message
        // would not reach the installed app.
        // SAFETY: the window was just made by this thread.
        unsafe {
            ChangeWindowMessageFilterEx(icon.window, taskbar_created, MSGFLT_ALLOW, None)?;
        }
        add_to_taskbar(icon.window)?;
        Ok(icon)
    }

    /// False once the icon could not be put back, so that nothing hides behind
    /// an icon that is not there.
    pub(super) fn is_up(&self) -> bool {
        SHOWN.with_borrow(|shown| shown.as_ref().is_some_and(|shown| shown.up))
    }

    pub(super) fn update(&self, hover: String, entries: Vec<Entry>) {
        let changed = SHOWN.with_borrow_mut(|shown| {
            let shown = shown.as_mut()?;
            shown.entries = entries;
            let changed = shown.hover != hover;
            shown.hover = hover;
            Some(changed)
        });
        if changed == Some(true) {
            let data = data(self.window);
            // SAFETY: `data` is complete and outlives the call.
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
        }
    }

    /// A message that Windows shows beside the icon.
    pub(super) fn say(&self, title: &str, text: &str) {
        let mut data = data(self.window);
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        copy_wide(title, &mut data.szInfoTitle);
        copy_wide(text, &mut data.szInfo);
        // SAFETY: `data` is complete and outlives the call.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        let data = data(self.window);
        // SAFETY: `data` names our icon, and the window is ours and alive.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = DestroyWindow(self.window);
        }
        SHOWN.set(None);
    }
}

pub(super) fn hide_window(window: &Window) {
    if let Some(handle) = native(window) {
        // SAFETY: GPUI keeps the handle alive while `window` is borrowed.
        let _ = unsafe { ShowWindowAsync(handle, SW_HIDE) };
    }
}

pub(super) fn show_window(window: &Window) {
    if let Some(handle) = native(window) {
        // SAFETY: GPUI keeps the handle alive while `window` is borrowed.
        let _ = unsafe { ShowWindowAsync(handle, SW_SHOW) };
    }
    window.activate_window();
}

fn native(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut c_void)),
        _ => None,
    }
}

/// Never shown. Not message-only, because only a top-level window hears that
/// the taskbar was made again.
fn message_window() -> windows::core::Result<HWND> {
    // SAFETY: the class and window use constants and a procedure that lives as
    // long as the program. Registering the class a second time only fails.
    unsafe {
        let instance = HINSTANCE::from(GetModuleHandleW(None)?);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

/// Also when Windows announces a new taskbar that still has the icon, which it
/// does for some display changes: adding it twice fails, so it goes first.
fn add_to_taskbar(window: HWND) -> windows::core::Result<()> {
    let mut data = data(window);
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: `data` is complete and outlives the calls.
    let added = unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        Shell_NotifyIconW(NIM_ADD, &data)
            .ok()
            .and_then(|()| Shell_NotifyIconW(NIM_SETVERSION, &data).ok())
    };
    SHOWN.with_borrow_mut(|shown| {
        if let Some(shown) = shown {
            shown.up = added.is_ok();
        }
    });
    added
}

fn data(window: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: ICON_MESSAGE,
        hIcon: app_icon(),
        ..Default::default()
    };
    SHOWN.with_borrow(|shown| {
        if let Some(shown) = shown {
            copy_wide(&shown.hover, &mut data.szTip);
        }
    });
    data
}

/// The app's own icon, or the Windows one for a program without any.
fn app_icon() -> HICON {
    // SAFETY: a number as a name asks for the resource of that number; the
    // result is shared and never destroyed.
    unsafe {
        let own = GetModuleHandleW(None).ok().and_then(|module| {
            let name = PCWSTR(ICON_RESOURCE as *const u16);
            LoadIconW(Some(HINSTANCE::from(module)), name).ok()
        });
        own.or_else(|| LoadIconW(None, IDI_APPLICATION).ok())
            .unwrap_or_default()
    }
}

/// Cuts to fit, and always leaves the last place for the terminating zero.
fn copy_wide(text: &str, into: &mut [u16]) {
    let room = into.len().saturating_sub(1);
    let mut used = 0;
    for (place, unit) in into.iter_mut().zip(text.encode_utf16().take(room)) {
        *place = unit;
        used += 1;
    }
    if let Some(end) = into.get_mut(used) {
        *end = 0;
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created =
        SHOWN.with_borrow(|shown| shown.as_ref().map(|shown| shown.taskbar_created));
    if message == ICON_MESSAGE {
        // With version 4 the event is the low word, and the place clicked is
        // in `wparam`.
        match lparam.0 as u32 & 0xffff {
            NIN_SELECT | NIN_KEYSELECT => run(Command::Open),
            WM_CONTEXTMENU => open_menu(window, wparam),
            _ => {}
        }
        return LRESULT(0);
    }
    if taskbar_created == Some(message) {
        if let Err(error) = add_to_taskbar(window) {
            eprintln!("Could not put the icon back next to the clock: {error}");
            run(Command::Open);
        }
        return LRESULT(0);
    }
    // SAFETY: passes on what Windows gave this procedure.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Nothing is borrowed while the callback runs.
fn run(command: Command) {
    let on_command =
        SHOWN.with_borrow(|shown| shown.as_ref().map(|shown| shown.on_command.clone()));
    if let Some(on_command) = on_command {
        on_command(command);
    }
}

fn open_menu(window: HWND, place: WPARAM) {
    // A copy: Windows runs messages while the menu is open, and they may
    // change what is shown.
    let entries = SHOWN.with_borrow(|shown| shown.as_ref().map(|shown| shown.entries.clone()));
    let Some(entries) = entries else {
        return;
    };
    let x = i32::from(place.0 as u16 as i16);
    let y = i32::from((place.0 >> 16) as u16 as i16);
    match choose(window, &entries, x, y) {
        Ok(Some(command)) => run(command),
        Ok(None) => {}
        Err(error) => eprintln!("Could not show the menu of the icon: {error}"),
    }
}

fn choose(
    window: HWND,
    entries: &[Entry],
    x: i32,
    y: i32,
) -> windows::core::Result<Option<Command>> {
    // SAFETY: the menu is made, shown and destroyed here, and every label is a
    // null-terminated string that outlives the call that copies it.
    unsafe {
        let menu = CreatePopupMenu()?;
        for (place, entry) in entries.iter().enumerate() {
            match *entry {
                Entry::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, None)?,
                Entry::Item {
                    command,
                    marked,
                    greyed,
                } => {
                    let mut flags = MF_STRING;
                    if marked {
                        flags |= MF_CHECKED;
                    }
                    if greyed {
                        flags |= MF_GRAYED;
                    }
                    let label: Vec<u16> = command.label().encode_utf16().chain([0]).collect();
                    // From 1: 0 means that nothing was chosen.
                    AppendMenuW(menu, flags, place + 1, PCWSTR(label.as_ptr()))?;
                }
            }
        }
        // Without these two the menu does not close on a click elsewhere.
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            x,
            y,
            None,
            window,
            None,
        );
        PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0))?;
        DestroyMenu(menu)?;
        let chosen = usize::try_from(chosen.0).unwrap_or_default();
        Ok(
            match chosen.checked_sub(1).and_then(|place| entries.get(place)) {
                Some(Entry::Item { command, .. }) => Some(*command),
                _ => None,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_and_stays_terminated() {
        let mut buffer = [7_u16; 4];
        copy_wide("abcdef", &mut buffer);
        assert_eq!(buffer, [97, 98, 99, 0]);

        copy_wide("a", &mut buffer);
        assert_eq!(buffer[..2], [97, 0]);
    }
}
