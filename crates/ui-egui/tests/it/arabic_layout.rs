//! What the window's bars hold stays whole in Arabic, whose lines are taller than English ones: controls grow with the
//! line, so the bars around them must have the room.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfwaraq_ui_egui::PdfWaraqApp;
use pdfwaraq_ui_egui::i18n::{Lang, tr};

const LANGUAGES: [&str; 2] = ["ar", "en"];

/// The window with a document, started in `code` as the program starts when that is its saved language.
fn harness(code: &'static str) -> Harness<'static, PdfWaraqApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        let windows = std::sync::Arc::new(waraq::window::system::NoWindows);
        crate::support::install_runtime_in(&cc.egui_ctx, windows, Lang::from_code(code).unwrap());
        let mut app = crate::control::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", code).unwrap();
        app.open_bytes(&ctx, "doc.pdf", None, crate::support::fixtures::pdf_pages(3)).unwrap();
        app
    });
    h.run_steps(8);
    h
}

/// What is painted over the widget at `seen` and about its size, each with the room it is cut to. A widget's own
/// rectangle cannot show a cut: it is only the part of the widget that is in view.
fn painted(h: &Harness<'static, PdfWaraqApp>, seen: egui::Rect) -> Vec<(egui::Rect, egui::Rect)> {
    let shapes = h.output().shapes.iter().map(|clipped| (clipped.shape.visual_bounding_rect(), clipped.clip_rect));
    let its_size = |full: egui::Rect| full.width() <= seen.width() + 24.0 && full.height() <= seen.height() + 24.0;
    shapes.filter(|(full, _)| full.expand(1.5).contains_rect(seen) && its_size(*full)).collect()
}

#[test]
fn the_mode_bar_holds_its_search_box_whole() {
    if crate::support::skip_without_catalogs("the_mode_bar_holds_its_search_box_whole") {
        return;
    }
    for code in LANGUAGES {
        let h = harness(code);
        let search = h.get_by_label(tr(Lang::from_code(code).unwrap(), "Find tools and commands")).rect();
        let boxes = painted(&h, search);
        assert!(!boxes.is_empty(), "{code}: the search box is painted at {search:?}");
        for (full, room) in boxes {
            assert!(room.expand(0.5).contains_rect(full.shrink(0.5)), "{code}: the search box {full:?} is cut to {room:?}");
        }
    }
}

#[test]
fn the_toolbar_is_as_wide_as_its_buttons() {
    if crate::support::skip_without_catalogs("the_toolbar_is_as_wide_as_its_buttons") {
        return;
    }
    for code in LANGUAGES {
        let h = harness(code);
        let toolbar = h.get_by_role_and_label(Role::Toolbar, tr(Lang::from_code(code).unwrap(), "Toolbar"));
        let buttons: Vec<egui::Rect> = toolbar.get_all_by_role(Role::Button).map(|button| button.rect()).collect();
        assert!(!buttons.is_empty(), "{code}: the toolbar has buttons");
        for button in buttons {
            // A tool's button is a square, so one that shows narrower than it is high is cut by the toolbar.
            assert!((button.width() - button.height()).abs() <= 1.0, "{code}: the toolbar cuts a button to {button:?}");
        }
    }
}
