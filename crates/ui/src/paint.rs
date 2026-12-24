//! Drawing that GPUI's quads can't do alone: shapes between whole pixels, the
//! keyboard focus ring, and panels that float above the window.

use gpui::{
    BorderStyle, Bounds, BoxShadow, Corners, Div, Hsla, Pixels, Window, div, fill, outline, point,
    prelude::*, px,
};

use crate::theme::{RADIUS_SURFACE, Theme};

/// Fills a rounded shape that may lie between whole pixels. GPUI rounds every
/// quad to the pixel grid, which makes slow movement tick. Here each edge pixel
/// gets as much color as the shape covers of it. See-through colors need a shape
/// that is a whole number of pixels wide and high.
pub(crate) fn fill_between_pixels(
    bounds: Bounds<Pixels>,
    radius: Pixels,
    color: Hsla,
    window: &mut Window,
) {
    let scale = window.scale_factor();
    let edge = |value: Pixels| f32::from(value) * scale;
    let parts = cover(
        [
            edge(bounds.left()),
            edge(bounds.top()),
            edge(bounds.right()),
            edge(bounds.bottom()),
        ],
        color.a,
    );
    for ([left, top, right, bottom], alpha) in parts {
        let part = Bounds::from_corners(
            point(px(left / scale), px(top / scale)),
            point(px(right / scale), px(bottom / scale)),
        );
        let largest = part.size.width.min(part.size.height) / 2.;
        window.paint_quad(fill(part, color.alpha(alpha)).corner_radii(radius.min(largest)));
    }
}

/// Splits a shape into whole-pixel rectangles, each with the alpha that makes
/// them add up to the shape: one for every side that ends inside a pixel, and
/// the pixels that are fully covered on top. Sides are left, top, right, bottom.
fn cover(sides: [f32; 4], alpha: f32) -> Vec<([f32; 4], f32)> {
    // Less than this can't be seen and isn't worth a rectangle.
    const NOTHING: f32 = 1. / 64.;
    let inner = [
        (sides[0] - NOTHING).ceil(),
        (sides[1] - NOTHING).ceil(),
        (sides[2] + NOTHING).floor(),
        (sides[3] + NOTHING).floor(),
    ];
    let mut parts = Vec::with_capacity(5);
    let mut shows_through = 1.;
    for side in 0..4 {
        let covered = (sides[side] - inner[side]).abs();
        if covered <= NOTHING {
            continue;
        }
        let mut part = inner;
        part[side] += if side < 2 { -1. } else { 1. };
        parts.push((part, alpha * covered));
        shows_through *= 1. - alpha * covered;
    }
    if inner[0] < inner[2] && inner[1] < inner[3] {
        let rest = 1. - (1. - alpha) / f32::max(shows_through, f32::EPSILON);
        parts.push((inner, rest.max(0.)));
    }
    parts
}

/// Where the ring goes for a control with this corner radius.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Ring {
    /// Around it, after a 2 px gap.
    Around(Pixels),
    /// Inside, for rows that their card would clip.
    Inside,
}

const RING: Pixels = px(2.);

pub(crate) fn focus_ring(bounds: Bounds<Pixels>, ring: Ring, color: Hsla, window: &mut Window) {
    let (bounds, radius) = match ring {
        Ring::Around(radius) => (bounds.dilate(RING * 2.), radius + RING * 2.),
        Ring::Inside => (bounds.dilate(-RING), px(6.)),
    };
    window.paint_quad(
        outline(bounds, color, BorderStyle::Solid)
            .corner_radii(Corners::all(radius))
            .border_widths(RING),
    );
}

/// The panel of a menu or a dialog, above the window: its fill, a hairline just
/// outside it, and a shadow given the way CSS does (down, blur, tucked in).
pub(crate) fn floating(down: f32, blur: f32, tucked: f32, theme: Theme) -> Div {
    let hairline = div()
        .absolute()
        .inset(px(-1.))
        .rounded(RADIUS_SURFACE + px(1.))
        .border_1()
        .border_color(theme.outline);
    let shadow = BoxShadow::new(px(0.), px(down), theme.shadow)
        // CSS counts both sides of the blur, GPUI one.
        .blur_radius(px(blur / 2.))
        .spread_radius(px(-tucked));
    div()
        .relative()
        .rounded(RADIUS_SURFACE)
        .bg(theme.popover)
        .shadow(vec![shadow])
        .child(hairline)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The alpha that ends up on one pixel column once every part is drawn.
    fn on(x: f32, parts: &[([f32; 4], f32)]) -> f32 {
        let clear: f32 = parts
            .iter()
            .filter(|([left, _, right, _], _)| *left <= x && x < *right)
            .map(|(_, alpha)| 1. - alpha)
            .product();
        1. - clear
    }

    #[test]
    fn whole_pixels_are_one_rectangle() {
        assert_eq!(cover([4., 4., 16., 16.], 1.), [([4., 4., 16., 16.], 1.)]);
    }

    #[test]
    fn edge_pixels_get_their_share() {
        for (right, alpha) in [(20.5, 1.), (20.25, 0.09)] {
            let parts = cover([4.25, 2., right, 18.], alpha);
            assert!((on(4., &parts) - 0.75 * alpha).abs() < 1e-4);
            assert!((on(10., &parts) - alpha).abs() < 1e-4);
            assert!((on(20., &parts) - (right - 20.) * alpha).abs() < 1e-4);
            assert_eq!(on(21., &parts), 0.);
        }
    }
}
