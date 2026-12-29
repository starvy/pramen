//! Something large in a frame, which is dragged, pinched and zoomed: the tree, or a page of a register.

use leptos::{ev::MouseEvent, html, prelude::*};
use web_sys::{PointerEvent, WheelEvent};

/// Moving the pointer less than this is a click.
const CLICK_SLACK: f64 = 5.0;

/// Where the content lies in the frame: `on screen = content * scale + offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}

impl View {
    pub fn transform(self) -> String {
        let Self { x, y, scale } = self;
        format!("transform: translate({x:.2}px, {y:.2}px) scale({scale:.4})")
    }
}

/// The frame, what is seen of the content, and the fingers on it.
#[derive(Debug, Clone, Copy)]
pub struct Canvas {
    pub frame: NodeRef<html::Div>,
    pub view: RwSignal<View>,
    /// Smallest and largest scale.
    range: (f64, f64),
    /// Fingers or the mouse button that are down, with their last position.
    pointers: StoredValue<Vec<(i32, f64, f64)>>,
    travelled: StoredValue<f64>,
}

impl Canvas {
    pub fn new(range: (f64, f64)) -> Self {
        Self {
            frame: NodeRef::new(),
            view: RwSignal::new(View {
                x: 0.0,
                y: 0.0,
                scale: 1.0,
            }),
            range,
            pointers: StoredValue::new(Vec::new()),
            travelled: StoredValue::new(0.0),
        }
    }

    pub fn size(self) -> (f64, f64) {
        self.frame.get_untracked().map_or((1200.0, 800.0), |el| {
            (f64::from(el.client_width()), f64::from(el.client_height()))
        })
    }

    /// A point of the window as one of the frame.
    pub fn inside(self, x: impl Into<f64>, y: impl Into<f64>) -> (f64, f64) {
        self.frame.get_untracked().map_or((0.0, 0.0), |el| {
            let rect = el.get_bounding_client_rect();
            (x.into() - rect.left(), y.into() - rect.top())
        })
    }

    /// A point of the content as one of the window.
    pub fn outside(self, (x, y): (f64, f64)) -> (f64, f64) {
        let view = self.view.get_untracked();
        let corner = self.frame.get_untracked().map_or((0.0, 0.0), |el| {
            let rect = el.get_bounding_client_rect();
            (rect.left(), rect.top())
        });
        (
            x.mul_add(view.scale, view.x) + corner.0,
            y.mul_add(view.scale, view.y) + corner.1,
        )
    }

    /// Zooms so that what is at a point of the frame stays there.
    fn zoom_at(self, factor: f64, (x, y): (f64, f64)) {
        let (least, most) = self.range;
        self.view.update(|v| {
            let scale = (v.scale * factor).clamp(least, most);
            let ratio = scale / v.scale;
            v.x = x - (x - v.x) * ratio;
            v.y = y - (y - v.y) * ratio;
            v.scale = scale;
        });
    }

    pub fn zoom(self, factor: f64) {
        let (width, height) = self.size();
        self.zoom_at(factor, (width / 2.0, height / 2.0));
    }

    /// Arrows, plus and minus. Says whether the key was one of them.
    pub fn on_key(self, key: &str) -> bool {
        const STEP: f64 = 80.0;
        match key {
            "ArrowLeft" => self.view.update(|v| v.x += STEP),
            "ArrowRight" => self.view.update(|v| v.x -= STEP),
            "ArrowUp" => self.view.update(|v| v.y += STEP),
            "ArrowDown" => self.view.update(|v| v.y -= STEP),
            "+" | "=" => self.zoom(1.25),
            "-" => self.zoom(0.8),
            _ => return false,
        }
        true
    }

    pub fn on_down(self, e: &PointerEvent) {
        if e.button() != 0 {
            return;
        }
        let (x, y) = self.inside(e.client_x(), e.client_y());
        self.pointers
            .update_value(|p| p.push((e.pointer_id(), x, y)));
        if self.pointers.with_value(Vec::len) == 1 {
            self.travelled.set_value(0.0);
        }
    }

    pub fn on_move(self, e: &PointerEvent) {
        let (x, y) = self.inside(e.client_x(), e.client_y());
        let before = self.pointers.get_value();
        let Some(index) = before.iter().position(|p| p.0 == e.pointer_id()) else {
            return;
        };
        let (_, old_x, old_y) = before[index];
        self.pointers
            .update_value(|p| p[index] = (e.pointer_id(), x, y));
        self.travelled
            .update_value(|t| *t += (x - old_x).hypot(y - old_y));
        if self.travelled.get_value() > CLICK_SLACK
            && let Some(el) = self.frame.get_untracked()
        {
            // Only fails if the pointer is already gone.
            let _ = el.set_pointer_capture(e.pointer_id());
        }
        match before[..] {
            [_] => self.view.update(|v| {
                v.x += x - old_x;
                v.y += y - old_y;
            }),
            [first, second] => {
                let (_, fx, fy) = if index == 0 { second } else { first };
                let (was, is) = ((old_x - fx).hypot(old_y - fy), (x - fx).hypot(y - fy));
                if was > 0.0 {
                    let middle = (f64::midpoint(old_x, fx), f64::midpoint(old_y, fy));
                    self.zoom_at(is / was, middle);
                    self.view.update(|v| {
                        v.x += (x - old_x) / 2.0;
                        v.y += (y - old_y) / 2.0;
                    });
                }
            }
            _ => {}
        }
    }

    pub fn on_up(self, e: &PointerEvent) {
        self.pointers
            .update_value(|p| p.retain(|p| p.0 != e.pointer_id()));
    }

    pub fn on_wheel(self, e: &WheelEvent) {
        e.prevent_default();
        // Lines instead of pixels in some browsers.
        let step = if e.delta_mode() == 0 {
            e.delta_y()
        } else {
            e.delta_y() * 30.0
        };
        let at = self.inside(e.client_x(), e.client_y());
        self.zoom_at((-step / 500.0).clamp(-0.4, 0.4).exp(), at);
    }

    /// Whether a click is only the end of a drag. The keyboard clicks too, without having moved anything.
    pub fn was_dragged(self, e: &MouseEvent) -> bool {
        e.detail() > 0 && self.travelled.get_value() > CLICK_SLACK
    }
}
