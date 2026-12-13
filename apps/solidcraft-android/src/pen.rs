//! The pen, as the app's pen input (`solidcraft_ui_egui::input_sources`) reads it. winit 0.30 has
//! no pen events; the patched winit (`vendor/winit`, `platform::android::take_pen_samples`) keeps
//! each pen event aside, and here they become the frame's pointer events, as the web app's are.
//! With them Preferences › Pen & Touch sees the pen, its buttons get their jobs (Right-click by
//! default, or Delete, a view, any command), and a pen right-click opens the pen wheel.

use std::time::Instant;

use solidcraft_ui_egui::input_sources::{Phase, PointerEvent, PointerFrame, Sample, Source, Tilt};

/// One pen event as the patched winit reports it, in this module's own terms so it can be tested
/// off Android.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PenInput {
    pub phase: Phase,
    pub id: u64,
    pub eraser: bool,
    /// Physical pixels.
    pub x: f64,
    pub y: f64,
    pub pressure: f32,
    /// Radians from the screen's normal.
    pub tilt: f32,
    /// Radians the pen points round the normal: 0 up the screen, positive clockwise.
    pub orientation: f32,
    pub buttons: u16,
    pub button: Option<u8>,
    pub time: Instant,
}

/// Turns pen events into the frame's pointer events.
pub struct PenFeed {
    start: Instant,
}

impl Default for PenFeed {
    fn default() -> Self {
        Self { start: Instant::now() }
    }
}

impl PenFeed {
    /// The frame's pointer events for `inputs`, oldest first, in points.
    pub fn frame(&self, inputs: impl IntoIterator<Item = PenInput>, pixels_per_point: f32) -> PointerFrame {
        let mut frame = PointerFrame::default();
        if !(pixels_per_point.is_finite() && pixels_per_point > 0.0) {
            return frame;
        }
        for input in inputs {
            let source = if input.eraser { Source::Eraser } else { Source::Pen };
            if input.buttons & 1 != 0 || matches!(input.phase, Phase::Down | Phase::Up | Phase::Cancel) {
                // The pen's touches reach egui as touches with the same id: say they are the pen's.
                frame.note_touch_source(egui::TouchId::from(input.id), source);
            }
            let pos = egui::pos2(input.x as f32, input.y as f32) / pixels_per_point;
            let time = input.time.saturating_duration_since(self.start).as_secs_f64();
            // The same bits, so every id stays its own.
            let id = i64::from_ne_bytes(input.id.to_ne_bytes());
            let mut event = PointerEvent::new(source, id, input.phase, pos, time);
            event.buttons = input.buttons;
            event.button = input.button;
            event.sample = Sample { pressure: Some(input.pressure), tilt: tilt(input.tilt, input.orientation), ..event.sample };
            frame.push(event);
        }
        frame
    }
}

/// Android's tilt (from the normal) and orientation as the web's altitude and azimuth. A pen that
/// reports neither (both exactly 0) has no angle to give.
fn tilt(tilt: f32, orientation: f32) -> Tilt {
    if tilt == 0.0 && orientation == 0.0 {
        return Tilt::default();
    }
    let altitude = std::f32::consts::FRAC_PI_2 - tilt;
    // Up the screen is -y, which is -pi/2 from +x; orientation turns clockwise from there.
    let azimuth = orientation - std::f32::consts::FRAC_PI_2;
    Tilt { altitude: Some(altitude), azimuth: Some(azimuth), ..Tilt::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(phase: Phase, buttons: u16, button: Option<u8>) -> PenInput {
        PenInput {
            phase,
            id: 7,
            eraser: false,
            x: 200.0,
            y: 100.0,
            pressure: 0.5,
            tilt: 0.0,
            orientation: 0.0,
            buttons,
            button,
            time: Instant::now(),
        }
    }

    /// A tip's touch is the pen's, in points, with its buttons, and its touch is named the pen's.
    #[test]
    fn a_tip_touch_is_the_pens() {
        let feed = PenFeed::default();
        let f = feed.frame([input(Phase::Down, 1, Some(0)), input(Phase::Up, 0, Some(0))], 2.0);
        assert_eq!(f.events.len(), 2);
        assert!(f.events.iter().all(|e| e.source == Source::Pen && e.sample.pos == egui::pos2(100.0, 50.0)));
        assert_eq!((f.events[0].phase, f.events[0].buttons, f.events[0].button), (Phase::Down, 1, Some(0)));
        assert_eq!(f.touch_sources, vec![(egui::TouchId::from(7), Source::Pen)]);
    }

    /// The barrel button pressed while hovering is a move with bit 2 held: the pen's button jobs
    /// read it, and Preferences sees a barrel button.
    #[test]
    fn a_barrel_press_while_hovering() {
        let feed = PenFeed::default();
        let mut hover = input(Phase::Move, 0, None);
        hover.pressure = 0.0;
        let press = PenInput { buttons: 2, button: Some(2), ..hover };
        let f = feed.frame([hover, press], 1.0);
        assert_eq!(f.events.len(), 2);
        assert_eq!((f.events[1].buttons, f.events[1].button), (2, Some(2)));
        assert!(f.touch_sources.is_empty(), "no touch while hovering");
    }

    /// The eraser end is the eraser; an unusable scale or position is dropped.
    #[test]
    fn eraser_and_hostile_values() {
        let feed = PenFeed::default();
        let eraser = PenInput { eraser: true, ..input(Phase::Down, 1 | 32, Some(0)) };
        assert_eq!(feed.frame([eraser], 1.0).events[0].source, Source::Eraser);
        assert!(feed.frame([eraser], 0.0).events.is_empty());
        assert!(feed.frame([PenInput { x: f64::NAN, ..eraser }], 1.0).events.is_empty());
    }

    /// Android's tilt and orientation become the altitude and azimuth; none reported, none given.
    #[test]
    fn tilt_becomes_altitude_and_azimuth() {
        assert_eq!(tilt(0.0, 0.0), Tilt::default());
        let t = tilt(0.5, std::f32::consts::FRAC_PI_2);
        assert_eq!(t.altitude, Some(std::f32::consts::FRAC_PI_2 - 0.5));
        assert_eq!(t.azimuth, Some(0.0), "pointing right is +x");
    }
}
