//! Movement of the camera: from one view to another the way an eye would go, and a clock that drives it.

use leptos::prelude::*;

use crate::canvas::View;

/// How far a flight draws back on its way. At 1.4 people find it most natural (van Wijk and Nuij, 2003);
/// a little less stays closer to the paper.
const CURVE: f64 = 1.25;
/// The longest step of one frame, in seconds. After a hitch the movement goes on from where it was.
const STEP: f64 = 0.04;

/// What is in the middle of the frame, and how much of the content fits across it.
#[derive(Debug, Clone, Copy)]
struct Eye {
    x: f64,
    y: f64,
    span: f64,
}

impl Eye {
    fn of(view: View, (width, height): (f64, f64)) -> Self {
        Self {
            x: (width / 2.0 - view.x) / view.scale,
            y: (height / 2.0 - view.y) / view.scale,
            span: width / view.scale,
        }
    }

    fn view(self, (width, height): (f64, f64)) -> View {
        let scale = width / self.span;
        View {
            x: self.x.mul_add(-scale, width / 2.0),
            y: self.y.mul_add(-scale, height / 2.0),
            scale,
        }
    }
}

/// The smoothest way between two views: it draws back over long distances, and zooms evenly to the eye.
#[derive(Debug, Clone, Copy)]
pub struct Flight {
    frame: (f64, f64),
    from: Eye,
    to: Eye,
    distance: f64,
    /// Where on the curve the flight begins, and how long it is.
    start: f64,
    length: f64,
}

impl Flight {
    pub fn new(from: View, to: View, frame: (f64, f64)) -> Self {
        let (from, to) = (Eye::of(from, frame), Eye::of(to, frame));
        let distance = (to.x - from.x).hypot(to.y - from.y);
        let (start, length) = if distance < from.span.min(to.span) * 1e-3 {
            (0.0, (to.span / from.span).ln() / CURVE)
        } else {
            let square = CURVE * CURVE;
            let reach = square * square * distance * distance;
            let spans = to.span * to.span - from.span * from.span;
            let bend = |span: f64, reach: f64| {
                let b = (spans + reach) / (2.0 * span * square * distance);
                -b.asinh()
            };
            let start = bend(from.span, reach);
            (start, (bend(to.span, -reach) - start) / CURVE)
        };
        Self {
            frame,
            from,
            to,
            distance,
            start,
            length,
        }
    }

    /// How far the way feels, which is what its duration should follow.
    pub const fn length(&self) -> f64 {
        self.length.abs()
    }

    /// The view after this part of the way, from 0 to 1.
    pub fn at(&self, part: f64) -> View {
        let Self {
            from, to, distance, ..
        } = *self;
        let along = part * self.length;
        let eye = if distance < from.span.min(to.span) * 1e-3 {
            Eye {
                x: from.x + (to.x - from.x) * part,
                y: from.y + (to.y - from.y) * part,
                span: from.span * (CURVE * along).exp(),
            }
        } else {
            let (start, now) = (self.start, CURVE.mul_add(along, self.start));
            let gone = from.span / (CURVE * CURVE * distance)
                * start.cosh().mul_add(now.tanh(), -start.sinh());
            Eye {
                x: from.x + (to.x - from.x) * gone,
                y: from.y + (to.y - from.y) * gone,
                span: from.span * start.cosh() / now.cosh(),
            }
        };
        eye.view(self.frame)
    }
}

/// Starts and ends gently.
pub fn ease(t: f64) -> f64 {
    t * t * t * t.mul_add(t.mul_add(6.0, -15.0), 10.0)
}

/// Whether a movement goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    On,
    /// Straight to its end.
    Skip,
    /// It is not wanted any more, and nothing else happens.
    Stop,
}

/// Shows a movement frame by frame, each with the part of `seconds` that has passed, then does `after`.
pub fn play(
    seconds: f64,
    pace: impl Fn() -> Pace + 'static,
    frame: impl Fn(f64) + 'static,
    after: impl FnOnce() + 'static,
) {
    next(None, 0.0, seconds, pace, frame, after);
}

fn next(
    before: Option<f64>,
    passed: f64,
    seconds: f64,
    pace: impl Fn() -> Pace + 'static,
    frame: impl Fn(f64) + 'static,
    after: impl FnOnce() + 'static,
) {
    request_animation_frame(move || {
        let now = js_sys::Date::now() / 1000.0;
        let step = before.map_or(0.0, |before| (now - before).clamp(0.0, STEP));
        let passed = match pace() {
            Pace::On => passed + step,
            Pace::Skip => seconds,
            Pace::Stop => return,
        };
        if passed < seconds {
            frame(passed / seconds);
            next(Some(now), passed, seconds, pace, frame, after);
        } else {
            frame(1.0);
            after();
        }
    });
}

/// Whether somebody asked their computer for less movement.
pub fn is_still() -> bool {
    let query = window().match_media("(prefers-reduced-motion: reduce)");
    query.ok().flatten().is_some_and(|query| query.matches())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: (f64, f64) = (1200.0, 800.0);

    fn close(a: View, b: View) -> bool {
        (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01 && (a.scale - b.scale).abs() < 1e-6
    }

    #[test]
    fn a_flight_begins_and_ends_where_it_should() {
        let view = |x, y, scale| View { x, y, scale };
        let views = [
            view(0.0, 0.0, 1.0),
            view(-3000.0, 240.0, 1.0),
            view(500.0, 300.0, 0.04),
            view(-900.0, -2100.0, 2.4),
            // The same middle, only nearer.
            view(-600.0, -400.0, 2.0),
        ];
        for from in views {
            for to in views {
                let flight = Flight::new(from, to, FRAME);
                assert!(close(flight.at(0.0), from), "{from:?} {to:?}");
                assert!(close(flight.at(1.0), to), "{from:?} {to:?}");
                assert!(flight.at(0.5).scale.is_finite() && flight.length().is_finite());
            }
        }
    }

    #[test]
    fn a_long_flight_draws_back_on_its_way() {
        let (from, to) = (
            View {
                x: 0.0,
                y: 0.0,
                scale: 1.0,
            },
            View {
                x: -9000.0,
                y: 0.0,
                scale: 1.0,
            },
        );
        let middle = Flight::new(from, to, FRAME).at(0.5);
        assert!(middle.scale < 0.5);
    }

    #[test]
    fn easing_is_gentle_at_both_ends() {
        assert!(ease(0.0).abs() < 1e-9 && (ease(1.0) - 1.0).abs() < 1e-9);
        assert!(ease(0.05) < 0.01 && ease(0.95) > 0.99);
    }
}
