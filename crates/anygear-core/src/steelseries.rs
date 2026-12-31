//! The small OLED screen on SteelSeries Apex keyboards: 128 by 40 dots, each on or off.
//!
//! One picture is one feature report without a report ID, on the vendor collection of interface
//! 1: `61`, 640 bytes of dots, `00`. Only how the dots are packed differs:
//!
//! - Apex 5, 7 and Pro (`Rows`): row by row, 16 bytes a row, the leftmost dot in the high bit.
//! - Apex Pro Gen 3 (`Pages`): five bands of eight rows, one byte per column, the top dot in the
//!   low bit, as the SSD1306 screen chip keeps them.
//!
//! The keyboard doesn't answer and can't say what it shows. The command only draws: nothing here
//! saves to the keyboard's memory, and there are no other commands on purpose.
//!
//! Sources, facts only: edbgon/steelseries-oled and kevincardwell/apex-oled (MIT, a real Apex 7),
//! milescoviello/apex-oled (MIT; a real Apex Pro Gen 3, 1038:1640) and not-jan/apex-tux
//! (Unlicense). Nobody has tried AnyGear with one yet.

use std::io;

use serde::Deserialize;

use crate::device::DeviceInterface;
use crate::transport::Transport;

pub const WIDTH: u16 = 128;
pub const HEIGHT: u16 = 40;
/// A picture's size in bytes, eight dots each.
pub const BYTES: usize = WIDTH as usize / 8 * HEIGHT as usize;

const DRAW: u8 = 0x61;

/// How a keyboard wants the dots packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Packing {
    Rows,
    Pages,
}

/// The vendor collection the screen is on. Browsers don't number interfaces (-1), so there only
/// the usage page tells.
pub fn collection(interfaces: &[DeviceInterface]) -> Option<&DeviceInterface> {
    interfaces.iter().find(|i| {
        (i.interface_number == 1 && i.usage_page >= 0xff00)
            || (i.interface_number < 0 && i.usage_page == 0xffc0)
    })
}

/// Turns rows of dots (leftmost in the high bit) into the screen chip's bands of columns.
fn pages(rows: &[u8]) -> Vec<u8> {
    let (width, stride) = (usize::from(WIDTH), usize::from(WIDTH) / 8);
    let mut out = vec![0u8; BYTES];
    for y in 0..usize::from(HEIGHT) {
        for x in 0..width {
            if rows[y * stride + x / 8] & (0x80 >> (x % 8)) != 0 {
                out[y / 8 * width + x] |= 1 << (y % 8);
            }
        }
    }
    out
}

/// Shows a picture: 640 bytes, row by row, the leftmost dot in the high bit, 1 for lit.
pub fn draw<T: Transport>(t: &T, packing: Packing, picture: &[u8]) -> io::Result<()> {
    if picture.len() != BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the picture isn't the screen's size",
        ));
    }
    // The empty report ID, the command, the dots and the byte the report ends with.
    let mut report = Vec::with_capacity(BYTES + 3);
    report.extend([0, DRAW]);
    match packing {
        Packing::Rows => report.extend_from_slice(picture),
        Packing::Pages => report.extend(pages(picture)),
    }
    report.push(0);
    t.send_feature(&report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    fn dot(x: usize, y: usize) -> Vec<u8> {
        let mut p = vec![0u8; BYTES];
        p[y * 16 + x / 8] = 0x80 >> (x % 8);
        p
    }

    /// The report with a single byte of dots set.
    fn report(at: usize, byte: u8) -> Vec<u8> {
        let mut r = vec![0u8; 643];
        r[1] = 0x61;
        r[2 + at] = byte;
        r
    }

    fn sends(packing: Packing, picture: Vec<u8>, expected: Vec<u8>) {
        let t = MockTransport::new(vec![(expected, vec![])]);
        draw(&t, packing, &picture).unwrap();
    }

    #[test]
    fn rows_go_out_as_they_are() {
        sends(Packing::Rows, dot(0, 0), report(0, 0x80));
        sends(Packing::Rows, dot(127, 39), report(639, 0x01));
        sends(Packing::Rows, dot(9, 1), report(17, 0x40));
    }

    #[test]
    fn pages_put_eight_rows_in_a_column_byte() {
        sends(Packing::Pages, dot(0, 0), report(0, 0x01));
        sends(Packing::Pages, dot(127, 39), report(639, 0x80));
        sends(Packing::Pages, dot(9, 1), report(9, 0x02));
        sends(Packing::Pages, dot(3, 8), report(131, 0x01));
    }

    #[test]
    fn a_picture_of_another_size_is_never_sent() {
        let t = MockTransport::new(vec![]);
        assert!(draw(&t, Packing::Rows, &[0; 639]).is_err());
        assert!(draw(&t, Packing::Pages, &[0; 641]).is_err());
    }

    #[test]
    fn finds_the_screen_among_the_keyboards_interfaces() {
        let i = |number, page| DeviceInterface {
            usage_page: page,
            usage: 1,
            interface_number: number,
            path: format!("{number}-{page:x}"),
        };
        let desk = [i(0, 0x01), i(1, 0xffc0), i(2, 0xff00)];
        assert_eq!(collection(&desk).unwrap().path, "1-ffc0");
        let browser = [i(-1, 0xff00), i(-1, 0xffc0)];
        assert_eq!(collection(&browser).unwrap().path, "-1-ffc0");
        assert!(collection(&[i(0, 0x01), i(1, 0x0c)]).is_none());
    }
}
