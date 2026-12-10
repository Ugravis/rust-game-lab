//! Screen-corner anchoring for egui windows.
//!
//! egui stores window positions in absolute screen points: shrinking the screen pushes a
//! window inward (egui keeps it visible), and it stays there once the screen grows back.
//! [`anchored`] instead keeps each window at the same distance from its nearest screen
//! corner, so windows follow their corner on resize and zoom. Windows sharing a corner
//! stack, and a stacked window follows the one before it when that one grows or shrinks
//! (folded, unfolded). Dragging a window re-anchors it to whichever corner is now nearest,
//! out of its stack.
//!
//! ```ignore
//! anchored(ctx, egui::Window::new("Tools"), egui::Id::new("tools"), egui::Align2::RIGHT_TOP)
//!     .show(ctx, |ui| { /* ... */ });
//! ```
//!
//! Cost: two small lookups in egui's memory per window and frame.

use bevy_inspector_egui::egui::{self, Align, Align2, Id, Pos2, Rect, Vec2};

/// Gap between a window and the screen edges, and between stacked windows, at placement.
const MARGIN: f32 = 8.0;

/// Where a window sits, relative to a screen corner.
#[derive(Clone, Copy)]
struct Anchor {
    corner: Align2,
    /// From the screen corner to the window's matching corner, positive inward.
    offset: Vec2,
    /// Window rect seen last frame, to detect user drags and resizes.
    rect: Rect,
    /// The window this one is stacked after, at the same corner: `offset` follows its size.
    after: Option<Id>,
}

/// Every anchored window, so a new one stacks under those sharing its corner.
#[derive(Clone, Default)]
struct Registry(Vec<Id>);

/// Below this distance (points), the window counts as being where its anchor wants it.
const TOLERANCE: f32 = 0.5;

/// Gives `window` the id `id` and keeps it anchored to a screen corner. `corner` is the
/// startup one: the window is placed there, below any window already anchored to it.
///
/// The anchor is the source of truth: whenever the window is not where it says (screen
/// resized or zoomed, content grown, egui discarding a pass), the window is moved back.
/// Only the user moves the anchor: any change made while a pointer button is held (drag,
/// resize handle) re-anchors the window to its nearest corner.
pub fn anchored<'open>(
    ctx: &egui::Context,
    window: egui::Window<'open>,
    id: Id,
    corner: Align2,
) -> egui::Window<'open> {
    let window = window.id(id);
    let screen = ctx.content_rect();
    // None on the first frame: egui then runs an invisible sizing pass, and the window is
    // placed on the next frame, once its size is known.
    let Some(rect) = ctx.memory(|memory| memory.area_rect(id)) else {
        return window;
    };
    let state_id = id.with("anchor");
    let previous = ctx.data(|data| data.get_temp::<Anchor>(state_id));
    let pointer_down = ctx.input(|input| input.pointer.any_down());

    let (corner, offset, after) = match previous {
        None => {
            let after = last_at(ctx, corner);
            ctx.data_mut(|data| {
                data.get_temp_mut_or_default::<Registry>(registry_id())
                    .0
                    .push(id)
            });
            let y = after.and_then(|after| stacked_y(ctx, corner, after));
            let offset = Vec2::new(MARGIN, y.unwrap_or(MARGIN));
            (corner, offset, after)
        }
        Some(anchor) if pointer_down && anchor.rect != rect => {
            let (corner, offset) = nearest_corner(screen, rect);
            (corner, offset, None)
        }
        Some(anchor) => {
            let y = anchor
                .after
                .and_then(|after| stacked_y(ctx, anchor.corner, after));
            let offset = Vec2::new(anchor.offset.x, y.unwrap_or(anchor.offset.y));
            (anchor.corner, offset, anchor.after)
        }
    };
    ctx.data_mut(|data| {
        data.insert_temp(
            state_id,
            Anchor {
                corner,
                offset,
                rect,
                after,
            },
        );
    });

    // Never while a button is held: it would fight the user's drag or resize.
    let target = position(screen, corner, offset, rect.size());
    if !pointer_down && rect.min.distance(target) > TOLERANCE {
        // egui 0.36 bug: in title-bar drag mode (the default on desktop), `Window::show`
        // restores the stored position after `Area::begin`, discarding `current_pos`.
        // `Anywhere` skips that path; harmless here since no button is held (no drag).
        window
            .drag_area(egui::WindowDrag::Anywhere)
            .current_pos(target)
    } else {
        window
    }
}

fn registry_id() -> Id {
    Id::new("egui_anchor registry")
}

/// The window anchored at `corner` reaching furthest from it, if any: a new window at
/// that corner stacks after it.
fn last_at(ctx: &egui::Context, corner: Align2) -> Option<Id> {
    let ids = ctx.data(|data| data.get_temp::<Registry>(registry_id()).unwrap_or_default());
    ids.0
        .into_iter()
        .filter_map(|other| {
            let anchor = ctx.data(|data| data.get_temp::<Anchor>(other.with("anchor")))?;
            let rect = ctx.memory(|memory| memory.area_rect(other))?;
            (anchor.corner == corner).then_some((other, anchor.offset.y + rect.height()))
        })
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(other, _)| other)
}

/// Vertical offset right after `after` (below it, or above it at a bottom corner), if
/// `after` is still anchored at `corner`. `None` once it was dragged to another corner.
fn stacked_y(ctx: &egui::Context, corner: Align2, after: Id) -> Option<f32> {
    let anchor = ctx.data(|data| data.get_temp::<Anchor>(after.with("anchor")))?;
    let rect = ctx.memory(|memory| memory.area_rect(after))?;
    (anchor.corner == corner).then_some(anchor.offset.y + rect.height() + MARGIN)
}

/// Top-left position of a window of `size` at `offset` from `corner`.
fn position(screen: Rect, corner: Align2, offset: Vec2, size: Vec2) -> Pos2 {
    let x = match corner.x() {
        Align::Max => screen.right() - offset.x - size.x,
        _ => screen.left() + offset.x,
    };
    let y = match corner.y() {
        Align::Max => screen.bottom() - offset.y - size.y,
        _ => screen.top() + offset.y,
    };
    Pos2::new(x, y)
}

/// The screen corner closest to `rect`'s center, and the offset of `rect` from it.
fn nearest_corner(screen: Rect, rect: Rect) -> (Align2, Vec2) {
    let center = screen.center();
    let (x_align, x) = if rect.center().x < center.x {
        (Align::Min, rect.left() - screen.left())
    } else {
        (Align::Max, screen.right() - rect.right())
    };
    let (y_align, y) = if rect.center().y < center.y {
        (Align::Min, rect.top() - screen.top())
    } else {
        (Align::Max, screen.bottom() - rect.bottom())
    };
    (Align2([x_align, y_align]), Vec2::new(x, y))
}
