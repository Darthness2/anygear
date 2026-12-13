//! Putting a force feedback LUT where racing games read it, and saying whether it will take
//! effect. Only files in the games' own settings folders are touched, never the games.
//!
//! - Assetto Corsa reads `Documents\Assetto Corsa\cfg\ff_post_process.ini` when it starts:
//!   `[HEADER] TYPE=LUT`, `ENABLED=1` and `[LUT] CURVE=<file in the same folder>`. Content Manager
//!   (and Custom Shaders Patch's controller settings) can write that file too.
//! - BeamNG.drive reads `<user folder>\settings\inputmaps\wheel.*` when it starts or on Ctrl+L,
//!   and only uses it with "Use response correction curve" turned on in the wheel's force
//!   feedback settings (BeamNG's steering wheel setup guide). The user folder has been
//!   `%LOCALAPPDATA%\BeamNG\BeamNG.drive\current` since 0.36, `%LOCALAPPDATA%\BeamNG.drive\<version>`
//!   before that, and `Documents\BeamNG.drive` long ago.
//!
//! Whatever AnyGear replaces is kept next to it with `.anygear-backup` added, and Remove puts it
//! back. Pure apart from the file system, with the folders passed in, so it is tested on
//! temporary folders.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

const BACKUP: &str = ".anygear-backup";
/// The name BeamNG looks for, with AnyGear's file format.
const BEAMNG_FILE: &str = "wheel.lut";
const AC_INI: &str = "ff_post_process.ini";

/// Where the games keep their settings on this computer.
pub struct Places {
    pub documents: Option<PathBuf>,
    pub local_data: Option<PathBuf>,
}

impl Places {
    pub fn here() -> Self {
        Self {
            documents: dirs::document_dir(),
            local_data: dirs::data_local_dir(),
        }
    }
}

/// One game, as found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameStatus {
    /// `assetto_corsa` or `beamng`.
    pub game: &'static str,
    pub name: &'static str,
    /// Its settings folder was found.
    pub found: bool,
    /// The folder AnyGear would write to, to show the person.
    pub folder: Option<String>,
    /// The LUT the game will use, if it will use one (a file name).
    pub active: Option<String>,
    /// The LUT in use is one AnyGear put there.
    pub ours: bool,
    /// What still has to happen, or could get in the way, in words for people.
    pub notes: Vec<String>,
    /// AnyGear changed something it can put back.
    pub can_remove: bool,
}

/// `Documents\Assetto Corsa\cfg`, when it exists (the game makes it on first start).
fn ac_folder(p: &Places) -> Option<PathBuf> {
    let dir = p.documents.as_ref()?.join("Assetto Corsa").join("cfg");
    dir.is_dir().then_some(dir)
}

/// The BeamNG user folder: the newest layout that exists and has a `settings` folder.
fn beamng_folder(p: &Places) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(local) = &p.local_data {
        candidates.push(local.join("BeamNG").join("BeamNG.drive").join("current"));
        // Before 0.36: one folder per version, such as 0.35; the highest wins.
        if let Ok(entries) = fs::read_dir(local.join("BeamNG.drive")) {
            let mut versions: Vec<(Vec<u32>, PathBuf)> = entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let parts: Option<Vec<u32>> = name.split('.').map(|n| n.parse().ok()).collect();
                    Some((parts?, e.path()))
                })
                .collect();
            versions.sort();
            candidates.extend(versions.into_iter().rev().map(|(_, path)| path));
        }
    }
    if let Some(docs) = &p.documents {
        candidates.push(docs.join("BeamNG.drive"));
    }
    candidates.into_iter().find(|c| c.join("settings").is_dir())
}

fn backup_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(BACKUP);
    PathBuf::from(name)
}

/// Keeps a copy of `path` before AnyGear first changes it; a copy already there is the
/// original and is never overwritten.
fn back_up(path: &Path) -> std::io::Result<()> {
    let backup = backup_of(path);
    if path.exists() && !backup.exists() {
        fs::copy(path, backup)?;
    }
    Ok(())
}

// --- A small INI reader and writer: keeps every other line as it was. ---

fn ini_get(text: &str, section: &str, key: &str) -> Option<String> {
    let mut current = String::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            current = t[1..t.len() - 1].trim().to_ascii_uppercase();
        } else if current == section {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim().eq_ignore_ascii_case(key) {
                    return Some(v.split(';').next().unwrap_or("").trim().to_string());
                }
            }
        }
    }
    None
}

fn ini_set(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_section = false;
    let mut done = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if in_section && !done {
                // Add the key at the end of its section, before any blank lines.
                let at = out
                    .iter()
                    .rposition(|l| !l.trim().is_empty())
                    .map_or(0, |i| i + 1);
                out.insert(at, format!("{key}={value}"));
                done = true;
            }
            in_section = t[1..t.len() - 1].trim().eq_ignore_ascii_case(section);
        } else if in_section && !done {
            if let Some((k, _)) = t.split_once('=') {
                if k.trim().eq_ignore_ascii_case(key) {
                    out.push(format!("{key}={value}"));
                    done = true;
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    if !done {
        if in_section {
            let at = out
                .iter()
                .rposition(|l| !l.trim().is_empty())
                .map_or(0, |i| i + 1);
            out.insert(at, format!("{key}={value}"));
        } else {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push(format!("[{section}]"));
            out.push(format!("{key}={value}"));
        }
    }
    out.join("\r\n") + "\r\n"
}

/// A file AnyGear wrote: every line `number|number`, starting at 0|0.
fn is_anygear_lut(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|t| t.starts_with("0.000|0.000"))
}

// --- Assetto Corsa ---

pub fn assetto_corsa(p: &Places) -> GameStatus {
    let mut s = GameStatus {
        game: "assetto_corsa",
        name: "Assetto Corsa",
        found: false,
        folder: None,
        active: None,
        ours: false,
        notes: Vec::new(),
        can_remove: false,
    };
    let Some(dir) = ac_folder(p) else {
        s.notes.push("Not found. Start Assetto Corsa once so it makes its settings folder (Documents\\Assetto Corsa\\cfg), then look again.".into());
        return s;
    };
    s.found = true;
    s.folder = Some(dir.display().to_string());
    let ini = dir.join(AC_INI);
    s.can_remove = backup_of(&ini).exists();
    let text = fs::read_to_string(&ini).unwrap_or_default();
    let kind = ini_get(&text, "HEADER", "TYPE").unwrap_or_default();
    let enabled = ini_get(&text, "HEADER", "ENABLED").unwrap_or_default() == "1";
    let curve = ini_get(&text, "LUT", "CURVE").unwrap_or_default();
    if kind.eq_ignore_ascii_case("LUT") && enabled && !curve.is_empty() {
        if dir.join(&curve).is_file() {
            s.ours = is_anygear_lut(&dir.join(&curve));
            s.active = Some(curve);
            s.notes
                .push("Takes effect the next time Assetto Corsa starts.".into());
        } else {
            s.notes.push(format!(
                "Assetto Corsa is set to use {curve}, but that file isn't in the folder, so it uses none."
            ));
        }
    } else if !text.is_empty() {
        s.notes.push("Assetto Corsa isn't using a LUT now.".into());
    }
    if p.local_data
        .as_ref()
        .is_some_and(|l| l.join("AcTools Content Manager").is_dir())
    {
        s.notes.push("Content Manager is installed. If you start the game from it, it can change this setting: in its force feedback settings, check that post-processing uses this LUT.".into());
    }
    s
}

pub fn install_assetto_corsa(p: &Places, text: &str, file: &str) -> Result<GameStatus, String> {
    let dir = ac_folder(p).ok_or("Assetto Corsa's settings folder wasn't found.")?;
    let ini = dir.join(AC_INI);
    let lut = dir.join(file);
    let fail = |e: std::io::Error| format!("Couldn't write to Assetto Corsa's settings: {e}");
    back_up(&ini).map_err(fail)?;
    if !is_anygear_lut(&lut) {
        back_up(&lut).map_err(fail)?;
    }
    fs::write(&lut, text).map_err(fail)?;
    let mut ini_text = fs::read_to_string(&ini).unwrap_or_default();
    if ini_get(&ini_text, "HEADER", "VERSION").is_none() {
        ini_text = ini_set(&ini_text, "HEADER", "VERSION", "1");
    }
    ini_text = ini_set(&ini_text, "HEADER", "TYPE", "LUT");
    ini_text = ini_set(&ini_text, "HEADER", "ENABLED", "1");
    ini_text = ini_set(&ini_text, "LUT", "CURVE", file);
    fs::write(&ini, ini_text).map_err(fail)?;
    Ok(assetto_corsa(p))
}

pub fn remove_assetto_corsa(p: &Places, file: &str) -> Result<GameStatus, String> {
    let dir = ac_folder(p).ok_or("Assetto Corsa's settings folder wasn't found.")?;
    let fail = |e: std::io::Error| format!("Couldn't change Assetto Corsa's settings: {e}");
    let ini = dir.join(AC_INI);
    restore(&ini).map_err(fail)?;
    let lut = dir.join(file);
    if backup_of(&lut).exists() {
        restore(&lut).map_err(fail)?;
    } else if is_anygear_lut(&lut) {
        fs::remove_file(&lut).map_err(fail)?;
    }
    Ok(assetto_corsa(p))
}

/// Puts the backup back in place of `path`; without one, nothing changes.
fn restore(path: &Path) -> std::io::Result<()> {
    let backup = backup_of(path);
    if backup.exists() {
        fs::copy(&backup, path)?;
        fs::remove_file(backup)?;
    }
    Ok(())
}

// --- BeamNG.drive ---

fn inputmaps(user: &Path) -> PathBuf {
    user.join("settings").join("inputmaps")
}

/// Other `wheel.*` curve files, which BeamNG might pick instead of AnyGear's.
fn other_wheel_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    name.starts_with("wheel.") && name != BEAMNG_FILE && !name.ends_with(BACKUP)
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn beamng(p: &Places) -> GameStatus {
    let mut s = GameStatus {
        game: "beamng",
        name: "BeamNG.drive",
        found: false,
        folder: None,
        active: None,
        ours: false,
        notes: Vec::new(),
        can_remove: false,
    };
    let Some(user) = beamng_folder(p) else {
        s.notes.push("Not found. Start BeamNG.drive once so it makes its user folder, then look again. If you moved the user folder, put wheel.lut in its settings\\inputmaps folder yourself.".into());
        return s;
    };
    s.found = true;
    let dir = inputmaps(&user);
    s.folder = Some(dir.display().to_string());
    let lut = dir.join(BEAMNG_FILE);
    let others = other_wheel_files(&dir);
    s.can_remove = is_anygear_lut(&lut) || dir.join(format!("{BEAMNG_FILE}{BACKUP}")).exists();
    if lut.is_file() {
        s.ours = is_anygear_lut(&lut);
        s.active = Some(BEAMNG_FILE.into());
        s.notes.push("BeamNG uses it only with \"Use response correction curve\" turned on: Options, Controls, your wheel, force feedback settings. Then press Ctrl+L in the game or restart it.".into());
    }
    if !others.is_empty() {
        let names: Vec<String> = others
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .collect();
        s.notes.push(format!(
            "Another curve file is there too ({}), and BeamNG may use that one instead.",
            names.join(", ")
        ));
    }
    s
}

pub fn install_beamng(p: &Places, text: &str) -> Result<GameStatus, String> {
    let user = beamng_folder(p).ok_or("BeamNG.drive's user folder wasn't found.")?;
    let dir = inputmaps(&user);
    let fail = |e: std::io::Error| format!("Couldn't write to BeamNG's settings: {e}");
    fs::create_dir_all(&dir).map_err(fail)?;
    let lut = dir.join(BEAMNG_FILE);
    if !is_anygear_lut(&lut) {
        back_up(&lut).map_err(fail)?;
    }
    // Other curve files are moved aside (kept, with .anygear-backup) so BeamNG has one to use.
    for other in other_wheel_files(&dir) {
        let backup = backup_of(&other);
        if backup.exists() {
            fs::remove_file(&other).map_err(fail)?;
        } else {
            fs::rename(&other, backup).map_err(fail)?;
        }
    }
    fs::write(&lut, text).map_err(fail)?;
    Ok(beamng(p))
}

pub fn remove_beamng(p: &Places) -> Result<GameStatus, String> {
    let user = beamng_folder(p).ok_or("BeamNG.drive's user folder wasn't found.")?;
    let dir = inputmaps(&user);
    let fail = |e: std::io::Error| format!("Couldn't change BeamNG's settings: {e}");
    let lut = dir.join(BEAMNG_FILE);
    if is_anygear_lut(&lut) {
        fs::remove_file(&lut).map_err(fail)?;
    }
    // Everything AnyGear moved aside goes back.
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(original) = name.strip_suffix(BACKUP) {
                if original.to_lowercase().starts_with("wheel.") {
                    fs::rename(e.path(), dir.join(original)).map_err(fail)?;
                }
            }
        }
    }
    Ok(beamng(p))
}

/// A LUT file in a game's settings folder, to show and compare.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameLut {
    /// `assetto_corsa` or `beamng`.
    pub game: &'static str,
    pub file: String,
    /// The file's lines, when it is small enough to be a LUT (64 KB).
    pub text: Option<String>,
    /// The game uses this one.
    pub active: bool,
    /// AnyGear made it.
    pub ours: bool,
    /// A copy AnyGear kept of what it replaced; Remove puts it back.
    pub backup: bool,
}

fn game_lut(game: &'static str, path: &Path, active: bool) -> Option<GameLut> {
    let file = path.file_name()?.to_string_lossy().to_string();
    let text = fs::metadata(path)
        .ok()
        .filter(|m| m.is_file() && m.len() <= 64 * 1024)
        .and_then(|_| fs::read_to_string(path).ok());
    Some(GameLut {
        game,
        backup: file.ends_with(BACKUP),
        ours: text
            .as_deref()
            .is_some_and(|t| t.starts_with("0.000|0.000")),
        text,
        active,
        file,
    })
}

fn files_in(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| keep(&n.to_string_lossy().to_lowercase()))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// Every LUT already in the games' folders: Assetto Corsa's `cfg\*.lut` (any tool's) and
/// BeamNG's `wheel.*`, with the copies AnyGear kept.
pub fn luts(p: &Places) -> Vec<GameLut> {
    let mut out = Vec::new();
    if let Some(dir) = ac_folder(p) {
        let active = assetto_corsa(p).active;
        for path in files_in(&dir, |n| {
            n.ends_with(".lut") || n.ends_with(&format!(".lut{BACKUP}"))
        }) {
            let is_active = active.as_deref().is_some_and(|a| {
                path.file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(a))
            });
            out.extend(game_lut("assetto_corsa", &path, is_active));
        }
    }
    if let Some(user) = beamng_folder(p) {
        let dir = inputmaps(&user);
        for path in files_in(&dir, |n| n.starts_with("wheel.")) {
            let is_active = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(BEAMNG_FILE));
            out.extend(game_lut("beamng", &path, is_active));
        }
    }
    out
}

/// Points Assetto Corsa at a LUT already in its folder (one another tool made, say), without
/// changing the file. Remove puts the settings back.
pub fn use_assetto_corsa(p: &Places, file: &str) -> Result<GameStatus, String> {
    let dir = ac_folder(p).ok_or("Assetto Corsa's settings folder wasn't found.")?;
    let plain = !file.contains(['/', '\\']) && file.to_lowercase().ends_with(".lut");
    if !plain || !dir.join(file).is_file() {
        return Err(format!("{file} isn't in Assetto Corsa's settings folder."));
    }
    let ini = dir.join(AC_INI);
    let fail = |e: std::io::Error| format!("Couldn't write to Assetto Corsa's settings: {e}");
    back_up(&ini).map_err(fail)?;
    let mut ini_text = fs::read_to_string(&ini).unwrap_or_default();
    if ini_get(&ini_text, "HEADER", "VERSION").is_none() {
        ini_text = ini_set(&ini_text, "HEADER", "VERSION", "1");
    }
    ini_text = ini_set(&ini_text, "HEADER", "TYPE", "LUT");
    ini_text = ini_set(&ini_text, "HEADER", "ENABLED", "1");
    ini_text = ini_set(&ini_text, "LUT", "CURVE", file);
    fs::write(&ini, ini_text).map_err(fail)?;
    Ok(assetto_corsa(p))
}

/// Every game, as found now.
pub fn all(p: &Places) -> Vec<GameStatus> {
    vec![assetto_corsa(p), beamng(p)]
}

#[cfg(test)]
mod tests {
    use super::*;

    const LUT: &str = "0.000|0.000\n0.500|0.700\n1.000|1.000\n";

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anygear-games-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn places(root: &Path) -> Places {
        Places {
            documents: Some(root.join("Documents")),
            local_data: Some(root.join("Local")),
        }
    }

    #[test]
    fn ini_values_are_read_and_set_keeping_everything_else() {
        let text = "[HEADER]\r\nVERSION=1\r\nTYPE=GAMMA ; comment\r\nENABLED=0\r\n\r\n[GAMMA]\r\nVALUE=0.5\r\n\r\n[LUT]\r\nCURVE=old.lut\r\n";
        assert_eq!(ini_get(text, "HEADER", "TYPE").as_deref(), Some("GAMMA"));
        let set = ini_set(text, "HEADER", "TYPE", "LUT");
        let set = ini_set(&set, "LUT", "CURVE", "new.lut");
        let set = ini_set(&set, "HEADER", "EXTRA", "2");
        assert_eq!(ini_get(&set, "HEADER", "TYPE").as_deref(), Some("LUT"));
        assert_eq!(ini_get(&set, "LUT", "CURVE").as_deref(), Some("new.lut"));
        assert_eq!(ini_get(&set, "HEADER", "EXTRA").as_deref(), Some("2"));
        assert_eq!(ini_get(&set, "GAMMA", "VALUE").as_deref(), Some("0.5"));
        assert!(set.contains("ENABLED=0\r\nEXTRA=2\r\n\r\n[GAMMA]"), "{set}");
        let fresh = ini_set("", "LUT", "CURVE", "a.lut");
        assert_eq!(fresh, "[LUT]\r\nCURVE=a.lut\r\n");
    }

    #[test]
    fn assetto_corsa_is_found_set_up_and_put_back() {
        let root = temp("ac");
        let p = places(&root);
        assert!(!assetto_corsa(&p).found);
        let cfg = root.join("Documents/Assetto Corsa/cfg");
        fs::create_dir_all(&cfg).unwrap();
        let original = "[HEADER]\r\nVERSION=1\r\nTYPE=GAMMA\r\nENABLED=0\r\n\r\n[GAMMA]\r\nVALUE=0.5\r\n\r\n[LUT]\r\nCURVE=crazy1.lut\r\n";
        fs::write(cfg.join(AC_INI), original).unwrap();
        let before = assetto_corsa(&p);
        assert!(before.found && before.active.is_none() && !before.can_remove);

        let after = install_assetto_corsa(&p, LUT, "g29.lut").unwrap();
        assert_eq!(after.active.as_deref(), Some("g29.lut"));
        assert!(after.ours && after.can_remove);
        assert_eq!(fs::read_to_string(cfg.join("g29.lut")).unwrap(), LUT);
        let ini = fs::read_to_string(cfg.join(AC_INI)).unwrap();
        assert_eq!(ini_get(&ini, "GAMMA", "VALUE").as_deref(), Some("0.5"));

        // Installing again keeps the first backup: the original.
        install_assetto_corsa(&p, LUT, "g29.lut").unwrap();
        let removed = remove_assetto_corsa(&p, "g29.lut").unwrap();
        assert!(removed.active.is_none() && !removed.can_remove);
        assert_eq!(fs::read_to_string(cfg.join(AC_INI)).unwrap(), original);
        assert!(!cfg.join("g29.lut").exists());
    }

    #[test]
    fn assetto_corsa_reports_a_curve_that_is_missing_and_content_manager() {
        let root = temp("ac-missing");
        let p = places(&root);
        let cfg = root.join("Documents/Assetto Corsa/cfg");
        fs::create_dir_all(&cfg).unwrap();
        fs::create_dir_all(root.join("Local/AcTools Content Manager")).unwrap();
        fs::write(
            cfg.join(AC_INI),
            "[HEADER]\nTYPE=LUT\nENABLED=1\n[LUT]\nCURVE=gone.lut\n",
        )
        .unwrap();
        let s = assetto_corsa(&p);
        assert!(s.active.is_none());
        assert!(s.notes.iter().any(|n| n.contains("gone.lut")));
        assert!(s.notes.iter().any(|n| n.contains("Content Manager")));
    }

    #[test]
    fn beamng_picks_the_newest_user_folder() {
        let root = temp("beamng-folder");
        let p = places(&root);
        assert!(!beamng(&p).found);
        for v in ["0.9", "0.34", "0.35"] {
            fs::create_dir_all(root.join(format!("Local/BeamNG.drive/{v}/settings"))).unwrap();
        }
        assert!(beamng(&p).folder.unwrap().contains("0.35"));
        fs::create_dir_all(root.join("Local/BeamNG/BeamNG.drive/current/settings")).unwrap();
        assert!(beamng(&p).folder.unwrap().contains("current"));
    }

    #[test]
    fn beamng_gets_wheel_lut_and_other_curves_are_moved_aside_and_back() {
        let root = temp("beamng");
        let p = places(&root);
        let maps = root.join("Local/BeamNG/BeamNG.drive/current/settings/inputmaps");
        fs::create_dir_all(&maps).unwrap();
        fs::write(maps.join("wheel.csv"), "force, startX\n").unwrap();
        fs::write(maps.join("c24f046d.diff"), "{}").unwrap();
        let before = beamng(&p);
        assert!(before.active.is_none());
        assert!(before.notes.iter().any(|n| n.contains("wheel.csv")));

        let after = install_beamng(&p, LUT).unwrap();
        assert_eq!(after.active.as_deref(), Some("wheel.lut"));
        assert!(after.ours && after.can_remove);
        assert!(!maps.join("wheel.csv").exists());
        assert!(maps.join("wheel.csv.anygear-backup").exists());
        assert!(after
            .notes
            .iter()
            .any(|n| n.contains("response correction")));
        assert!(maps.join("c24f046d.diff").exists(), "bindings untouched");

        let removed = remove_beamng(&p).unwrap();
        assert!(removed.active.is_none() && !removed.can_remove);
        assert!(maps.join("wheel.csv").exists());
        assert!(!maps.join("wheel.lut").exists());
    }

    #[test]
    fn luts_already_in_the_games_are_listed_and_one_can_be_picked() {
        let root = temp("luts");
        let p = places(&root);
        assert!(luts(&p).is_empty());
        let cfg = root.join("Documents/Assetto Corsa/cfg");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(cfg.join("lutgen.lut"), "0|0\n0.5|0.8\n1|1\n").unwrap();
        fs::write(cfg.join("controls.ini"), "[X]\n").unwrap();
        install_assetto_corsa(&p, LUT, "g29.lut").unwrap();
        let maps = root.join("Local/BeamNG/BeamNG.drive/current/settings/inputmaps");
        fs::create_dir_all(&maps).unwrap();
        fs::write(maps.join("wheel.csv"), "force, startX\n").unwrap();
        install_beamng(&p, LUT).unwrap();

        let all = luts(&p);
        let files: Vec<(&str, &str, bool, bool, bool)> = all
            .iter()
            .map(|l| (l.game, l.file.as_str(), l.active, l.ours, l.backup))
            .collect();
        assert_eq!(
            files,
            vec![
                ("assetto_corsa", "g29.lut", true, true, false),
                ("assetto_corsa", "lutgen.lut", false, false, false),
                ("beamng", "wheel.csv.anygear-backup", false, false, true),
                ("beamng", "wheel.lut", true, true, false),
            ]
        );
        assert_eq!(all[1].text.as_deref(), Some("0|0\n0.5|0.8\n1|1\n"));

        let picked = use_assetto_corsa(&p, "lutgen.lut").unwrap();
        assert_eq!(picked.active.as_deref(), Some("lutgen.lut"));
        assert!(!picked.ours);
        assert!(use_assetto_corsa(&p, "missing.lut").is_err());
        assert!(use_assetto_corsa(&p, "../controls.ini").is_err());
        assert!(use_assetto_corsa(&p, "controls.ini").is_err());
        // Remove still puts the game's settings back as they were before AnyGear.
        let removed = remove_assetto_corsa(&p, "g29.lut").unwrap();
        assert!(removed.active.is_none());
        assert!(cfg.join("lutgen.lut").exists());
    }

    #[test]
    fn someone_elses_wheel_lut_is_kept() {
        let root = temp("beamng-theirs");
        let p = places(&root);
        let maps = root.join("Local/BeamNG/BeamNG.drive/current/settings/inputmaps");
        fs::create_dir_all(&maps).unwrap();
        fs::write(maps.join("wheel.lut"), "0|0\n1|1\n").unwrap();
        assert!(!beamng(&p).ours);
        install_beamng(&p, LUT).unwrap();
        remove_beamng(&p).unwrap();
        assert_eq!(
            fs::read_to_string(maps.join("wheel.lut")).unwrap(),
            "0|0\n1|1\n"
        );
    }
}
