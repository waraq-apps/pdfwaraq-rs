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
    /// The licence the window holds, when the shot is about it.
    licence: Option<crate::licence_lock::Kind>,
    /// Whether an update is waiting on the release page.
    update: bool,
    /// Frames to run after the setup.
    steps: usize,
}

fn nothing(_: &mut PdfWaraqApp, _: &egui::Context) {}

const TENDER: [&str; 5] = [
    "منافسة تصميم مبنى المواقف",
    "يلتزم المقاول بإنجاز مبنى المواقف في مدينة الرياض خلال 18 شهرا من تاريخ استلام الموقع.",
    "آخر موعد لتقديم العروض هو 15 يناير 2027 في مقر الشركة.",
    "قيمة عقد مبنى المواقف هي 45,000,000 ريال شاملة ضريبة القيمة المضافة بنسبة 15%.",
    "للاستفسار عن المنافسة يرجى التواصل عبر البريد info@example.com خلال أوقات العمل الرسمية.",
];

/// An Arabic page to summarize.
fn tender() -> std::sync::Arc<Vec<u8>> {
    let mut session = pdfwaraq_engine::Session::new();
    let blank = session.create_blank(595.0, 842.0, 1).unwrap();
    let id = session.open("tender.pdf", None, blank, None).unwrap();
    for (i, line) in TENDER.iter().enumerate() {
        let top = 780.0 - 60.0 * i as f64;
        let text = pdfwaraq_engine::AddedText {
            rect: [60.0, top - 40.0, 535.0, top],
            text: (*line).to_string(),
            size: if i == 0 { 22.0 } else { 13.0 },
            align: pdfwaraq_engine::TextAlign::Right,
            ..Default::default()
        };
        session.apply(id, pdfwaraq_engine::Edit::AddText { page: 0, text }).unwrap();
    }
    session.get(id).unwrap().bytes.clone()
}

/// The PDF the summary of [`tender`] becomes.
fn tender_summary() -> std::sync::Arc<Vec<u8>> {
    use pdfwaraq_engine::doc_summary::{Options, read, summarize};
    let mut session = pdfwaraq_engine::Session::new();
    let id = session.open("tender.pdf", None, tender(), None).unwrap();
    let text = read("منافسة المواقف.pdf", session.get(id).unwrap().export_source(), |_| true).unwrap();
    session.create_summary(&summarize(&text, Options { keywords: true, pages: true, ..Options::default() })).unwrap()
}

const SHOTS: &[Shot] = &[
    Shot { name: "home", document: false, setup: nothing, licence: None, update: false, steps: 6 },
    Shot { name: "document", document: true, setup: nothing, licence: None, update: false, steps: 6 },
    Shot {
        name: "tools",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "tools", "full").unwrap();
        },
        licence: None,
        update: false,
        steps: 6,
    },
    Shot {
        name: "edit-panel",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "tool", "edit").unwrap();
        },
        licence: None,
        update: false,
        steps: 6,
    },
    Shot {
        name: "pages-panel",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "panel", "pages").unwrap();
        },
        licence: None,
        update: false,
        steps: 6,
    },
    Shot {
        name: "settings",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "dialog", "preferences").unwrap();
        },
        licence: None,
        update: false,
        steps: 6,
    },
    Shot {
        name: "about",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "dialog", "about").unwrap();
        },
        licence: None,
        update: false,
        steps: 6,
    },
    Shot {
        name: "summary",
        document: false,
        setup: |app, ctx| {
            app.open_bytes(ctx, "tender.pdf", None, tender().as_ref().clone()).unwrap();
            app.execute(ctx, "file.summary");
        },
        licence: None,
        update: false,
        steps: 40,
    },
    Shot {
        name: "summary-pdf",
        document: false,
        setup: |app, ctx| app.open_bytes(ctx, "tender-summary.pdf", None, tender_summary().as_ref().clone()).unwrap(),
        licence: None,
        update: false,
        steps: 20,
    },
    Shot {
        name: "protect",
        document: true,
        setup: |app, ctx| {
            app.set_option(ctx, "dialog", "protect").unwrap();
        },
        licence: None,
        update: false,
        steps: 6,
    },
    Shot {
        name: "save-prompt",
        document: true,
        setup: |app, ctx| {
            app.execute(ctx, "page.rotate");
            app.execute(ctx, "file.close");
        },
        licence: None,
        update: false,
        steps: 6,
    },
    Shot {
        name: "signin",
        document: false,
        setup: nothing,
        licence: Some(crate::licence_lock::Kind::Unsigned),
        update: false,
        steps: 10,
    },
    Shot {
        name: "account",
        document: true,
        setup: |app, ctx| {
            app.execute(ctx, "help.licence");
        },
        licence: Some(crate::licence_lock::Kind::Owner),
        update: false,
        steps: 10,
    },
    Shot {
        name: "licence-ended",
        document: true,
        setup: nothing,
        licence: Some(crate::licence_lock::Kind::Ended),
        update: false,
        steps: 10,
    },
    Shot {
        name: "update",
        document: true,
        setup: |app, ctx| {
            app.execute(ctx, "help.check_updates");
        },
        licence: None,
        update: true,
        steps: 30,
    },
];

fn harness(language: &str, theme: &str, scale: f32, shot: &Shot) -> Harness<'static, PdfWaraqApp> {
    let (language, theme, document, licence, update) = (language.to_owned(), theme.to_owned(), shot.document, shot.licence, shot.update);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_pixels_per_point(scale).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = if update {
            let tag = "v99.0.0";
            let release = waraq::update::Release {
                tag: tag.to_string(),
                version: waraq::update::parse_version(tag),
                html_url: format!("https://github.com/waraq-apps/pdfwaraq-rs/releases/tag/{tag}"),
                ..Default::default()
            };
            let source: waraq::update::updater::CheckSource = std::sync::Arc::new(move || Ok(Some(release.clone())));
            let host = std::sync::Arc::new(waraq::host::Host::builder(crate::control::info()).i18n(pdfwaraq_ui_egui::i18n::host_catalogs()).build());
            PdfWaraqApp::with_host(host, crate::control::services_asking(Some(source)))
        } else {
            crate::control::new_app()
        };
        if let Some(kind) = licence {
            let gate = crate::licence_lock::gate_for(kind);
            app.install_gate(gate);
        }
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
    h.run_steps(shot.steps);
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
