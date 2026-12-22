//! The Waraq mark and wordmarks, drawn from the SVGs in `docs/brand/` exactly as shipped (AGENTS.md §1.2: the
//! logos are used unmodified). The pictures come from the framework's SVG source, which bounds the decode and draws
//! nothing for bytes it cannot read.

use waraq::ui::contract::Show as _;
use waraq::ui::display::{Picture, PictureSize};

const MARK: &[u8] = include_bytes!("../../../docs/brand/waraq-mark.svg");

/// The square Waraq mark at `size`.
pub(crate) fn mark(ui: &mut egui::Ui, size: PictureSize) {
    let _ = Picture::svg("Waraq".to_string(), MARK).extent(size).show(ui);
}
