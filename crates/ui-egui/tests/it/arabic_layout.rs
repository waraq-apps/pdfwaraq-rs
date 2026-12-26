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

#[test]
fn the_mode_bar_holds_its_search_box_whole() {
    if crate::support::skip_without_catalogs("the_mode_bar_holds_its_search_box_whole") {
        return;
    }
    for code in LANGUAGES {
        let lang = Lang::from_code(code).unwrap();
        let h = harness(code);
        let search = h.get_by_label(tr(lang, "Find tools and commands")).rect();
        let dock = h.get_by_role_and_label(Role::TabPanel, tr(lang, "All tools")).rect();
        assert!(search.bottom() <= dock.top(), "{code}: the dock cuts the search box: {search:?}, {dock:?}");
    }
}

#[test]
fn the_toolbar_is_as_wide_as_its_buttons() {
    if crate::support::skip_without_catalogs("the_toolbar_is_as_wide_as_its_buttons") {
        return;
    }
    for code in LANGUAGES {
        let lang = Lang::from_code(code).unwrap();
        let h = harness(code);
        let toolbar = h.get_by_role_and_label(Role::Toolbar, tr(lang, "Toolbar"));
        let bar = toolbar.rect();
        let buttons: Vec<egui::Rect> = toolbar.get_all_by_role(Role::Button).map(|button| button.rect()).collect();
        assert!(!buttons.is_empty(), "{code}: the toolbar has buttons");
        for button in buttons {
            // A button wider than its column runs past one side, where the toolbar cuts it.
            let (left, right) = (button.left() - bar.left(), bar.right() - button.right());
            assert!(left > 0.0 && (left - right).abs() <= 1.0, "{code}: a button is off the toolbar's middle: {button:?} in {bar:?}");
        }
    }
}
