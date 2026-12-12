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
/// Most steps one run may have; the app asks for fewer.
pub const MAX_STEPS: usize = 200;

/// One measured force level.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The force pushed with, from -1 to 1 (the sign is the direction).
    pub level: f32,
    /// How far the wheel turned during the push, in degrees (never negative).
    pub moved: f32,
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
}

/// The force levels of a run of `count` steps, weakest first, alternating direction so the
/// wheel wears evenly and doesn't drift to one side.
pub fn levels(count: usize) -> Vec<f32> {
    let count = count.clamp(2, MAX_STEPS);
    (1..=count)
        .map(|i| {
            let level = i as f32 / count as f32;
            if i % 2 == 0 {
                -level
            } else {
                level
            }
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
    let pushed: Result<f32, String> = (|| {
        io.spring(0)?;
        let start = io.position()?;
        io.force(level)?;
        io.wait(HOLD);
        let end = io.position()?;
        Ok((end - start).abs())
    })();
    // Stop first, whatever happened; then the spring takes the wheel back.
    let stopped = io.force(0.0);
    let sprung = io.spring(RETURN_SPRING);
    let moved = pushed?;
    stopped?;
    sprung?;
    Ok(Step { level, moved })
}

/// Turns a run into the correction. Each step's direction is ignored (the response is taken as
/// the same both ways); repeated levels are averaged.
pub fn lut(steps: &[Step]) -> Result<Lut, String> {
    let mut by_level: Vec<(f32, f32, u32)> = Vec::new();
    for s in steps {
        if !s.level.is_finite() || !s.moved.is_finite() || s.moved < 0.0 {
            return Err("A measurement wasn't a number AnyGear can use.".into());
        }
        let level = s.level.abs().min(1.0);
        if level == 0.0 {
            continue;
        }
        match by_level
            .iter_mut()
            .find(|(l, _, _)| (*l - level).abs() < 1e-4)
        {
            Some(entry) => {
                entry.1 += s.moved;
                entry.2 += 1;
            }
            None => by_level.push((level, s.moved, 1)),
        }
    }
    if by_level.len() < 5 {
        return Err("Too few measurements to make a curve: run the test to the end.".into());
    }
    by_level.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut curve: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    curve.extend(by_level.iter().map(|(l, m, n)| (*l, m / *n as f32)));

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
    })
}

/// A simulated gear wheel: nothing below `dead_zone`, then a response that grows unevenly.
/// Used by the tests here and by the service's tests.
#[cfg(test)]
pub(crate) mod sim {
    use super::*;

    pub struct SimWheel {
        pub dead_zone: f32,
        pub exponent: f32,
        /// Degrees turned per second at full force.
        pub speed: f32,
        pub position: f32,
        pub force: f32,
        pub spring: u8,
        pub log: Vec<String>,
    }

    impl SimWheel {
        pub fn new() -> Self {
            Self {
                dead_zone: 0.12,
                exponent: 1.6,
                speed: 600.0,
                position: 3.0,
                force: 0.0,
                spring: 0,
                log: Vec::new(),
            }
        }

        /// How far it turns per second at a force.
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
        fn wait(&mut self, duration: Duration) {
            let secs = duration.as_secs_f32();
            if self.force != 0.0 {
                self.position += self.force.signum() * self.response(self.force) * secs;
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

    #[test]
    fn levels_rise_and_alternate() {
        let l = levels(4);
        assert_eq!(l, vec![0.25, -0.5, 0.75, -1.0]);
        assert_eq!(levels(1000).len(), MAX_STEPS);
    }

    #[test]
    fn a_step_centres_lets_go_pushes_and_always_stops() {
        let mut w = SimWheel::new();
        let step = measure_step(&mut w, 0.6).unwrap();
        assert_eq!(
            w.log,
            [
                "spring 60",
                "wait 650",
                "spring 0",
                "force 0.6",
                "wait 150",
                "force 0",
                "spring 60"
            ]
        );
        let expected = w.response(0.6) * 0.15;
        assert!((step.moved - expected).abs() < 1e-3, "{step:?}");
        assert_eq!(w.force, 0.0, "left without force");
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
                if self.1 == 2 {
                    Err("gone".into())
                } else {
                    self.0.position()
                }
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
    fn the_lut_makes_a_simulated_gear_wheel_linear() {
        let mut w = SimWheel::new();
        let steps: Vec<Step> = levels(50)
            .into_iter()
            .map(|l| measure_step(&mut w, l).unwrap())
            .collect();
        let lut = lut(&steps).unwrap();
        assert_eq!(lut.points.len(), 101);
        assert_eq!(lut.points[0], (0.0, 0.0));
        // The last force that moved it less than 1% of the most: at or just past the real 0.12.
        assert!((0.12..=0.18).contains(&lut.dead_zone), "{}", lut.dead_zone);
        // The first force past nothing jumps over the dead zone.
        assert!(lut.points[1].1 > 0.11, "{:?}", lut.points[1]);
        assert!((lut.points[100].1 - 1.0).abs() < 1e-6);
        // Through the correction, the wheel's response is in proportion to what was asked.
        let full = w.response(1.0);
        for (want, send) in &lut.points[5..] {
            let got = w.response(*send) / full;
            assert!((got - want).abs() < 0.04, "asked {want}, got {got}");
        }
        // Without it, the middle is far off.
        assert!(w.response(0.5) / full < 0.35);
        // Sent forces never go down as the asked force goes up.
        assert!(lut.points.windows(2).all(|p| p[1].1 >= p[0].1));
    }

    #[test]
    fn the_file_is_requested_bar_sent_per_line() {
        let steps: Vec<Step> = (1..=10)
            .map(|i| Step {
                level: i as f32 / 10.0,
                moved: i as f32 * 10.0,
            })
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
    fn noise_and_repeats_are_tolerated() {
        let mut steps = Vec::new();
        for i in 1..=20 {
            let l = i as f32 / 20.0;
            let jitter = if i % 3 == 0 { -4.0 } else { 2.0 };
            steps.push(Step {
                level: l,
                moved: (l * 100.0 + jitter).max(0.0),
            });
            steps.push(Step {
                level: -l,
                moved: l * 100.0,
            });
        }
        let lut = lut(&steps).unwrap();
        assert!(lut.points.windows(2).all(|p| p[1].1 >= p[0].1));
        assert!(lut.response.windows(2).all(|p| p[1].1 >= p[0].1));
    }

    #[test]
    fn refuses_runs_it_cant_use() {
        let few = [Step {
            level: 1.0,
            moved: 10.0,
        }];
        assert!(lut(&few).is_err());
        let still: Vec<Step> = (1..=10)
            .map(|i| Step {
                level: i as f32 / 10.0,
                moved: 0.0,
            })
            .collect();
        assert!(lut(&still).unwrap_err().contains("didn't move"));
        let nan = vec![
            Step {
                level: f32::NAN,
                moved: 1.0
            };
            10
        ];
        assert!(lut(&nan).is_err());
    }
}
