//! Setting up Equalizer APO for one sound output, so people never have to find or configure it.
//!
//! Its own programs make every change to Windows: the installer, then its Device Selector, which
//! switches it on for a device, restarts Windows' sound and tests that it works. Neither takes a
//! device on the command line, so AnyGear ticks it in the Device Selector's window. If that can't
//! be done, the window stays open for the person to finish by hand.
//!
//! The work needs administrator rights, so [`start`] asks Windows to run `anygeard` once more
//! with them, for this and nothing else, and [`run`] is what that copy does. The installer comes
//! from Equalizer APO's own download page and only ever runs if it is exactly the file below.

use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, HWND, LPARAM, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationTogglePattern, ToggleState_On, TreeScope_Descendants, UIA_ButtonControlTypeId,
    UIA_InvokePatternId, UIA_TogglePatternId, UIA_TreeControlTypeId,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, MOUSE_EVENT_FLAGS, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFilesX64, SHGetKnownFolderPath, ShellExecuteExW, KF_FLAG_DEFAULT,
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetCursorPos, GetWindowThreadProcessId, IsWindowVisible,
    PostMessageW, SetCursorPos, SetForegroundWindow, SetWindowPos, WindowFromPoint, GA_ROOT,
    HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, WM_CLOSE,
};

use super::equalizer_apo;
use super::windows::{apo_config, apo_on_device, endpoint_name, local_machine_text};

/// Equalizer APO 1.4.2 for 64-bit Windows, from its own project page. To move to a newer one, try
/// it first: this drives its Device Selector's window.
pub const URL: &str =
    "https://downloads.sourceforge.net/project/equalizerapo/1.4.2/EqualizerAPO-x64-1.4.2.exe";
const SHA256: &str = "7403be7427bbe1936a40dded082829b6e217fc4f5990fee5cba501f0ae055afa";

/// The argument that makes `anygeard` do this instead of running as the service.
pub const ARGUMENT: &str = "--set-up-equalizer";

const INSTALL_WITHIN: Duration = Duration::from_secs(120);
/// Long enough for someone to finish in the window by hand.
const FINISH_WITHIN: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Done = 0,
    /// Set up, but its Device Selector says it only works after a restart.
    Restart = 10,
    BadInstaller = 11,
    InstallFailed = 12,
    NotTicked = 13,
    TookTooLong = 14,
    NoDevice = 15,
}

/// Whether the installer has to be downloaded first.
pub fn needs_installer() -> bool {
    selector().is_none()
}

/// Whether these bytes are the installer AnyGear was made for.
pub fn is_installer(bytes: &[u8]) -> bool {
    let mut hash = [0u8; 32];
    // SAFETY: both slices outlive the call, and 32 bytes is the size of a SHA-256.
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash) }.is_ok();
    ok && hash.iter().map(|b| format!("{b:02x}")).collect::<String>() == SHA256
}

/// Asks for administrator rights and sets Equalizer APO up for output `id`. Blocks until it's
/// done. `Ok(true)` means the PC must be restarted before it works.
pub fn start(anygeard: &Path, id: &str, installer: Option<&Path>) -> Result<bool, String> {
    let guid = equalizer_apo::guid(id).ok_or("That isn't a sound output.")?;
    let mut arguments = format!("{ARGUMENT} {guid}");
    if let Some(path) = installer {
        // A Windows path can't hold a quote.
        arguments += &format!(" \"{}\"", path.display());
    }
    let (file, arguments) = (HSTRING::from(anygeard), HSTRING::from(arguments));
    let mut ask = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the strings outlive the call; the process handle is closed once it has ended.
    let code = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        ShellExecuteExW(&mut ask).map_err(|e| {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                "Nothing was changed. Windows needs your permission to set up the equaliser."
                    .to_string()
            } else {
                format!("Couldn't start the setup: {}", e.message())
            }
        })?;
        let wait = INSTALL_WITHIN + FINISH_WITHIN + Duration::from_secs(60);
        let ended = WaitForSingleObject(ask.hProcess, wait.as_millis() as u32) == WAIT_OBJECT_0;
        let mut code = Outcome::TookTooLong as u32;
        if ended {
            let _ = GetExitCodeProcess(ask.hProcess, &mut code);
        }
        let _ = CloseHandle(ask.hProcess);
        code
    };
    let is = |o: Outcome| code == o as u32;
    if is(Outcome::Done) || is(Outcome::Restart) {
        return Ok(is(Outcome::Restart));
    }
    Err(if is(Outcome::BadInstaller) {
        "The Equalizer APO download was damaged, so it wasn't run. Try again."
    } else if is(Outcome::InstallFailed) {
        "Equalizer APO's installer didn't finish. Restart your PC and try again."
    } else if is(Outcome::NotTicked) {
        "Equalizer APO wasn't switched on for this device. Try again, and leave its window alone while it works."
    } else if is(Outcome::NoDevice) {
        "That device isn't connected any more."
    } else {
        "Setting up the equaliser took too long. Restart your PC and try again."
    }
    .into())
}

/// What the copy of `anygeard` with administrator rights does. Returns its exit code.
pub fn run(guid: &str, installer: Option<&Path>) -> u8 {
    set_up(guid, installer).unwrap_or_else(|e| e) as u8
}

fn set_up(guid: &str, installer: Option<&Path>) -> Result<Outcome, Outcome> {
    let guid = equalizer_apo::guid(guid).ok_or(Outcome::NoDevice)?;
    let name = endpoint_name(guid).ok_or(Outcome::NoDevice)?;
    // SAFETY: no windows exist yet, and COM is set up for this thread before it is used.
    let automation: IUIAutomation = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).map_err(|_| Outcome::NotTicked)?
    };

    let fresh = apo_config().is_none();
    let (mut child, folder) = match selector() {
        Some(path) => {
            let child = Command::new(&path)
                // It finds its own parts from the folder it is started in.
                .current_dir(path.parent().unwrap_or(&path))
                .spawn()
                .map_err(|_| Outcome::InstallFailed)?;
            (child, None)
        }
        None => {
            let (child, folder) = run_installer(installer.ok_or(Outcome::BadInstaller)?)?;
            (child, Some(folder))
        }
    };
    let result = drive(&automation, &mut child, &name, fresh);
    if let Some(folder) = folder {
        let _ = std::fs::remove_dir_all(folder);
    }
    let restart = result?;
    if !apo_on_device(guid) {
        return Err(Outcome::NotTicked);
    }
    Ok(if restart {
        Outcome::Restart
    } else {
        Outcome::Done
    })
}

/// Checks the installer, and runs a copy from a folder only administrators can write to, so
/// nothing can swap it, or leave a library beside it for it to load, after the check.
fn run_installer(path: &Path) -> Result<(Child, PathBuf), Outcome> {
    let bytes = std::fs::read(path).map_err(|_| Outcome::BadInstaller)?;
    if !is_installer(&bytes) {
        return Err(Outcome::BadInstaller);
    }
    let folder = program_files()
        .ok_or(Outcome::InstallFailed)?
        .join("AnyGear equaliser setup");
    let _ = std::fs::remove_dir_all(&folder);
    let exe = folder.join("EqualizerAPO-setup.exe");
    std::fs::create_dir(&folder)
        .and_then(|()| std::fs::write(&exe, &bytes))
        .and_then(|()| {
            Command::new(&exe)
                .raw_arg("/S")
                .current_dir(&folder)
                .spawn()
        })
        .map(|child| (child, folder.clone()))
        .map_err(|_| {
            let _ = std::fs::remove_dir_all(&folder);
            Outcome::InstallFailed
        })
}

/// From Windows itself: the environment variable could have been changed without rights.
fn program_files() -> Option<PathBuf> {
    // SAFETY: Windows allocates the text, which is copied and freed here.
    unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_ProgramFilesX64, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(text.as_ptr().cast()));
        path
    }
}

/// Equalizer APO's Device Selector, if it's installed. Versions before 1.4 have none.
fn selector() -> Option<PathBuf> {
    let folder = local_machine_text(w!("SOFTWARE\\EqualizerAPO"), w!("InstallPath"))?;
    let path = PathBuf::from(folder).join("DeviceSelector.exe");
    path.is_file().then_some(path)
}

/// Sees the program through to its end, answering the Device Selector's windows on the way.
/// Returns whether it asked for a restart.
fn drive(
    automation: &IUIAutomation,
    child: &mut Child,
    name: &str,
    mut fresh: bool,
) -> Result<bool, Outcome> {
    let started = Instant::now();
    let mut restart = false;
    let mut seen: Option<Instant> = None;
    let mut picked = false;
    let mut tries = 0;
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            return if seen.is_some() {
                Ok(restart)
            } else {
                Err(Outcome::InstallFailed)
            };
        }
        let limit = if seen.is_some() {
            FINISH_WITHIN
        } else {
            INSTALL_WITHIN
        };
        if seen.unwrap_or(started).elapsed() > limit {
            // Still on screen or still working: stopping it halfway could leave sound broken.
            return Err(Outcome::TookTooLong);
        }
        std::thread::sleep(Duration::from_millis(300));
        let Some(exe) = selector() else { continue };
        for window in windows_of(&exe) {
            let first = *seen.get_or_insert_with(Instant::now);
            if std::mem::take(&mut fresh) {
                if let Some(dir) = apo_config() {
                    equalizer_apo::clear_example(&dir);
                }
            }
            let Some(content) = Content::read(automation, window) else {
                continue;
            };
            let buttons = content.buttons.len();
            if content.rows.iter().any(|r| r.toggle.is_some()) {
                // The list of devices. After a few tries it's left for the person to finish.
                if !picked && tries < 5 && first.elapsed() > Duration::from_millis(700) {
                    tries += 1;
                    picked = tick(automation, window, name)
                        // Its only button is Close until something is ticked, then OK and Cancel.
                        && Content::read(automation, window)
                            .is_some_and(|c| c.buttons.len() > 1 && c.press_first());
                    if tries == 5 && !picked {
                        restore(window);
                    }
                }
            } else if content.has_tree {
                // Its own test of the sound, with only OK. The button can be pressed once that has ended.
                content.press_first();
            } else if buttons > 1 {
                // "Windows should be rebooted. Reboot now?" Closing it means no.
                restart = true;
                // SAFETY: asks a window of the program started above to close.
                let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            } else {
                content.press_first();
            }
        }
    }
}

struct Row {
    name: String,
    toggle: Option<IUIAutomationTogglePattern>,
    element: IUIAutomationElement,
}

/// What a Device Selector window shows. Its words are translated, so only its shape is used.
struct Content {
    rows: Vec<Row>,
    buttons: Vec<IUIAutomationElement>,
    has_tree: bool,
}

impl Content {
    fn read(automation: &IUIAutomation, window: HWND) -> Option<Self> {
        let mut content = Self {
            rows: Vec::new(),
            buttons: Vec::new(),
            has_tree: false,
        };
        // SAFETY: plain COM calls on objects that live as long as they are used.
        unsafe {
            let all = automation
                .ElementFromHandle(window)
                .ok()?
                .FindAll(
                    TreeScope_Descendants,
                    &automation.CreateTrueCondition().ok()?,
                )
                .ok()?;
            for i in 0..all.Length().ok()? {
                let element = all.GetElement(i).ok()?;
                let kind = element.CurrentControlType().ok()?;
                if kind == UIA_ButtonControlTypeId {
                    // Not the title bar's close button, which Windows adds to the list.
                    if element.CurrentFrameworkId().is_ok_and(|f| f == "Qt") {
                        content.buttons.push(element);
                    }
                } else if kind == UIA_TreeControlTypeId {
                    content.has_tree = true;
                } else if kind == windows::Win32::UI::Accessibility::UIA_TreeItemControlTypeId {
                    content.rows.push(Row {
                        name: element.CurrentName().ok()?.to_string(),
                        toggle: element.GetCurrentPatternAs(UIA_TogglePatternId).ok(),
                        element,
                    });
                }
            }
        }
        Some(content)
    }

    /// Presses the first button, which is OK, if it can be pressed.
    fn press_first(&self) -> bool {
        // SAFETY: as in `read`.
        unsafe {
            self.buttons.first().is_some_and(|b| {
                b.CurrentIsEnabled().is_ok_and(|e| e.as_bool())
                    && b.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                        .and_then(|p| p.Invoke())
                        .is_ok()
            })
        }
    }

    /// The box in front of `name`. Each device has three cells in a row, connector, device and
    /// status, and Windows calls it "connector (device)".
    fn row(&self, name: &str) -> Option<&Row> {
        self.rows
            .windows(2)
            .find(|p| p[0].toggle.is_some() && format!("{} ({})", p[0].name, p[1].name) == name)
            .map(|p| &p[0])
    }
}

/// Ticks a device. The window ignores requests to change a box that don't come from a mouse or
/// keyboard, so this clicks it, and puts the pointer back.
fn tick(automation: &IUIAutomation, window: HWND, name: &str) -> bool {
    let ticked = || {
        let content = Content::read(automation, window)?;
        // SAFETY: a plain COM call.
        let state = unsafe { content.row(name)?.toggle.as_ref()?.CurrentToggleState() };
        Some(state.ok()? == ToggleState_On)
    };
    let mut pointer = POINT::default();
    // SAFETY: plain window and input calls; every handle is checked by Windows.
    unsafe {
        let _ = GetCursorPos(&mut pointer);
        let _ = SetForegroundWindow(window);
        // In front of everything, and tall enough that no device is scrolled out of sight.
        let _ = SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            40,
            40,
            900,
            640,
            Default::default(),
        );
    }
    std::thread::sleep(Duration::from_millis(300));
    let rect = Content::read(automation, window).and_then(|c| {
        let row = c.row(name)?;
        // SAFETY: plain COM calls.
        unsafe {
            let _ = row.element.SetFocus();
            row.element.CurrentBoundingRectangle().ok()
        }
    });
    if let Some(rect) = rect {
        // The box sits at the start of its cell; how far in depends on the Windows version.
        for inset in [11, 8, 15] {
            if ticked() == Some(true) {
                break;
            }
            click(window, rect, inset);
        }
        if ticked() == Some(false) {
            press_space();
        }
    }
    // SAFETY: as above.
    unsafe {
        let _ = SetCursorPos(pointer.x, pointer.y);
    }
    ticked() == Some(true)
}

fn restore(window: HWND) {
    // SAFETY: a plain window call.
    unsafe {
        let _ = SetWindowPos(
            window,
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE,
        );
    }
}

fn click(window: HWND, row: RECT, inset: i32) {
    // SAFETY: plain window and input calls.
    unsafe {
        let at = POINT {
            x: row.left + inset * GetDpiForWindow(window).max(96) as i32 / 96,
            y: (row.top + row.bottom) / 2,
        };
        // Never click anything but the Device Selector.
        if GetAncestor(WindowFromPoint(at), GA_ROOT) != window || SetCursorPos(at.x, at.y).is_err()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(80));
        let button = |flags: MOUSE_EVENT_FLAGS| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        SendInput(
            &[button(MOUSEEVENTF_LEFTDOWN), button(MOUSEEVENTF_LEFTUP)],
            std::mem::size_of::<INPUT>() as i32,
        );
    }
    std::thread::sleep(Duration::from_millis(250));
}

fn press_space() {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_SPACE,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    // SAFETY: a plain input call.
    unsafe {
        SendInput(
            &[key(Default::default()), key(KEYEVENTF_KEYUP)],
            std::mem::size_of::<INPUT>() as i32,
        );
    }
    std::thread::sleep(Duration::from_millis(250));
}

/// The visible windows of the program at `exe`.
fn windows_of(exe: &Path) -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which outlives the enumeration.
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: as in `add`.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut all as isize)) };
    let wanted: Vec<u16> = exe.as_os_str().encode_wide().collect();
    let wanted = String::from_utf16_lossy(&wanted);
    all.retain(|w| {
        // SAFETY: plain queries; the process handle is closed here.
        unsafe {
            if !IsWindowVisible(*w).as_bool() {
                return false;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(*w, Some(&mut pid));
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let (mut text, mut len) = ([0u16; 1024], 1024u32);
            let read = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(text.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(process);
            read.is_ok()
                && String::from_utf16_lossy(&text[..len as usize]).eq_ignore_ascii_case(&wanted)
        }
    });
    all
}
