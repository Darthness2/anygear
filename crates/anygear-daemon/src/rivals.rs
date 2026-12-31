//! Other makers' apps that talk to the same devices: Logitech G HUB, Logitech Gaming Software,
//! Razer Synapse and Corsair iCUE. While one runs it can undo AnyGear's changes (it puts its own profile
//! back), so the app says so and offers to close it.
//!
//! Only process names are read. Closing ends this user's own processes; background services
//! that run as the system (G HUB's updater, Synapse's service) can't be closed without
//! administrator rights, and AnyGear doesn't ask for them.

use serde::Serialize;

/// One maker's app and the program names it runs as (lower case, without `.exe`).
struct Rival {
    name: &'static str,
    programs: &'static [&'static str],
    /// How to stop it starting at sign-in, in words for people.
    startup: &'static str,
}

const RIVALS: &[Rival] = &[
    Rival {
        name: "Logitech G HUB",
        programs: &["lghub", "lghub_agent", "lghub_system_tray"],
        startup: "In G HUB, open Settings and turn off “Start at login”, or uninstall it.",
    },
    Rival {
        name: "Logitech Gaming Software",
        programs: &["lcore"],
        startup: "Uninstall it, or turn it off under Startup apps in Task Manager.",
    },
    Rival {
        name: "Razer Synapse",
        programs: &[
            "razerappengine",
            "razer synapse 3",
            "razer synapse",
            "razer synapse service process",
            "razercentral",
        ],
        startup: "In Synapse's settings, turn off starting with Windows, or uninstall it.",
    },
    Rival {
        name: "Corsair iCUE",
        programs: &["icue"],
        startup: "In iCUE's settings, turn off starting with the computer, or uninstall it.",
    },
];

/// One rival app that is running now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Running {
    pub name: &'static str,
    /// Its programs that are running.
    pub programs: Vec<String>,
    pub startup: &'static str,
}

/// A program name as compared: lower case, without a folder or `.exe`.
fn clean(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .to_lowercase();
    base.strip_suffix(".exe")
        .map(str::to_string)
        .unwrap_or(base)
}

/// Which rival apps these running programs belong to.
pub fn running_from(programs: &[String]) -> Vec<Running> {
    let names: Vec<String> = programs.iter().map(|p| clean(p)).collect();
    RIVALS
        .iter()
        .filter_map(|r| {
            let mut found: Vec<String> = r
                .programs
                .iter()
                .filter(|p| names.iter().any(|n| n == *p))
                .map(|p| p.to_string())
                .collect();
            found.dedup();
            (!found.is_empty()).then_some(Running {
                name: r.name,
                programs: found,
                startup: r.startup,
            })
        })
        .collect()
}

/// The rival apps running now.
pub fn running() -> Vec<Running> {
    running_from(&os::programs())
}

/// Closes a rival app by its name. Returns what is still running of it afterwards, which is
/// empty when it closed.
pub fn close(name: &str) -> Result<Vec<String>, String> {
    let rival = RIVALS
        .iter()
        .find(|r| r.name == name)
        .ok_or_else(|| format!("AnyGear doesn't know an app called {name}."))?;
    os::end(rival.programs);
    std::thread::sleep(std::time::Duration::from_millis(500));
    Ok(running_from(&os::programs())
        .into_iter()
        .find(|r| r.name == name)
        .map(|r| r.programs)
        .unwrap_or_default())
}

#[cfg(windows)]
mod os {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    /// Every process: its id and program name.
    fn processes() -> Vec<(u32, String)> {
        let mut out = Vec::new();
        // SAFETY: the snapshot handle is checked and closed; the entry's size is set as the
        // API requires, and its name is read only up to its terminating zero.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut entry) != 0;
            while ok {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|c| *c == 0)
                    .unwrap_or(entry.szExeFile.len());
                out.push((
                    entry.th32ProcessID,
                    String::from_utf16_lossy(&entry.szExeFile[..len]),
                ));
                ok = Process32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
        }
        out
    }

    pub fn programs() -> Vec<String> {
        processes().into_iter().map(|(_, n)| n).collect()
    }

    /// Ends this user's processes with these program names; ones it may not end are left.
    pub fn end(names: &[&str]) {
        for (pid, name) in processes() {
            if !names.contains(&super::clean(&name).as_str()) {
                continue;
            }
            // SAFETY: the handle is checked before use and closed after.
            unsafe {
                let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if !h.is_null() {
                    TerminateProcess(h, 1);
                    CloseHandle(h);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod os {
    use std::process::Command;

    /// Every process's program name, from `ps` (macOS and Linux both have it).
    pub fn programs() -> Vec<String> {
        let Ok(out) = Command::new("ps").args(["-A", "-o", "comm="]).output() else {
            return Vec::new();
        };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }

    /// Asks this user's processes with these program names to quit.
    pub fn end(names: &[&str]) {
        for name in names {
            let _ = Command::new("pkill").args(["-x", name]).status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_rivals_by_program_name() {
        let programs = [
            "C:\\Program Files\\LGHUB\\lghub_agent.exe".to_string(),
            "LGHUB.EXE".to_string(),
            "explorer.exe".to_string(),
            "/Applications/lghub.app/Contents/MacOS/lghub".to_string(),
        ];
        let found = running_from(&programs);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Logitech G HUB");
        assert_eq!(found[0].programs, vec!["lghub", "lghub_agent"]);
    }

    #[test]
    fn finds_icue() {
        let found = running_from(&["iCUE.exe".to_string()]);
        assert_eq!(found[0].name, "Corsair iCUE");
    }

    #[test]
    fn finds_nothing_without_rivals() {
        assert!(running_from(&["anygeard".to_string(), "steam.exe".to_string()]).is_empty());
    }

    #[test]
    fn refuses_unknown_names() {
        assert!(close("Notepad").is_err());
    }
}
