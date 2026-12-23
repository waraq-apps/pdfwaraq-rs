//! Times the interface on a document without a window: opening, the first page, scrolling, zooming and typing.
//! The size study runs two builds of it in turn on one machine and compares them.
//!
//! ```text
//! cargo run --release -p pdfwaraq-ui-egui --example speed -- file.pdf
//! ```
//! Prints one `name<TAB>milliseconds` line per measure; the frame measures are the median of their frames.

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use pdfwaraq_ui_egui::PdfWaraqApp;

/// Installs the framework runtime on the harness context, as the program's window does.
fn install_runtime(ctx: &egui::Context) {
    let spec = waraq::ui::InstallSpec::new(waraq::host::target::ShellInfo::default(), std::sync::Arc::new(waraq::window::system::NoWindows));
    waraq::ui::shell::embed::install(ctx, spec, &pdfwaraq_ui_egui::fonts::ui_fonts(pdfwaraq_ui_egui::i18n::Lang::EN))
        .expect("the runtime installs on a fresh context");
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Steps until no page render is on its way.
fn settle(h: &mut Harness<'static, PdfWaraqApp>) -> Result<(), String> {
    let start = Instant::now();
    loop {
        h.step();
        if !h.state().render_pending() {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(60) {
            return Err("the pages were not drawn within 60 s".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The median time of one frame over `frames` frames, with `events` sent in each.
fn frames(h: &mut Harness<'static, PdfWaraqApp>, frames: usize, mut events: impl FnMut(usize) -> Vec<egui::Event>) -> f64 {
    let mut times: Vec<f64> = (0..frames)
        .map(|n| {
            h.input_mut().events.extend(events(n));
            let start = Instant::now();
            h.step();
            ms(start.elapsed())
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn main() -> Result<(), String> {
    let file = std::env::args().nth(1).ok_or("usage: speed <file.pdf>")?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{file}: {e}"))?;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .build_eframe(|cc| {
            install_runtime(&cc.egui_ctx);
            PdfWaraqApp::new(&cc.egui_ctx)
        });
    h.run_steps(8);

    let ctx = h.ctx.clone();
    let start = Instant::now();
    h.state_mut().open_bytes(&ctx, "work.pdf", None, bytes).map_err(|e| format!("{file}: {e}"))?;
    h.step();
    println!("open\t{:.3}", ms(start.elapsed()));
    settle(&mut h)?;
    println!("first page\t{:.3}", ms(start.elapsed()));

    let centre = h.state().views[0].viewport_rect().center();
    h.hover_at(centre);
    h.run_steps(4);
    // The events of one frame of the wheel over the page, as a window sends them.
    let wheel = |delta: f32, ctrl: bool| {
        let modifiers = egui::Modifiers { ctrl, command: ctrl, ..egui::Modifiers::NONE };
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(centre),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta),
                phase: egui::TouchPhase::Move,
                modifiers,
                source: egui::MouseWheelSource::Unknown,
            },
        ]
    };
    let page = h.state().views[0].current();
    println!("scroll frame\t{:.3}", frames(&mut h, 240, |_| wheel(-60.0, false)));
    if h.state().session.get(h.state().views[0].id).is_some_and(|d| d.info.pages.len() > 20) && h.state().views[0].current() == page {
        return Err("the wheel did not scroll the document".into());
    }
    settle(&mut h)?;

    h.state_mut().set_option(&ctx, "zoom", "100")?;
    settle(&mut h)?;
    let zoom = h.state().views[0].zoom();
    let time = frames(&mut h, 120, |n| wheel(if n / 10 % 2 == 0 { 20.0 } else { -20.0 }, true));
    // Out and in cancel out above, so one more turn shows that the wheel zooms.
    h.input_mut().events.extend(wheel(60.0, true));
    h.run_steps(20);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.step();
    if (h.state().views[0].zoom() - zoom).abs() < 1e-6 {
        return Err("the wheel did not zoom the document".into());
    }
    println!("zoom frame\t{time:.3}");
    settle(&mut h)?;

    if !h.state_mut().execute(&ctx, "edit.find") {
        return Err("Find did not open".into());
    }
    h.run_steps(6);
    let time = frames(&mut h, 60, |n| vec![egui::Event::Text(char::from(b'a' + (n % 26) as u8).to_string())]);
    let typed = h.state().views[0].find.as_ref().map_or(0, |find| find.query.chars().count());
    if typed < 50 {
        return Err(format!("only {typed} of the 60 letters arrived in the Find field"));
    }
    println!("typing frame\t{time:.3}");
    Ok(())
}
