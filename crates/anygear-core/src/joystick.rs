//! The live state of a game controller, such as a wheel and its pedals, read on demand.
//!
//! The controller's own HID report descriptor says where each axis and button sits in its
//! input report, so nothing here is specific to one model; the definition only names which
//! axis is the steering and which are pedals. Reading is a GET_REPORT request (the G29 sends
//! nothing while it's still), or, where the definition says `streamed`, listening to the reports
//! the controller keeps sending. Only reads: nothing is ever written.

use crate::capability::{LiveInputs, PedalReading};
use crate::definitions::LiveInputDef;
use crate::device::PhysicalDevice;

/// One input field from the report descriptor. Bits count from the start of the report's data
/// (after the report ID, when there is one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub struct Field {
    pub report_id: u8,
    pub page: u16,
    pub usage: u16,
    pub bit: usize,
    pub size: usize,
    pub min: i32,
    pub max: i32,
}

const GENERIC_DESKTOP: u16 = 0x01;
const BUTTON: u16 = 0x09;
const HAT: u16 = 0x39;

/// An axis name from a definition to its HID usage.
pub fn axis_usage(name: &str) -> Option<u16> {
    Some(match name {
        "x" => 0x30,
        "y" => 0x31,
        "z" => 0x32,
        "rx" => 0x33,
        "ry" => 0x34,
        "rz" => 0x35,
        "slider" => 0x36,
        "dial" => 0x37,
        _ => return None,
    })
}

fn signed(data: u32, bytes: usize) -> i32 {
    match bytes {
        1 => data as u8 as i8 as i32,
        2 => data as u16 as i16 as i32,
        _ => data as i32,
    }
}

/// The input fields of a report descriptor. Padding and constant fields are skipped.
pub fn parse_descriptor(d: &[u8]) -> Vec<Field> {
    let mut fields = Vec::new();
    let (mut page, mut min, mut max, mut size, mut count, mut report_id) =
        (0u16, 0i32, 0i32, 0usize, 0usize, 0u8);
    let mut usages: Vec<u16> = Vec::new();
    let (mut usage_min, mut usage_max) = (None::<u16>, None::<u16>);
    // Bit position per report ID.
    let mut bits: std::collections::HashMap<u8, usize> = std::collections::HashMap::new();
    let mut i = 0;
    while i < d.len() {
        let prefix = d[i];
        if prefix == 0xfe {
            // Long item: skip it.
            let len = *d.get(i + 1).unwrap_or(&0) as usize;
            i += 3 + len;
            continue;
        }
        let len = match prefix & 3 {
            3 => 4,
            n => n as usize,
        };
        let raw = d.get(i + 1..i + 1 + len).unwrap_or(&[]);
        let data = raw
            .iter()
            .rev()
            .fold(0u32, |acc, b| (acc << 8) | u32::from(*b));
        let (kind, tag) = ((prefix >> 2) & 3, prefix >> 4);
        match (kind, tag) {
            // Main items.
            (0, 0x8) => {
                let bit = bits.entry(report_id).or_insert(0);
                if data & 1 == 0 {
                    for n in 0..count {
                        let usage = if let Some(u) = usages.get(n).or(usages.last()).copied() {
                            u
                        } else if let (Some(lo), Some(hi)) = (usage_min, usage_max) {
                            (lo + n as u16).min(hi)
                        } else {
                            0
                        };
                        fields.push(Field {
                            report_id,
                            page,
                            usage,
                            bit: *bit + n * size,
                            size,
                            min,
                            max,
                        });
                    }
                }
                *bit += size * count;
                usages.clear();
                usage_min = None;
                usage_max = None;
            }
            (0, _) => {
                usages.clear();
                usage_min = None;
                usage_max = None;
            }
            // Global items.
            (1, 0x0) => page = data as u16,
            (1, 0x1) => min = signed(data, len),
            (1, 0x2) => {
                max = if min < 0 {
                    signed(data, len)
                } else {
                    data as i32
                }
            }
            (1, 0x7) => size = data as usize,
            (1, 0x8) => report_id = data as u8,
            (1, 0x9) => count = data as usize,
            // Local items.
            (2, 0x0) => usages.push(data as u16),
            (2, 0x1) => usage_min = Some(data as u16),
            (2, 0x2) => usage_max = Some(data as u16),
            _ => {}
        }
        i += 1 + len;
    }
    fields
}

/// A field's raw value from report data (bits are little-endian).
pub fn raw(data: &[u8], f: &Field) -> Option<u32> {
    let mut v = 0u32;
    for b in 0..f.size.min(32) {
        let at = f.bit + b;
        let byte = *data.get(at / 8)?;
        if byte >> (at % 8) & 1 == 1 {
            v |= 1 << b;
        }
    }
    Some(v)
}

/// A field's value: signed when its logical range goes below zero.
fn value(data: &[u8], f: &Field) -> Option<i64> {
    let v = i64::from(raw(data, f)?);
    let negative = f.min < 0 && (1..=32).contains(&f.size) && v >> (f.size - 1) & 1 == 1;
    Some(if negative { v - (1 << f.size) } else { v })
}

/// 0 to 1 across the field's logical range.
fn normalized(data: &[u8], f: &Field) -> Option<f32> {
    let span = i64::from(f.max) - i64::from(f.min);
    if span <= 0 {
        return None;
    }
    let along = value(data, f)? - i64::from(f.min);
    Some((along as f32 / span as f32).clamp(0.0, 1.0))
}

fn axis<'a>(fields: &'a [Field], name: &str) -> Option<&'a Field> {
    let usage = axis_usage(name)?;
    fields
        .iter()
        .find(|f| f.page == GENERIC_DESKTOP && f.usage == usage)
}

/// The ID of the report that carries the axes the definition names. A controller can have others,
/// such as a force feedback wheel's effect status, and Windows may list those first.
fn report_id(fields: &[Field], def: &LiveInputDef) -> u8 {
    def.steering
        .iter()
        .chain(def.pedals.iter().map(|p| &p.axis))
        .find_map(|name| axis(fields, name))
        .or(fields.first())
        .map_or(0, |f| f.report_id)
}

/// Reads the steering, pedals, buttons and hat from the data of the report that carries them (see
/// `report_id`), as the definition names them.
pub fn decode(fields: &[Field], data: &[u8], def: &LiveInputDef) -> LiveInputs {
    let id = report_id(fields, def);
    let fields: Vec<Field> = fields
        .iter()
        .filter(|f| f.report_id == id)
        .copied()
        .collect();
    let axis = |name: &str| axis(&fields, name);
    let steering = def
        .steering
        .as_deref()
        .and_then(axis)
        .and_then(|f| normalized(data, f))
        .map(|v| v * 2.0 - 1.0);
    let pedals = def
        .pedals
        .iter()
        .filter_map(|p| {
            let v = normalized(data, axis(&p.axis)?)?;
            Some(PedalReading {
                name: p.name.clone(),
                value: if p.inverted { 1.0 - v } else { v },
            })
        })
        .collect();
    let buttons = fields
        .iter()
        .filter(|f| f.page == BUTTON && raw(data, f) == Some(1))
        .map(|f| f.usage)
        .collect();
    let button_count = fields
        .iter()
        .filter(|f| f.page == BUTTON)
        .map(|f| f.usage)
        .max()
        .unwrap_or(0);
    let hat = fields
        .iter()
        .find(|f| f.page == GENERIC_DESKTOP && f.usage == HAT)
        .and_then(|f| raw(data, f))
        .filter(|v| *v <= 7)
        .map(|v| v as u8);
    LiveInputs {
        steering,
        pedals,
        buttons,
        button_count,
        hat,
    }
}

/// Reads the controller's current state from its joystick or gamepad collection.
#[cfg(not(target_arch = "wasm32"))]
pub fn read(device: &PhysicalDevice, def: &LiveInputDef) -> Result<LiveInputs, String> {
    if def.streamed {
        return listening::read(device, def);
    }
    let interface = device
        .interfaces
        .iter()
        .find(|i| i.usage_page == GENERIC_DESKTOP && matches!(i.usage, 4 | 5))
        .ok_or("This device has no game controller input.")?;
    let path = std::ffi::CString::new(interface.path.clone()).map_err(|e| e.to_string())?;
    let handle = crate::transport::open_path(&path)
        .map_err(|e| format!("Could not open the controller: {e}"))?;
    let mut descriptor = [0u8; 4096];
    let n = handle
        .get_report_descriptor(&mut descriptor)
        .map_err(|e| format!("Could not read the controller's layout: {e}"))?;
    let fields = parse_descriptor(&descriptor[..n]);
    let mut report = [0u8; 65];
    report[0] = report_id(&fields, def);
    let n = handle
        .get_input_report(&mut report)
        .map_err(|e| format!("The controller didn't report its state: {e}"))?;
    // The first byte is the report ID; the fields count from after it.
    Ok(decode(&fields, &report[1..n.max(1)], def))
}

/// Controllers that are listened to rather than asked. One thread per controller keeps it open and
/// remembers its latest reports; it ends soon after the last question, or when the controller goes.
#[cfg(not(target_arch = "wasm32"))]
mod listening {
    use std::collections::HashMap;
    use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
    use std::time::{Duration, Instant};

    use super::{decode, parse_descriptor, report_id, Field, GENERIC_DESKTOP};
    use crate::capability::LiveInputs;
    use crate::definitions::LiveInputDef;
    use crate::device::PhysicalDevice;

    /// How long the first question waits for a report to come in.
    const FIRST: Duration = Duration::from_millis(300);
    /// How long to keep listening after the last question.
    const LINGER: Duration = Duration::from_secs(2);

    struct Heard {
        /// The latest report of each ID, without the ID.
        reports: HashMap<u8, Vec<u8>>,
        asked: Instant,
        ended: bool,
    }

    pub struct Listener {
        fields: Vec<Field>,
        heard: Mutex<Heard>,
        arrived: Condvar,
    }

    fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
        m.lock().unwrap_or_else(PoisonError::into_inner)
    }

    impl Listener {
        /// Listens on a thread of its own. `next` gives one report, starting with its ID (0 when
        /// the controller doesn't number them), or an empty one when none came for a moment.
        pub fn start(
            fields: Vec<Field>,
            linger: Duration,
            mut next: impl FnMut() -> Result<Vec<u8>, String> + Send + 'static,
        ) -> Arc<Self> {
            let listener = Arc::new(Self {
                fields,
                heard: Mutex::new(Heard {
                    reports: HashMap::new(),
                    asked: Instant::now(),
                    ended: false,
                }),
                arrived: Condvar::new(),
            });
            let mine = listener.clone();
            std::thread::spawn(move || loop {
                let report = next();
                let mut heard = lock(&mine.heard);
                match report {
                    Ok(report) => {
                        if let Some((id, data)) = report.split_first() {
                            heard.reports.insert(*id, data.to_vec());
                            mine.arrived.notify_all();
                        }
                    }
                    Err(_) => heard.ended = true,
                }
                if heard.ended || heard.asked.elapsed() > linger {
                    heard.ended = true;
                    mine.arrived.notify_all();
                    return;
                }
            });
            listener
        }

        /// The controller's latest state, or `None` when the listener has ended.
        pub fn latest(
            &self,
            def: &LiveInputDef,
            patience: Duration,
        ) -> Option<Result<LiveInputs, String>> {
            let id = report_id(&self.fields, def);
            let mut heard = lock(&self.heard);
            if heard.ended {
                return None;
            }
            heard.asked = Instant::now();
            let (heard, _) = self
                .arrived
                .wait_timeout_while(heard, patience, |h| {
                    !h.ended && !h.reports.contains_key(&id)
                })
                .unwrap_or_else(PoisonError::into_inner);
            if heard.ended {
                return None;
            }
            Some(match heard.reports.get(&id) {
                Some(data) => Ok(decode(&self.fields, data, def)),
                None => Err("The controller isn't sending anything yet. Turn the wheel or press a pedal; if nothing happens, turn it off and on.".into()),
            })
        }
    }

    static LISTENERS: Mutex<Option<HashMap<String, Arc<Listener>>>> = Mutex::new(None);

    pub fn read(device: &PhysicalDevice, def: &LiveInputDef) -> Result<LiveInputs, String> {
        let path = &device
            .interfaces
            .iter()
            .find(|i| i.usage_page == GENERIC_DESKTOP && matches!(i.usage, 4 | 5))
            .ok_or("This device has no game controller input.")?
            .path;
        let known = lock(&LISTENERS).as_ref().and_then(|l| l.get(path).cloned());
        if let Some(state) = known.and_then(|l| l.latest(def, FIRST)) {
            return state;
        }
        let listener = {
            let mut listeners = lock(&LISTENERS);
            let listeners = listeners.get_or_insert_default();
            listeners.retain(|_, l| !lock(&l.heard).ended);
            // Another question may have started one meanwhile.
            match listeners.get(path) {
                Some(l) => l.clone(),
                None => {
                    let l = open(path)?;
                    listeners.insert(path.clone(), l.clone());
                    l
                }
            }
        };
        listener
            .latest(def, FIRST)
            .unwrap_or_else(|| Err("The controller stopped sending its state.".into()))
    }

    fn open(path: &str) -> Result<Arc<Listener>, String> {
        let path = std::ffi::CString::new(path).map_err(|e| e.to_string())?;
        let handle = crate::transport::open_path(&path)
            .map_err(|e| format!("Could not open the controller: {e}"))?;
        let mut descriptor = [0u8; 4096];
        let n = handle
            .get_report_descriptor(&mut descriptor)
            .map_err(|e| format!("Could not read the controller's layout: {e}"))?;
        let fields = parse_descriptor(&descriptor[..n]);
        let numbered = fields.iter().any(|f| f.report_id != 0);
        Ok(Listener::start(fields, LINGER, move || {
            let mut buf = [0u8; 1024];
            let n = handle
                .read_timeout(&mut buf, 100)
                .map_err(|e| e.to_string())?;
            let mut report = buf[..n].to_vec();
            // Without numbered reports the data comes without the leading 0.
            if n > 0 && !numbered {
                report.insert(0, 0);
            }
            Ok(report)
        }))
    }
}

/// What the page knows about a game controller: its input fields (from the browser's parsed
/// report descriptor) and the latest input report of each ID. Browsers can't ask a controller
/// for its state, so there is nothing until it first moves.
#[cfg(target_arch = "wasm32")]
#[derive(serde::Deserialize)]
struct Seen {
    fields: Vec<Field>,
    reports: Vec<(u8, Vec<u8>)>,
}

/// Reads the controller's latest state, in the browser.
#[cfg(target_arch = "wasm32")]
pub fn read(device: &PhysicalDevice, def: &LiveInputDef) -> Result<LiveInputs, String> {
    let interface = device
        .interfaces
        .iter()
        .find(|i| i.usage_page == GENERIC_DESKTOP && matches!(i.usage, 4 | 5))
        .ok_or("This device has no game controller input.")?;
    let path = interface.path.as_bytes();
    // SAFETY: the buffers are valid for their lengths for the duration of the call.
    let json = crate::web::fetch(|out, cap| unsafe {
        crate::web::hid_live(path.as_ptr(), path.len(), out, cap)
    })
    .ok_or_else(|| format!("Could not open the controller: {}", crate::web::error()))?;
    let seen: Seen = serde_json::from_slice(&json).map_err(|e| e.to_string())?;
    let report_id = report_id(&seen.fields, def);
    let data = seen
        .reports
        .iter()
        .find(|(id, _)| *id == report_id)
        .map(|(_, data)| data)
        .ok_or("Turn the wheel or press a pedal: the browser sees the controller once it moves.")?;
    Ok(decode(&seen.fields, data, def))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::PedalDef;

    /// The G29's joystick report descriptor, read from the owner's wheel.
    const G29: &[u8] = &[
        0x05, 0x01, 0x09, 0x04, 0xa1, 0x01, 0x09, 0x39, 0x15, 0x00, 0x25, 0x07, 0x35, 0x00, 0x46,
        0x3b, 0x01, 0x65, 0x14, 0x75, 0x04, 0x95, 0x01, 0x81, 0x42, 0x05, 0x09, 0x19, 0x01, 0x29,
        0x19, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x19, 0x45, 0x00, 0x65, 0x00, 0x81, 0x02,
        0x75, 0x03, 0x95, 0x01, 0x81, 0x03, 0x05, 0x01, 0x09, 0x30, 0x15, 0x00, 0x27, 0xff, 0xff,
        0x00, 0x00, 0x35, 0x00, 0x47, 0xff, 0xff, 0x00, 0x00, 0x75, 0x10, 0x95, 0x01, 0x81, 0x02,
        0x09, 0x32, 0x09, 0x35, 0x09, 0x31, 0x15, 0x00, 0x26, 0xff, 0x00, 0x35, 0x00, 0x46, 0xff,
        0x00, 0x75, 0x08, 0x95, 0x03, 0x81, 0x02, 0x06, 0x00, 0xff, 0x09, 0x01, 0x15, 0x00, 0x26,
        0xff, 0x00, 0x75, 0x08, 0x95, 0x02, 0x81, 0x02, 0x09, 0x01, 0x15, 0x00, 0x26, 0xff, 0x00,
        0x75, 0x08, 0x95, 0x01, 0x81, 0x02, 0x09, 0x02, 0x15, 0x00, 0x26, 0xff, 0x00, 0x75, 0x08,
        0x95, 0x10, 0x91, 0x02, 0xc0,
    ];

    fn g29() -> LiveInputDef {
        let pedal = |name: &str, axis: &str| PedalDef {
            name: name.into(),
            axis: axis.into(),
            inverted: true,
        };
        LiveInputDef {
            steering: Some("x".into()),
            pedals: vec![
                pedal("Gas", "z"),
                pedal("Brake", "rz"),
                pedal("Clutch", "y"),
            ],
            streamed: false,
        }
    }

    /// The start of a real MOZA R5's report descriptor: its joystick report, up to where the
    /// force feedback part begins. This and the reports below were recorded on Windows by the
    /// OpenRacing project (EffortlessMetrics/OpenRacing, MIT or Apache-2.0).
    const R5: &[u8] = &[
        0x05, 0x01, 0x09, 0x04, 0xa1, 0x01, 0x85, 0x01, 0xa1, 0x00, 0x05, 0x01, 0x09, 0x30, 0x15,
        0x00, 0x27, 0xff, 0xff, 0x00, 0x00, 0x75, 0x10, 0x95, 0x01, 0x81, 0x02, 0x09, 0x31, 0x09,
        0x32, 0x09, 0x33, 0x09, 0x34, 0x09, 0x35, 0x09, 0x37, 0x09, 0x36, 0x16, 0x00, 0x80, 0x26,
        0xff, 0x7f, 0x75, 0x10, 0x95, 0x07, 0x81, 0x02, 0x05, 0x01, 0x09, 0x39, 0x15, 0x00, 0x25,
        0x07, 0x35, 0x00, 0x46, 0x3b, 0x01, 0x65, 0x14, 0x75, 0x04, 0x95, 0x01, 0x81, 0x42, 0x05,
        0x09, 0x19, 0x01, 0x29, 0x80, 0x15, 0x00, 0x25, 0x01, 0x95, 0x80, 0x75, 0x01, 0x81, 0x02,
        0x95, 0x01, 0x75, 0x04, 0x81, 0x03, 0x06, 0x00, 0xff, 0x09, 0x01, 0x16, 0x00, 0x80, 0x26,
        0xff, 0x7f, 0x75, 0x20, 0x95, 0x02, 0x81, 0x02, 0xc0,
    ];

    /// An R5's report, from its steering, Y, Z, Rx, Ry, Rz, dial and slider. The hat is centred
    /// and no button is held.
    fn r5_report(axes: [u16; 8]) -> Vec<u8> {
        let mut r = vec![1];
        r.extend(axes.iter().flat_map(|a| a.to_le_bytes()));
        r.push(8);
        r.resize(42, 0);
        r
    }

    /// At rest, as recorded: every axis but the steering sits at its lowest, give or take one.
    const R5_REST: [u16; 8] = [
        0x8487, 0x8001, 0x8000, 0x8001, 0x8001, 0x8000, 0x8001, 0x8000,
    ];

    fn moza(id: &str) -> LiveInputDef {
        crate::definitions::by_id(id).unwrap().live_input.unwrap()
    }

    fn pedals(live: &LiveInputs) -> Vec<(&str, f32)> {
        live.pedals
            .iter()
            .map(|p| (p.name.as_str(), (p.value * 100.0).round() / 100.0))
            .collect()
    }

    #[test]
    fn decodes_an_r5_at_rest() {
        let live = decode(
            &parse_descriptor(R5),
            &r5_report(R5_REST)[1..],
            &moza("moza-r5"),
        );
        let s = live.steering.unwrap();
        assert!(s > 0.03 && s < 0.04, "{s}");
        assert_eq!(
            pedals(&live),
            [("Clutch", 0.0), ("Brake", 0.0), ("Gas", 0.0)]
        );
        assert!(live.buttons.is_empty());
        assert_eq!((live.button_count, live.hat), (128, None));
    }

    #[test]
    fn decodes_an_r5s_pedals() {
        let fields = parse_descriptor(R5);
        // Gas (Z), brake (Rz) and clutch (slider), each fully down; then the gas halfway.
        for (at, value, expect) in [
            (2, 0x7fff, [0.0, 0.0, 1.0]),
            (5, 0x7fff, [0.0, 1.0, 0.0]),
            (7, 0x7fff, [1.0, 0.0, 0.0]),
            (2, 0x0000, [0.0, 0.0, 0.5]),
            (2, 0xc000, [0.0, 0.0, 0.25]),
        ] {
            let mut axes = R5_REST;
            axes[at] = value;
            let live = decode(&fields, &r5_report(axes)[1..], &moza("moza-r5"));
            let values: Vec<f32> = pedals(&live).iter().map(|p| p.1).collect();
            assert_eq!(values, expect);
        }
    }

    #[test]
    fn uses_the_report_that_carries_the_steering() {
        // A force feedback status report listed before the joystick's own.
        let mut fields = vec![Field {
            report_id: 2,
            page: BUTTON,
            usage: 200,
            bit: 0,
            size: 1,
            min: 0,
            max: 1,
        }];
        fields.extend(parse_descriptor(R5));
        let def = moza("moza-r5");
        assert_eq!(report_id(&fields, &def), 1);
        let live = decode(&fields, &r5_report(R5_REST)[1..], &def);
        assert_eq!(
            live.button_count, 128,
            "the other report's fields are left out"
        );
        assert!(live.buttons.is_empty());
    }

    #[test]
    fn listens_to_a_controller_that_only_streams() {
        use std::time::Duration;
        let (send, receive) = std::sync::mpsc::channel::<Vec<u8>>();
        let listener =
            listening::Listener::start(parse_descriptor(R5), Duration::from_secs(20), move || {
                match receive.recv_timeout(Duration::from_millis(5)) {
                    Ok(r) => Ok(r),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(Vec::new()),
                    Err(_) => Err("unplugged".into()),
                }
            });
        let def = moza("moza-r5");
        let ask = |ms| listener.latest(&def, Duration::from_millis(ms));
        assert!(ask(10).unwrap().is_err(), "nothing sent yet");
        // Another report's data is never taken for the steering.
        send.send(vec![2, 1, 0]).unwrap();
        let mut axes = R5_REST;
        axes[0] = 0xffff;
        send.send(r5_report(axes)).unwrap();
        assert_eq!(ask(10_000).unwrap().unwrap().steering, Some(1.0));
        assert_eq!(
            ask(0).unwrap().unwrap().steering,
            Some(1.0),
            "kept while nothing new comes"
        );
        drop(send);
        let gone = (0..2000).any(|_| {
            std::thread::sleep(Duration::from_millis(5));
            ask(0).is_none()
        });
        assert!(gone, "ends when the controller goes");
    }

    #[test]
    fn stops_listening_when_nobody_asks() {
        use std::time::Duration;
        let (ended, end) = std::sync::mpsc::channel::<()>();
        let _listener =
            listening::Listener::start(Vec::new(), Duration::from_millis(20), move || {
                let _held = &ended;
                std::thread::sleep(Duration::from_millis(1));
                Ok(Vec::new())
            });
        // The thread drops its end of the channel, and with it the controller, when it stops.
        assert_eq!(
            end.recv_timeout(Duration::from_secs(20)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn finds_the_g29s_wheel_pedals_buttons_and_hat() {
        let fields = parse_descriptor(G29);
        let find = |page, usage| {
            fields
                .iter()
                .find(|f| f.page == page && f.usage == usage)
                .copied()
                .unwrap()
        };
        assert_eq!(find(1, 0x39).bit, 0, "hat");
        assert_eq!(find(9, 1).bit, 4, "button 1");
        assert_eq!(find(9, 25).bit, 28, "button 25");
        let x = find(1, 0x30);
        assert_eq!((x.bit, x.size, x.max), (32, 16, 65535));
        assert_eq!(find(1, 0x32).bit, 48, "Z");
        assert_eq!(find(1, 0x35).bit, 56, "Rz");
        assert_eq!(find(1, 0x31).bit, 64, "Y");
    }

    #[test]
    fn decodes_the_g29_at_rest() {
        // A real report: wheel a touch right of centre, every pedal up, nothing pressed.
        let data = [
            0x08, 0x00, 0x00, 0x00, 0x72, 0x80, 0xff, 0xff, 0xff, 0x80, 0x80, 0x94,
        ];
        let live = decode(&parse_descriptor(G29), &data, &g29());
        let s = live.steering.unwrap();
        assert!(s > 0.0 && s < 0.01, "{s}");
        assert!(live.pedals.iter().all(|p| p.value == 0.0));
        assert_eq!(live.pedals[0].name, "Gas");
        assert!(live.buttons.is_empty());
        assert_eq!(live.button_count, 25);
        assert_eq!(live.hat, None, "8 means centred");
    }

    #[test]
    fn decodes_pedals_pressed_and_buttons_held() {
        // Wheel hard left, gas fully down, brake half, buttons 1 and 3, hat up.
        let data = [
            0x50, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0xff, 0x80, 0x80, 0x94,
        ];
        let live = decode(&parse_descriptor(G29), &data, &g29());
        assert_eq!(live.steering, Some(-1.0));
        assert_eq!(live.pedals[0].value, 1.0);
        assert!((live.pedals[1].value - 0.5).abs() < 0.01);
        assert_eq!(live.buttons, vec![1, 3]);
        assert_eq!(live.hat, Some(0));
    }
}
