//! The design gate's gate shots: the screens the checklist names, in Arabic and English, light and
//! dark, at 100% and 150%. Run by CI with `-- --ignored` (it needs a GPU: lavapipe on Linux) and
//! written as PNG files to the folder named by `WARAQ_OUT`; a person looks at every one.

use egui_kittest::Harness;
use pdfwaraq_ui_egui::PdfWaraqApp;

/// One state of the window to photograph.
struct Shot {
    name: &'static str,
    /// Opens a document first.
    document: bool,
    /// What to do before the shot, with the context of the window.
    setup: fn(&mut PdfWaraqApp, &egui::Context),
}

fn nothing(_: &mut PdfWaraqApp, _: &egui::Context) {}

const SHOTS: &[Shot] = &[
    Shot { name: "home", document: false, setup: nothing },
    Shot { name: "document", document: true, setup: nothing },
    Shot {
        name: "tools",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "tools", "full").unwrap();
        },
    },
    Shot {
        name: "pages-panel",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "panel", "pages").unwrap();
        },
    },
    Shot {
        name: "settings",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "dialog", "preferences").unwrap();
        },
    },
    Shot {
        name: "about",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "dialog", "about").unwrap();
        },
    },
    Shot {
        name: "protect",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "dialog", "protect").unwrap();
        },
    },
    Shot {
        name: "save-prompt",
        document: true,
        setup: |app, ctx| {
            app.execute(ctx, "page.rotate");
            app.execute(ctx, "file.close");
        },
    },
];

fn harness(language: &str, theme: &str, scale: f32, shot: &Shot) -> Harness<'static, PdfWaraqApp> {
    let (language, theme, document) = (language.to_owned(), theme.to_owned(), shot.document);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_pixels_per_point(scale).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", &language).unwrap();
        app.set_option(&ctx, "theme", &theme).unwrap();
        if document {
            app.open_bytes(&ctx, "doc.pdf", None, crate::support::fixtures::pdf_pages(3)).unwrap();
        }
        app
    });
    h.run_steps(6);
    let ctx = h.ctx.clone();
    (shot.setup)(h.state_mut(), &ctx);
    h.run_steps(6);
    h
}

#[test]
#[ignore = "writes pictures for the design gate; run by CI with WARAQ_OUT set"]
fn design_gate() {
    let out = std::path::PathBuf::from(std::env::var("WARAQ_OUT").expect("WARAQ_OUT names the folder for the shots"));
    std::fs::create_dir_all(&out).unwrap();
    for language in ["ar", "en"] {
        for theme in ["light", "dark"] {
            for scale in [1.0_f32, 1.5] {
                for shot in SHOTS {
                    let _gpu = crate::gpu();
                    let mut h = harness(language, theme, scale, shot);
                    let name = format!("{language}-{theme}-{}x-{}.png", (scale * 100.0) as u32, shot.name);
                    h.render().unwrap().save(out.join(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
                }
            }
        }
    }
}
