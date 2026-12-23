//! The Waraq family's shared icons (`waraq-icons`), as the older PDFWaraq shows them on its tools.
//!
//! `shared.tsv` says which drawing each icon name or command takes, and `build.rs` embeds those alone, in
//! their light, dark and right-to-left drawings. The framework tints one-ink shapes, so a drawing with its own
//! colours is painted here as a picture. Menus and the quick bar take icon names, not glyphs: they keep the
//! one-ink icons until the framework can draw a picture for a name.

use std::collections::HashMap;

use egui::{Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions};
use waraq::svg::tree::draw::{resvg, tiny_skia};
use waraq::ui::primitives::Glyph;
use waraq::ui::style::{UiTokens, rgba_color};

/// One drawing of an icon.
struct Drawing {
    /// The side it is drawn at, in points.
    side: u16,
    dark: bool,
    /// For a right-to-left interface.
    mirrored: bool,
    svg: &'static str,
}

/// One icon of the set.
struct Icon {
    id: &'static str,
    /// It points in a reading direction, so a right-to-left interface shows its mirrored drawing.
    directional: bool,
    drawings: &'static [Drawing],
}

include!(concat!(env!("OUT_DIR"), "/shared_icons.rs"));

/// A shared icon as a glyph, by its id in the set.
#[derive(waraq::ui::contract::MemoProps)]
pub(super) struct Shared {
    id: &'static str,
}

/// The glyph the icon name `name` (or `command:<id>`) is drawn with, when the set has one.
pub(super) fn find(name: &str) -> Option<&'static Shared> {
    let at = MAP.iter().find(|(own, _)| *own == name)?.1;
    GLYPHS.get(at)
}

/// The sides the set is drawn at; a slot a little larger shows the drawing at its own side, not stretched.
const SIDES: [f32; 4] = [32.0, 24.0, 20.0, 16.0];

/// The square an icon is painted in: the largest drawn side that fits `rect` and is at most 4 points smaller,
/// else `rect`'s own side; centred, on whole pixels, so the drawing's lines land on the screen's pixels.
fn drawn_square(rect: Rect, ppp: f32) -> Rect {
    let side = rect.width().min(rect.height());
    let side = SIDES.into_iter().find(|d| *d <= side && side - d <= 4.0).unwrap_or(side);
    let min = (rect.center() - egui::vec2(side, side) / 2.0) * ppp;
    Rect::from_min_size(egui::pos2(min.x.round(), min.y.round()) / ppp, egui::vec2(side, side))
}

/// The drawing of `id` nearest `side` points, as a picture `px` pixels square.
fn raster(id: &str, side: u16, px: u32, dark: bool, mirrored: bool) -> Option<ColorImage> {
    let icon = ICONS.iter().find(|i| i.id == id)?;
    let mirrored = mirrored && icon.directional;
    let fits = icon.drawings.iter().filter(|d| d.dark == dark && d.mirrored == mirrored);
    let drawing = fits.min_by_key(|d| (d.side.abs_diff(side), d.side))?;
    let tree = resvg::usvg::Tree::from_str(drawing.svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let scale = px as f32 / tree.size().width().max(1.0);
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data()))
}

/// The pictures made so far: (id, pixels, dark, mirrored) to texture.
type Made = HashMap<(&'static str, u32, bool, bool), TextureHandle>;

impl Shared {
    /// The picture for a square of `side` points, made once and kept in the context.
    fn texture(&self, ctx: &Context, side: f32, dark: bool, mirrored: bool) -> Option<TextureHandle> {
        let side = side.round().max(1.0) as u16;
        let px = (f32::from(side) * ctx.pixels_per_point()).round().max(1.0) as u32;
        let key = (self.id, px, dark, mirrored);
        let store = egui::Id::unique("waraq-shared-icons");
        if let Some(made) = ctx.data_mut(|d| d.get_temp_mut_or_default::<Made>(store).get(&key).cloned()) {
            return Some(made);
        }
        let image = raster(self.id, side, px, dark, mirrored)?;
        let handle = ctx.load_texture(format!("shared-icon-{}-{px}-{dark}-{mirrored}", self.id), image, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Made>(store).insert(key, handle.clone()));
        Some(handle)
    }
}

impl Glyph for Shared {
    fn directional(&self) -> bool {
        ICONS.iter().any(|i| i.id == self.id && i.directional)
    }

    fn paint(&self, painter: &Painter, tokens: &UiTokens, rect: Rect, color: Color32, mirrored: bool) {
        let ctx = painter.ctx();
        // The interface's own mode, from its background: egui's dark flag follows the system's setting.
        let bg = rgba_color(tokens.color.surface.background);
        let dark = u32::from(bg.r()) + u32::from(bg.g()) + u32::from(bg.b()) < 3 * 128;
        let square = drawn_square(rect, ctx.pixels_per_point());
        // A disabled control passes the disabled ink; a picture shows that by fading.
        let tint = if color == rgba_color(tokens.color.text.disabled) { Color32::from_white_alpha(102) } else { Color32::WHITE };
        if let Some(texture) = self.texture(ctx, square.width(), dark, mirrored) {
            painter.image(texture.id(), square, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon draws in both themes, and only one that points is mirrored for Arabic. Some of those read the
    /// same both ways, so the pointing ones are not all different.
    #[test]
    fn shared_icons_draw_light_dark_and_mirrored() {
        assert!(!ICONS.is_empty());
        for icon in ICONS {
            let light = raster(icon.id, 20, 20, false, false).expect("light");
            let dark = raster(icon.id, 20, 20, true, false).expect("dark");
            assert!(light.pixels.iter().any(|p| p.a() > 0), "{} is empty", icon.id);
            assert_ne!(light.pixels, dark.pixels, "{} is the same in both themes", icon.id);
            let arabic = raster(icon.id, 20, 20, false, true).expect("right to left");
            assert!(icon.directional || arabic.pixels == light.pixels, "{} is mirrored", icon.id);
        }
        for id in ["export", "combine", "slide"] {
            assert_ne!(raster(id, 20, 20, false, false), raster(id, 20, 20, false, true), "{id} is not mirrored");
        }
    }

    /// The tools with no shared drawing yet; the list only shrinks, as the set gains them.
    #[test]
    fn tools_take_the_shared_icons() {
        let missing: Vec<&str> =
            pdfwaraq_engine::catalog::TOOL_GROUPS.iter().filter(|g| find(g.icon).is_none()).map(|g| g.id).collect();
        assert_eq!(missing, ["scan", "redact", "stamp", "certificate", "actions", "standards", "search_index", "javascript"]);
        assert!(find("check").is_none() && find("close").is_none(), "the marks of controls stay one ink");
    }

    /// A slot a little larger than a drawn side shows the drawing at that side, on whole pixels.
    #[test]
    fn shared_icons_are_painted_at_their_drawn_side() {
        let slot = |side: f32| Rect::from_min_size(egui::pos2(20.3, 10.0), egui::vec2(side, side));
        for (slot_side, ppp, drawn) in [(36.0, 1.0, 32.0), (17.0, 1.5, 16.0), (48.0, 1.0, 48.0), (12.0, 1.0, 12.0)] {
            let square = drawn_square(slot(slot_side), ppp);
            assert!((square.width() - drawn).abs() < 1e-3, "{slot_side}: {square:?}");
            let left = square.min.x * ppp;
            assert!((left - left.round()).abs() < 1e-3, "{slot_side}: {left} is off the pixels");
        }
    }
}
