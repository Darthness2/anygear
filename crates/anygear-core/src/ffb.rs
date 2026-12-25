//! Measuring a wheel's force feedback response and turning it into a correction file (a LUT)
//! that racing games load, so that the force a game asks for is the force the driver feels.
//!
//! Gear and belt wheels such as the G29 barely move at low forces (friction eats them) and
//! don't grow evenly above that. The measurement follows the classic "step log" test: for each
//! force level the wheel starts still at the centre, is pushed with that constant force for a
//! fixed short time, and how far it turned is recorded. A stronger push turns it further; the
//! curve of distance against force is the wheel's response. The LUT is that curve inverted: for
//! each force the game wants, the force to send so that the response comes out in proportion.
//!
//! The file is the one Assetto Corsa's `ff_post_process.ini` names under `[LUT] CURVE=` (with
//! `TYPE=LUT`, `ENABLED=1`): one `requested|sent` pair per line, both from 0 to 1. Custom Shaders
//! Patch writes the same format from a WheelCheck log (`curveToLUT` in its ControllerTweaks app,
//! checked 2026-12-12), and BeamNG.drive loads such a file as a response correction curve.
//!
//! Pure apart from [`measure_step`], which drives a [`WheelIo`], so the whole run is tested
//! against a simulated wheel.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// How long each step pushes the wheel. Long enough that the weakest force that moves it moves
/// it measurably, short enough that the strongest doesn't reach the end of a 900° range.
pub const HOLD: Duration = Duration::from_millis(150);
/// How long the centring spring gets to bring the wheel back to the middle and settle.
pub const SETTLE: Duration = Duration::from_millis(650);
/// The spring strength used to bring the wheel back between steps, in percent.
pub const RETURN_SPRING: u8 = 60;
/// Most force levels one run may have.
pub const MAX_STEPS: usize = 200;
/// Within this much of either end of the range, a push counts as having hit the end (so it
/// turned less than it would have).
pub const END_MARGIN: f32 = 0.08;
/// After letting go, the wheel counts as still once two readings this far apart in time differ
/// by less than [`STILL_DEGREES`].
pub const STILL_EVERY: Duration = Duration::from_millis(25);
pub const STILL_DEGREES: f32 = 0.3;

/// One measured force level.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The force pushed with, from -1 to 1 (the sign is the direction).
    pub level: f32,
    /// How far the wheel turned during the push, in degrees (never negative).
    pub moved: f32,
    /// The push reached the end of the range, so `moved` is less than the wheel would have
    /// turned.
    #[serde(default)]
    pub clipped: bool,
}

/// What [`lut`] makes of a run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lut {
    /// The measured response, cleaned up: (force from 0 to 1, response from 0 to 1).
    pub response: Vec<(f32, f32)>,
    /// The correction: (force the game asks for, force to send), both from 0 to 1.
    pub points: Vec<(f32, f32)>,
    /// The weakest force that moved the wheel, from 0 to 1.
    pub dead_zone: f32,
    /// The file to save: one `requested|sent` line per point.
    pub text: String,
    /// Some pushes reached the end of the range: the strongest forces read low.
    pub clipped: bool,
    /// The measurements disagree more than a still wheel's would (a hand on the wheel, the desk
    /// moving): worth measuring again.
    pub noisy: bool,
}

/// The force levels of a run over `count` strengths, weakest first, each measured once each
/// way: a wheel that is stiffer one way is averaged out, and it never drifts to one side.
/// (Alternating directions instead, one push per strength, read up to 6% off on a wheel 10%
/// stiffer one way.)
pub fn levels(count: usize) -> Vec<f32> {
    let count = count.clamp(2, MAX_STEPS);
    (1..=count)
        .flat_map(|i| {
            let level = i as f32 / count as f32;
            [level, -level]
        })
        .collect()
}

/// What measuring needs from a wheel. The real one sends reports to the wheel and reads its
/// steering; tests use a simulated wheel.
pub trait WheelIo {
    /// Pushes with a constant force from -1 to 1 (0 stops it).
    fn force(&mut self, level: f32) -> Result<(), String>;
    /// Sets the centring spring, in percent (0 turns it off).
    fn spring(&mut self, percent: u8) -> Result<(), String>;
    /// Where the wheel is now, in degrees from the centre.
    fn position(&mut self) -> Result<f32, String>;
    /// How far the wheel can turn from the centre to either end, in degrees.
    fn limit(&self) -> f32;
    /// Waits.
    fn wait(&mut self, duration: Duration);
}

/// Measures one force level: centre the wheel with the spring, let go, push for [`HOLD`], see
/// how far it went. The force is always stopped and the spring put back on before returning,
/// also when something fails part way, so the wheel is never left pushing.
pub fn measure_step(io: &mut impl WheelIo, level: f32) -> Result<Step, String> {
    let level = level.clamp(-1.0, 1.0);
    io.spring(RETURN_SPRING)?;
    io.wait(SETTLE);
    let pushed: Result<(f32, bool), String> = (|| {
        io.spring(0)?;
        // Letting go of the spring can leave the wheel swinging a little: start from still.
        let mut start = io.position()?;
        for _ in 0..12 {
            io.wait(STILL_EVERY);
            let now = io.position()?;
            let still = (now - start).abs() < STILL_DEGREES;
            start = now;
            if still {
                break;
            }
        }
        io.force(level)?;
        io.wait(HOLD);
        let end = io.position()?;
        let clipped = end.abs() >= io.limit() * (1.0 - END_MARGIN);
        Ok(((end - start).abs(), clipped))
    })();
    // Stop first, whatever happened; then the spring takes the wheel back.
    let stopped = io.force(0.0);
    let sprung = io.spring(RETURN_SPRING);
    let (moved, clipped) = pushed?;
    stopped?;
    sprung?;
    Ok(Step {
        level,
        moved,
        clipped,
    })
}

/// How often to look whether a wheel told to reconnect has gone and come back.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Looks before deciding that the wheel isn't going to reconnect at all.
const LOOKS_TO_GO: u32 = 20;
/// Looks before giving up on a wheel that went.
const LOOKS_TO_RETURN: u32 = 100;

/// Watches a wheel that was told to reconnect: true once it has gone and come back, false if it
/// never went or didn't return in time.
pub fn reconnected(mut present: impl FnMut() -> bool, mut wait: impl FnMut(Duration)) -> bool {
    let mut until = |wanted: bool, looks: u32| {
        (0..looks).any(|_| {
            if present() == wanted {
                return true;
            }
            wait(LOOK_EVERY);
            false
        })
    };
    until(false, LOOKS_TO_GO) && until(true, LOOKS_TO_RETURN)
}

/// Turns a run into the correction. Each step's direction is ignored (the response is taken as
/// the same both ways); repeated levels are averaged.
pub fn lut(steps: &[Step]) -> Result<Lut, String> {
    // (strength, sum moved, count, least, most)
    let mut by_level: Vec<(f32, f32, u32, f32, f32)> = Vec::new();
    for s in steps {
        if !s.level.is_finite() || !s.moved.is_finite() || s.moved < 0.0 {
            return Err("A measurement wasn't a number AnyGear can use.".into());
        }
        let level = s.level.abs().min(1.0);
        if level == 0.0 {
            continue;
        }
        match by_level.iter_mut().find(|e| (e.0 - level).abs() < 1e-4) {
            Some(entry) => {
                entry.1 += s.moved;
                entry.2 += 1;
                entry.3 = entry.3.min(s.moved);
                entry.4 = entry.4.max(s.moved);
            }
            None => by_level.push((level, s.moved, 1, s.moved, s.moved)),
        }
    }
    if by_level.len() < 5 {
        return Err("Too few measurements to make a curve: run the test to the end.".into());
    }
    by_level.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut curve: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    curve.extend(by_level.iter().map(|e| (e.0, e.1 / e.2 as f32)));

    // Smooth out measuring noise (three-point average, ends kept), then make it only ever
    // rise: a stronger push can't really move the wheel less.
    let raw: Vec<f32> = curve.iter().map(|c| c.1).collect();
    for i in 1..curve.len() - 1 {
        curve[i].1 = (raw[i - 1] + raw[i] + raw[i + 1]) / 3.0;
    }
    let mut highest = 0.0f32;
    for c in curve.iter_mut() {
        highest = highest.max(c.1);
        c.1 = highest;
    }
    if highest <= 0.5 {
        return Err("The wheel didn't move during the test. Keep your hands off the wheel and check that nothing blocks it, then try again.".into());
    }
    // Noise: the same strength measured twice should agree, and a stronger push shouldn't move
    // the wheel clearly less than a weaker one did.
    let repeated: Vec<_> = by_level
        .iter()
        .filter(|e| e.2 >= 2 && e.1 / e.2 as f32 > highest * 0.05)
        .collect();
    let disagree = repeated
        .iter()
        .filter(|e| e.4 - e.3 > (0.2 * e.1 / e.2 as f32).max(0.04 * highest))
        .count();
    let mut most = 0.0f32;
    let mut drops = 0;
    for v in &raw {
        if most > highest * 0.05 && *v < most * 0.8 {
            drops += 1;
        }
        most = most.max(*v);
    }
    let noisy = (repeated.len() >= 5 && disagree * 4 > repeated.len()) || drops * 7 > raw.len();
    let clipped = steps.iter().any(|s| s.clipped);

    // Below a hundredth of the full response counts as not moving: that's the dead zone.
    for c in curve.iter_mut() {
        c.1 = if c.1 / highest < 0.01 {
            0.0
        } else {
            c.1 / highest
        };
    }
    curve[0].1 = 0.0;
    let dead_zone = curve.iter().rev().find(|c| c.1 == 0.0).map_or(0.0, |c| c.0);

    // Invert: for each force asked for, the weakest force whose response reaches it.
    let points: Vec<(f32, f32)> = (0..=100)
        .map(|i| {
            let want = i as f32 / 100.0;
            if i == 0 {
                return (0.0, 0.0);
            }
            let at = curve
                .iter()
                .position(|c| c.1 >= want - 1e-6)
                .unwrap_or(curve.len() - 1);
            let (l1, r1) = curve[at];
            let send = if at == 0 {
                l1
            } else {
                let (l0, r0) = curve[at - 1];
                if r1 - r0 <= 1e-6 {
                    l1
                } else {
                    l0 + (want - r0) / (r1 - r0) * (l1 - l0)
                }
            };
            (want, send.clamp(0.0, 1.0))
        })
        .collect();

    let text = points
        .iter()
        .map(|(x, y)| format!("{x:.3}|{y:.3}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    Ok(Lut {
        response: curve,
        points,
        dead_zone,
        text,
        clipped,
        noisy,
    })
}

/// A simulated gear wheel: nothing below `dead_zone`, then a response that grows unevenly, one
/// way a little stiffer than the other, with an end to its range.
#[cfg(test)]
pub(crate) mod sim {
    use super::*;

    pub struct SimWheel {
        pub dead_zone: f32,
        pub exponent: f32,
        /// Degrees turned per second at full force.
        pub speed: f32,
        /// Pushing to the left (negative) moves this much less.
        pub left_drag: f32,
        pub limit: f32,
        pub position: f32,
        pub force: f32,
        pub spring: u8,
        /// Extra movement added to each push, cycling through these (a hand on the wheel).
        pub jitter: Vec<f32>,
        pushes: usize,
        pub log: Vec<String>,
    }

    impl SimWheel {
        pub fn new() -> Self {
            Self {
                dead_zone: 0.12,
                exponent: 1.6,
                speed: 600.0,
                left_drag: 0.9,
                limit: 450.0,
                position: 3.0,
                force: 0.0,
                spring: 0,
                jitter: Vec::new(),
                pushes: 0,
                log: Vec::new(),
            }
        }

        /// How far it turns per second at a force, ignoring direction.
        pub fn response(&self, level: f32) -> f32 {
            let l = level.abs();
            if l <= self.dead_zone {
                return 0.0;
            }
            self.speed * ((l - self.dead_zone) / (1.0 - self.dead_zone)).powf(self.exponent)
        }
    }

    impl WheelIo for SimWheel {
        fn force(&mut self, level: f32) -> Result<(), String> {
            self.force = level;
            self.log.push(format!("force {level}"));
            Ok(())
        }
        fn spring(&mut self, percent: u8) -> Result<(), String> {
            self.spring = percent;
            self.log.push(format!("spring {percent}"));
            Ok(())
        }
        fn position(&mut self) -> Result<f32, String> {
            Ok(self.position)
        }
        fn limit(&self) -> f32 {
            self.limit
        }
        fn wait(&mut self, duration: Duration) {
            let secs = duration.as_secs_f32();
            if self.force != 0.0 {
                let drag = if self.force < 0.0 {
                    self.left_drag
                } else {
                    1.0
                };
                let extra = if self.jitter.is_empty() {
                    0.0
                } else {
                    self.jitter[self.pushes % self.jitter.len()]
                };
                self.pushes += 1;
                let moved = self.response(self.force) * drag * secs + extra;
                self.position = (self.position + self.force.signum() * moved.max(0.0))
                    .clamp(-self.limit, self.limit);
            } else if self.spring > 0 {
                self.position = 0.5; // back near the middle, never exactly
            }
            self.log.push(format!("wait {}", duration.as_millis()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sim::SimWheel;
    use super::*;

    fn run(w: &mut SimWheel, count: usize) -> Vec<Step> {
        levels(count)
            .into_iter()
            .map(|l| measure_step(w, l).unwrap())
            .collect()
    }

    #[test]
    fn levels_rise_and_go_both_ways() {
        assert_eq!(levels(2), vec![0.5, -0.5, 1.0, -1.0]);
        assert_eq!(levels(1000).len(), MAX_STEPS * 2);
    }

    #[test]
    fn a_step_centres_waits_for_still_pushes_and_always_stops() {
        let mut w = SimWheel::new();
        let step = measure_step(&mut w, 0.6).unwrap();
        assert_eq!(
            w.log,
            [
                "spring 60",
                "wait 650",
                "spring 0",
                "wait 25",
                "force 0.6",
                "wait 150",
                "force 0",
                "spring 60"
            ]
        );
        let expected = w.response(0.6) * 0.15;
        assert!((step.moved - expected).abs() < 1e-3, "{step:?}");
        assert!(!step.clipped);
        assert_eq!(w.force, 0.0, "left without force");
    }

    #[test]
    fn a_swinging_wheel_is_waited_for() {
        struct Swinging(SimWheel, Vec<f32>);
        impl WheelIo for Swinging {
            fn force(&mut self, l: f32) -> Result<(), String> {
                self.0.force(l)
            }
            fn spring(&mut self, p: u8) -> Result<(), String> {
                self.0.spring(p)
            }
            fn position(&mut self) -> Result<f32, String> {
                // Settling: 4, 2, 1, 1 degrees, then wherever the push takes it.
                Ok(if self.1.is_empty() {
                    self.0.position
                } else {
                    let p = self.1.remove(0);
                    self.0.position = p;
                    p
                })
            }
            fn limit(&self) -> f32 {
                self.0.limit
            }
            fn wait(&mut self, d: Duration) {
                if self.0.force != 0.0 || self.1.is_empty() {
                    self.0.wait(d)
                } else {
                    self.0.log.push(format!("wait {}", d.as_millis()));
                }
            }
        }
        let mut w = Swinging(SimWheel::new(), vec![4.0, 2.0, 1.0, 1.0]);
        let step = measure_step(&mut w, 1.0).unwrap();
        let waits = w.0.log.iter().filter(|l| *l == "wait 25").count();
        assert_eq!(waits, 3, "{:?}", w.0.log);
        assert!((step.moved - w.0.response(1.0) * 0.15).abs() < 1e-3);
    }

    #[test]
    fn a_failed_read_still_stops_the_force() {
        struct Broken(SimWheel, u32);
        impl WheelIo for Broken {
            fn force(&mut self, l: f32) -> Result<(), String> {
                self.0.force(l)
            }
            fn spring(&mut self, p: u8) -> Result<(), String> {
                self.0.spring(p)
            }
            fn position(&mut self) -> Result<f32, String> {
                self.1 += 1;
                if self.1 == 3 {
                    Err("gone".into())
                } else {
                    self.0.position()
                }
            }
            fn limit(&self) -> f32 {
                self.0.limit
            }
            fn wait(&mut self, d: Duration) {
                self.0.wait(d)
            }
        }
        let mut w = Broken(SimWheel::new(), 0);
        assert_eq!(measure_step(&mut w, 1.0), Err("gone".into()));
        assert_eq!(w.0.force, 0.0);
        assert_eq!(w.0.spring, RETURN_SPRING);
    }

    #[test]
    fn a_reconnect_counts_only_once_the_wheel_went_and_came_back() {
        // Whether the wheel is there at each look; the last answer repeats.
        let watch = |seen: &[bool]| {
            let mut i = 0;
            let mut waits = 0;
            let back = reconnected(
                || {
                    i += 1;
                    seen[(i - 1).min(seen.len() - 1)]
                },
                |_| waits += 1,
            );
            (back, waits)
        };
        assert_eq!(watch(&[true, true, false, false, true]), (true, 3));
        assert_eq!(watch(&[true]), (false, LOOKS_TO_GO), "it never went");
        assert_eq!(watch(&[false]), (false, LOOKS_TO_RETURN), "it stayed away");
    }

    fn check_linear(w: &SimWheel, lut: &Lut, tolerance: f32) {
        // Through the correction, the wheel's response (both ways averaged) is in proportion to
        // what was asked.
        let both = |l: f32| w.response(l) * (1.0 + w.left_drag) / 2.0;
        let full = both(1.0);
        for (want, send) in &lut.points[5..] {
            let got = both(*send) / full;
            assert!((got - want).abs() < tolerance, "asked {want}, got {got}");
        }
    }

    #[test]
    fn the_lut_makes_a_simulated_gear_wheel_linear() {
        let mut w = SimWheel::new();
        let lut = lut(&run(&mut w, 25)).unwrap();
        assert_eq!(lut.points.len(), 101);
        assert_eq!(lut.points[0], (0.0, 0.0));
        // The last force that moved it less than 1% of the most: at or just past the real 0.12.
        assert!((0.12..=0.18).contains(&lut.dead_zone), "{}", lut.dead_zone);
        // The first force past nothing jumps over the dead zone.
        assert!(lut.points[1].1 > 0.11, "{:?}", lut.points[1]);
        assert!((lut.points[100].1 - 1.0).abs() < 1e-6);
        check_linear(&w, &lut, 0.04);
        assert!(!lut.clipped && !lut.noisy);
        // Without it, the middle is far off.
        assert!(w.response(0.5) / w.response(1.0) < 0.35);
        assert!(lut.points.windows(2).all(|p| p[1].1 >= p[0].1));
    }

    #[test]
    fn more_strengths_are_closer() {
        let mut w = SimWheel::new();
        let lut = lut(&run(&mut w, 60)).unwrap();
        check_linear(&w, &lut, 0.025);
        assert!(!lut.clipped && !lut.noisy);
    }

    #[test]
    fn reaching_the_end_of_the_range_is_flagged() {
        let mut w = SimWheel::new();
        w.limit = 40.0; // a narrow range, as if it had been set to 80 degrees
        let steps = run(&mut w, 20);
        assert!(steps.last().unwrap().clipped);
        assert!(!steps[0].clipped);
        assert!(lut(&steps).unwrap().clipped);
    }

    #[test]
    fn a_hand_on_the_wheel_is_flagged_as_noisy() {
        let mut w = SimWheel::new();
        w.jitter = vec![0.0, 25.0, -20.0, 30.0, 0.0, -25.0];
        let lut = lut(&run(&mut w, 40)).unwrap();
        assert!(lut.noisy);
    }

    fn step(level: f32, moved: f32) -> Step {
        Step {
            level,
            moved,
            clipped: false,
        }
    }

    #[test]
    fn the_file_is_requested_bar_sent_per_line() {
        let steps: Vec<Step> = (1..=10)
            .map(|i| step(i as f32 / 10.0, i as f32 * 10.0))
            .collect();
        let lut = lut(&steps).unwrap();
        let lines: Vec<&str> = lut.text.lines().collect();
        assert_eq!(lines.len(), 101);
        assert_eq!(lines[0], "0.000|0.000");
        assert_eq!(lines[100], "1.000|1.000");
        // A wheel that is already linear gets a straight line.
        assert_eq!(lines[50], "0.500|0.500");
        assert_eq!(lut.dead_zone, 0.0);
    }

    #[test]
    fn small_noise_and_repeats_are_tolerated() {
        let mut steps = Vec::new();
        for i in 1..=20 {
            let l = i as f32 / 20.0;
            let jitter = if i % 3 == 0 { -1.0 } else { 0.5 };
            steps.push(step(l, (l * 100.0 + jitter).max(0.0)));
            steps.push(step(-l, l * 100.0));
        }
        let lut = lut(&steps).unwrap();
        assert!(!lut.noisy);
        assert!(lut.points.windows(2).all(|p| p[1].1 >= p[0].1));
        assert!(lut.response.windows(2).all(|p| p[1].1 >= p[0].1));
    }

    #[test]
    fn old_steps_without_clipped_still_read() {
        let s: Step = serde_json::from_str(r#"{"level":0.5,"moved":3}"#).unwrap();
        assert!(!s.clipped);
    }

    #[test]
    fn refuses_runs_it_cant_use() {
        assert!(lut(&[step(1.0, 10.0)]).is_err());
        let still: Vec<Step> = (1..=10).map(|i| step(i as f32 / 10.0, 0.0)).collect();
        assert!(lut(&still).unwrap_err().contains("didn't move"));
        let nan = vec![step(f32::NAN, 1.0); 10];
        assert!(lut(&nan).is_err());
    }
}
