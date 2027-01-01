//! The equaliser on Linux: PipeWire's own filter chain, in front of one output.
//!
//! Each output that is on gets a small `pipewire` process running AnyGear's filters as a "smart
//! filter", which WirePlumber 0.5 and newer places between the apps and that output by itself.
//! Apps and the sound settings keep showing the real output. When the process ends, sound goes
//! straight to the output again. Facts from PipeWire's filter-chain page and WirePlumber's "Smart
//! filters" page.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::equalizer::{preamp, Setting, BANDS, Q};
use super::linux::pactl;

/// Every filter's node starts with this, so the sound list can leave them out.
pub const PREFIX: &str = "anygear-eq.";
/// How often to look whether a filter has stopped, for example because PipeWire restarted.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// How many times in a row to start a filter that stops again.
const TRIES: u32 = 12;

/// Whether this computer can run it: PipeWire, and WirePlumber 0.5 or newer.
pub fn available() -> bool {
    static WIREPLUMBER: OnceLock<bool> = OnceLock::new();
    let new_enough = *WIREPLUMBER.get_or_init(|| {
        Command::new("wireplumber")
            .arg("--version")
            .output()
            .is_ok_and(|o| has_smart_filters(&String::from_utf8_lossy(&o.stdout)))
    });
    new_enough && pactl(&["info"]).is_ok_and(|t| t.contains("PipeWire"))
}

/// Reads "Linked with libwireplumber 0.5.8".
fn has_smart_filters(version: &str) -> bool {
    version
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Linked with libwireplumber "))
        .any(|v| {
            let mut parts = v.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
            let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
            (major, minor) >= (0, 5)
        })
}

/// PulseAudio's channel names to PipeWire's. `None` for a layout with any other channel: leaving
/// one out would silence that speaker.
fn positions(channel_map: &str) -> Option<String> {
    let names: Option<Vec<&str>> = channel_map
        .split(',')
        .map(|c| {
            Some(match c.trim() {
                "mono" => "MONO",
                "front-left" => "FL",
                "front-right" => "FR",
                "front-center" => "FC",
                "lfe" => "LFE",
                "rear-left" => "RL",
                "rear-right" => "RR",
                "rear-center" => "RC",
                "side-left" => "SL",
                "side-right" => "SR",
                _ => return None,
            })
        })
        .collect();
    names.map(|n| n.join(" "))
}

/// A string as PipeWire's config format takes it, which is JSON's way.
fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

/// The config of the process that filters one output.
fn config(sink: &str, positions: &str, gains: &[i8]) -> String {
    let channels = positions.split(' ').count();
    // PipeWire's own parametric equaliser uses a shelf at 0 Hz as its preamp too.
    let mut nodes = format!(
        "{{ type = builtin name = pre label = bq_highshelf control = {{ Freq = 0 Q = 1.0 Gain = {:.1} }} }}\n",
        preamp(gains)
    );
    let mut links = String::new();
    let mut before = "pre".to_string();
    for (i, (hz, gain)) in BANDS.iter().zip(gains).enumerate() {
        nodes += &format!("{{ type = builtin name = b{i} label = bq_peaking control = {{ Freq = {hz} Q = {Q} Gain = {gain}.0 }} }}\n");
        links += &format!("{{ output = \"{before}:Out\" input = \"b{i}:In\" }}\n");
        before = format!("b{i}");
    }
    let node = quoted(&format!("{PREFIX}{sink}"));
    let out = quoted(&format!("anygear-eq-out.{sink}"));
    let target = quoted(sink);
    format!(
        "# Written by AnyGear.
context.spa-libs = {{
  audio.convert.* = audioconvert/libspa-audioconvert
  support.* = support/libspa-support
}}
context.modules = [
{{ name = libpipewire-module-rt args = {{ }} flags = [ ifexists nofail ] }}
{{ name = libpipewire-module-protocol-native }}
{{ name = libpipewire-module-client-node }}
{{ name = libpipewire-module-adapter }}
{{ name = libpipewire-module-filter-chain args = {{
  node.description = \"AnyGear equaliser\"
  media.name = \"AnyGear equaliser\"
  filter.graph = {{
nodes = [
{nodes}]
links = [
{links}]
  }}
  audio.channels = {channels}
  audio.position = [ {positions} ]
  capture.props = {{
    node.name = {node}
    media.class = Audio/Sink
    filter.smart = true
    filter.smart.name = {node}
    filter.smart.target = {{ node.name = {target} }}
  }}
  playback.props = {{
    node.name = {out}
    node.passive = true
    stream.dont-remix = true
  }}
}} }}
]
"
    )
}

/// The same gains as a change to a filter that is already running.
fn params(gains: &[i8]) -> String {
    let bands: String = gains
        .iter()
        .enumerate()
        .map(|(i, g)| format!(" \"b{i}:Gain\" {g}.0"))
        .collect();
    format!(
        "{{ params = [ \"pre:Gain\" {:.1}{bands} ] }}",
        preamp(gains)
    )
}

fn sinks() -> Vec<Value> {
    pactl(&["--format=json", "list", "sinks"])
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn sink(name: &str) -> Option<Value> {
    sinks().into_iter().find(|s| s["name"] == name)
}

/// The PipeWire id of an output's running filter.
fn filter_id(output: &str) -> Option<String> {
    let found = sink(&format!("{PREFIX}{output}"))?;
    found["properties"]["object.id"]
        .as_str()
        .map(str::to_string)
}

struct Filter {
    child: Option<Child>,
    gains: Vec<i8>,
    config: PathBuf,
    tries: u32,
}

impl Filter {
    fn running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn start(&mut self, output: &str) -> Result<(), String> {
        self.stop();
        // An unplugged output has nothing to filter; it is tried again when it is back.
        let found = sink(output).ok_or("That audio device isn't connected any more.")?;
        let positions = found["channel_map"]
            .as_str()
            .and_then(positions)
            .ok_or("The equaliser doesn't know this device's speaker layout.")?;
        let failed = |e: std::io::Error| format!("Couldn't start the equaliser: {e}");
        if let Some(dir) = self.config.parent() {
            std::fs::create_dir_all(dir).map_err(failed)?;
        }
        std::fs::write(&self.config, config(output, &positions, &self.gains)).map_err(failed)?;
        // `setpriv` ends the filter with the service, however the service ends.
        let child = Command::new("setpriv")
            .args(["--pdeathsig", "TERM", "pipewire", "-c"])
            .arg(&self.config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        self.child = Some(child);
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until && self.running() {
            if filter_id(output).is_some() {
                self.tries = 0;
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.stop();
        Err("PipeWire didn't start the equaliser.".into())
    }

    /// Changes the gains without a gap in the sound, when the filter is running.
    fn tune(&mut self, output: &str) -> bool {
        self.running()
            && filter_id(output).is_some_and(|id| {
                Command::new("pw-cli")
                    .args(["set-param", &id, "Props", &params(&self.gains)])
                    .stdin(Stdio::null())
                    .output()
                    .is_ok_and(|o| {
                        o.status.success() && !String::from_utf8_lossy(&o.stderr).contains("Error")
                    })
            })
    }
}

struct Change {
    output: String,
    setting: Setting,
    done: Sender<Result<(), String>>,
}

/// Runs the filters. They all belong to one thread, which lives as long as the service:
/// `setpriv --pdeathsig` ends a process when the thread that started it ends.
pub struct Filters {
    changes: Sender<Change>,
}

impl Filters {
    /// `dir` is where the filters' configs are kept.
    pub fn new(dir: PathBuf) -> Self {
        let (changes, inbox) = channel();
        std::thread::spawn(move || supervise(&inbox, &dir));
        Self { changes }
    }

    pub fn set(&self, output: &str, setting: &Setting) -> Result<(), String> {
        let stopped = || "The equaliser stopped working. Restart AnyGear.".to_string();
        let (done, answer) = channel();
        self.changes
            .send(Change {
                output: output.to_string(),
                setting: setting.clone(),
                done,
            })
            .map_err(|_| stopped())?;
        answer.recv().map_err(|_| stopped())?
    }

    /// Starts an output's filter in the background, now or once the output is there.
    pub fn restore(&self, output: &str, setting: &Setting) {
        let _ = self.changes.send(Change {
            output: output.to_string(),
            setting: setting.clone(),
            done: channel().0,
        });
    }
}

fn supervise(inbox: &Receiver<Change>, dir: &std::path::Path) {
    let mut filters: HashMap<String, Filter> = HashMap::new();
    let mut checked = Instant::now();
    loop {
        // With nothing on, sleep until asked.
        let change = if filters.is_empty() {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            inbox.recv_timeout(CHECK_EVERY)
        };
        match change {
            Ok(change) => {
                let result = apply(&mut filters, dir, &change);
                let _ = change.done.send(result);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if checked.elapsed() >= CHECK_EVERY {
            checked = Instant::now();
            for (output, filter) in &mut filters {
                if !filter.running() && filter.tries < TRIES && sink(output).is_some() {
                    filter.tries += 1;
                    let _ = filter.start(output);
                }
            }
        }
    }
    filters.values_mut().for_each(Filter::stop);
}

fn apply(
    filters: &mut HashMap<String, Filter>,
    dir: &std::path::Path,
    change: &Change,
) -> Result<(), String> {
    let output = &change.output;
    if !change.setting.on {
        if let Some(mut filter) = filters.remove(output) {
            filter.stop();
            let _ = std::fs::remove_file(&filter.config);
        }
        return Ok(());
    }
    let file: String = output
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let filter = filters.entry(output.clone()).or_insert_with(|| Filter {
        child: None,
        gains: Vec::new(),
        config: dir.join(format!("{file}.conf")),
        tries: 0,
    });
    filter.gains = change.setting.gains.clone();
    filter.tries = 0;
    if filter.tune(output) {
        return Ok(());
    }
    filter.start(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_wireplumber_0_5() {
        let says = |v: &str| {
            format!(
                "wireplumber\nCompiled with libwireplumber {v}\nLinked with libwireplumber {v}\n"
            )
        };
        assert!(has_smart_filters(&says("0.5.8")));
        assert!(has_smart_filters(&says("1.0.0")));
        assert!(!has_smart_filters(&says("0.4.17")));
        assert!(!has_smart_filters(""));
    }

    #[test]
    fn keeps_every_speaker_or_refuses() {
        assert_eq!(positions("front-left,front-right").unwrap(), "FL FR");
        assert_eq!(
            positions("front-left,front-right,rear-left,rear-right,front-center,lfe").unwrap(),
            "FL FR RL RR FC LFE"
        );
        assert_eq!(positions("front-left,aux0"), None);
    }

    #[test]
    fn config_targets_one_output_and_chains_every_band() {
        let text = config(
            "alsa_output.usb-DAC",
            "FL FR",
            &[0, 0, 0, 0, 0, 6, 0, 0, 0, -3],
        );
        assert!(text.contains("filter.smart.target = { node.name = \"alsa_output.usb-DAC\" }"));
        assert!(text.contains(
            "name = b5 label = bq_peaking control = { Freq = 1000 Q = 1.41 Gain = 6.0 }"
        ));
        assert!(text.contains("{ output = \"b8:Out\" input = \"b9:In\" }"));
        assert!(text.contains("audio.channels = 2"));
        assert!(config("a\" }", "MONO", &[0; 10]).contains(r#""a\" }""#));
    }
}
