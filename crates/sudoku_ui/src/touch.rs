//! Direct touch input for the game screen.
//!
//! GPUI's portable gesture recognizer is built for scrolling content: it turns a
//! touch into a click only when the finger lifts, ignores any finger that lands
//! while another one is down, and drops a tap that drifts more than 8px. On a
//! board and number pad played with two thumbs that feels laggy and loses
//! inputs.
//!
//! So the board, the number pad and the action row publish their bounds every
//! frame ([`zone`]) and, on the web, a capture-phase pointer listener answers
//! touches on them itself: on touch-down, every finger on its own, however much
//! it drifts. Dragging across the board moves the selection. Touches anywhere
//! else (home screen, sheets, dialogs, the header) and mouse/pen input still go
//! to GPUI untouched.

use std::cell::{Cell, RefCell};

use gpui::{Bounds, Pixels, Point, canvas, prelude::*};

/// A region of the game screen that takes direct touch input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Board,
    /// The number pad, `cols` keys per row (9 or 3).
    Pad { cols: usize },
    /// The four action buttons, left to right.
    Actions,
}

/// What a touch landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Cell(usize),
    Digit(u8),
    Action(usize),
}

thread_local! {
    static ZONES: RefCell<Vec<(Zone, Bounds<Pixels>)>> = const { RefCell::new(Vec::new()) };
    static ENABLED: Cell<bool> = const { Cell::new(false) };
}

/// Forgets last frame's zones. Called at the start of every render; `enabled`
/// is false whenever something covers the game (dialogs, other screens).
pub fn begin_frame(enabled: bool) {
    ENABLED.set(enabled);
    ZONES.with(|z| z.borrow_mut().clear());
}

/// An invisible layer that records its parent's bounds as `zone` during
/// prepaint. The parent must be `relative`.
pub fn zone(zone: Zone) -> impl IntoElement {
    canvas(
        move |bounds, _, _| {
            if ENABLED.get() {
                ZONES.with(|z| z.borrow_mut().push((zone, bounds)));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The target under `p` (window coordinates), if any.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn hit(p: Point<Pixels>) -> Option<Target> {
    if !ENABLED.get() {
        return None;
    }
    ZONES.with(|z| z.borrow().iter().rev().find(|(_, b)| b.contains(&p)).map(|&(zone, b)| target(zone, b, p)))
}

#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
fn target(zone: Zone, b: Bounds<Pixels>, p: Point<Pixels>) -> Target {
    let fx = f32::from(p.x - b.origin.x) / f32::from(b.size.width).max(1.0);
    let fy = f32::from(p.y - b.origin.y) / f32::from(b.size.height).max(1.0);
    let slot = |f: f32, n: usize| ((f.max(0.0) * n as f32) as usize).min(n - 1);
    match zone {
        Zone::Board => Target::Cell(slot(fy, 9) * 9 + slot(fx, 9)),
        Zone::Pad { cols } => Target::Digit((slot(fy, 9 / cols) * cols + slot(fx, cols) + 1) as u8),
        Zone::Actions => Target::Action(slot(fx, 4)),
    }
}

#[cfg(not(target_family = "wasm"))]
pub fn install(_cx: &mut gpui::Context<crate::app::SudokuApp>) {}

#[cfg(target_family = "wasm")]
pub fn install(cx: &mut gpui::Context<crate::app::SudokuApp>) {
    use std::collections::HashMap;
    use std::rc::Rc;

    use gpui::{point, px};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    /// A finger currently handled here.
    struct Active {
        target: Target,
        start: Point<Pixels>,
        dragging: bool,
    }

    /// Past this distance a touch that started on a cell drags the selection.
    const DRAG_SLOP: f32 = 12.0;

    let Some(window) = web_sys::window() else { return };
    let app = cx.to_async();
    let this = cx.weak_entity();
    let active: Rc<RefCell<HashMap<i32, Active>>> = Rc::default();

    let press = move |target: Target| {
        let this = this.clone();
        app.update(move |cx| {
            let _ = this.update(cx, |app, cx| app.touch_press(target, cx));
        });
    };

    // Event position in the canvas' coordinate space (= GPUI window coordinates).
    fn position(ev: &web_sys::PointerEvent) -> Option<Point<Pixels>> {
        let canvas = web_sys::window()?.document()?.query_selector("canvas").ok()??;
        let r = canvas.get_bounding_client_rect();
        let read = |k: &str| js_sys::Reflect::get(ev, &k.into()).ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
        Some(point(px((read("clientX") - r.left()) as f32), px((read("clientY") - r.top()) as f32)))
    }

    let listen = |kind: &str, f: Box<dyn FnMut(web_sys::PointerEvent)>| {
        let closure = Closure::<dyn FnMut(web_sys::PointerEvent)>::wrap(f);
        let options = web_sys::AddEventListenerOptions::new();
        options.set_capture(true);
        options.set_passive(false);
        let _ = window.add_event_listener_with_callback_and_add_event_listener_options(
            kind,
            closure.as_ref().unchecked_ref(),
            &options,
        );
        // Lives as long as the page.
        closure.forget();
    };

    {
        let active = active.clone();
        let press = press.clone();
        listen(
            "pointerdown",
            Box::new(move |ev| {
                if ev.pointer_type() != "touch" {
                    return;
                }
                let Some(p) = position(&ev) else { return };
                let Some(target) = hit(p) else { return };
                // Ours: GPUI (listening on the canvas, below us) never sees it.
                ev.prevent_default();
                ev.stop_propagation();
                active.borrow_mut().insert(ev.pointer_id(), Active { target, start: p, dragging: false });
                press(target);
            }),
        );
    }
    {
        let active = active.clone();
        listen(
            "pointermove",
            Box::new(move |ev| {
                let mut active = active.borrow_mut();
                let Some(finger) = active.get_mut(&ev.pointer_id()) else { return };
                ev.prevent_default();
                ev.stop_propagation();
                let Target::Cell(_) = finger.target else { return };
                let Some(p) = position(&ev) else { return };
                if !finger.dragging {
                    let d = p - finger.start;
                    let (dx, dy) = (f32::from(d.x), f32::from(d.y));
                    finger.dragging = dx * dx + dy * dy > DRAG_SLOP * DRAG_SLOP;
                }
                if finger.dragging
                    && let Some(target @ Target::Cell(_)) = hit(p)
                    && target != finger.target
                {
                    finger.target = target;
                    drop(active);
                    press(target);
                }
            }),
        );
    }
    for kind in ["pointerup", "pointercancel"] {
        let active = active.clone();
        listen(
            kind,
            Box::new(move |ev| {
                if active.borrow_mut().remove(&ev.pointer_id()).is_some() {
                    ev.prevent_default();
                    ev.stop_propagation();
                }
            }),
        );
    }
}
