//! The licence lock never shuts the owner out: an owner token keeps the program fully editable at any
//! date, while an ended trial puts it in read-only mode (so the test notices a gate that stopped asking).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use base64_licence::{Engine as _, engine::general_purpose::STANDARD};
use p256_licence::ecdsa::{Signature, SigningKey, signature::Signer};
use serde_json::{Value, json};
use waraq_licence::token::{b64url, format_day};
use waraq_licence::ui::{AppName, Gate};
use waraq_licence::{Config, Licence, Mode};

const DAY: i64 = 86_400;
/// 2026-12-15, noon UTC.
const NOW: i64 = 1_797_336_000;

fn key() -> SigningKey {
    SigningKey::from_slice(&[7u8; 32]).unwrap()
}

fn sign(payload: &Value) -> String {
    let body = b64url(payload.to_string().as_bytes());
    let sig: Signature = key().sign(body.as_bytes());
    format!("{body}.{}", b64url(&sig.to_bytes()))
}

/// A licence for the `pdf` program with its own data folder, a throw-away key and a clock.
fn licence(clock: &'static AtomicU64) -> Licence {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!("pdfwaraq-licence-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    let point = key().verifying_key().to_encoded_point(false);
    let mut cfg = Config::new("pdf", "0.0.0");
    cfg.data_dir = dir;
    // Nothing listens here: the test never talks to the real site.
    cfg.api_base = "http://127.0.0.1:9".into();
    cfg.public_key = STANDARD.encode(&point.as_bytes()[1..]);
    cfg.test_key = None;
    cfg.bypass = false;
    cfg.check_server_clock = false;
    cfg.clock = Arc::new(move || clock.load(Ordering::SeqCst) as i64);
    Licence::new(cfg)
}

fn token(l: &Licence, plan: Value, owner: bool) -> String {
    sign(&json!({
        "v": 1, "sub": "owner@example.com", "name": "Owner", "deviceId": l.device_id(),
        "products": { "pdf": plan }, "iat": NOW,
        "checkBy": if owner { Value::Null } else { json!(NOW + 30 * DAY) },
    }))
}

fn name() -> AppName {
    AppName::new("PDFWaraq", "وثائق ورق")
}

fn ended_trial(clock: &'static AtomicU64) -> Gate {
    let l = licence(clock);
    let t = token(&l, json!({"plan": "trial", "start": format_day(NOW / DAY - 40), "end": format_day(NOW / DAY - 10)}), false);
    assert!(l.accept(&t));
    Gate::with_licence(Arc::new(l), name())
}

/// The app as the host runs it, with `gate` as its licence and a document open.
fn app_with(gate: Gate) -> pdfwaraq_ui_egui::PdfWaraqApp {
    let mut app = crate::control::new_app();
    let ctx = egui::Context::default();
    app.open_bytes(&ctx, "doc.pdf", None, crate::support::fixtures::pdf_pages(2)).unwrap();
    take_gate(&mut app, gate);
    app
}

/// Gives the program `gate`, as the host does when it starts, without drawing its card.
fn take_gate(app: &mut pdfwaraq_ui_egui::PdfWaraqApp, gate: Gate) {
    app.install_gate(gate);
}

/// A trial with `left` days to go.
fn running_trial(clock: &'static AtomicU64, left: i64) -> Gate {
    let l = licence(clock);
    let t = token(&l, json!({"plan": "trial", "start": format_day(NOW / DAY - 5), "end": format_day(NOW / DAY + left)}), false);
    assert!(l.accept(&t));
    Gate::with_licence(Arc::new(l), name())
}

#[test]
fn the_owner_can_always_edit_and_save() {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let l = licence(&CLOCK);
    let t = token(&l, json!({"plan": "owner", "start": format_day(NOW / DAY), "end": null}), true);
    assert!(l.accept(&t), "the owner token is accepted");
    // Today, years later: never locked.
    for years in [0, 1, 5, 20] {
        CLOCK.store((NOW + years * 365 * DAY) as u64, Ordering::SeqCst);
        let s = l.evaluate();
        assert_eq!(s.mode, Mode::Full, "{years} years on");
        assert!(s.owner);
    }
    let gate = Gate::with_licence(Arc::new(l), name());
    assert!(gate.can_edit(), "the gate gives the owner full access");
    let mut app = app_with(gate);
    assert!(!app.licence_read_only);
    assert!(app.execute(&egui::Context::default(), "page.rotate"), "the owner edits");
}

#[test]
fn an_ended_plan_puts_a_normal_account_in_read_only_mode() {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let gate = ended_trial(&CLOCK);
    assert!(!gate.can_edit(), "an ended trial is read-only");
    let mut app = app_with(gate);
    assert!(app.licence_read_only);
    let ctx = egui::Context::default();
    assert!(!app.execute(&ctx, "page.rotate"), "editing is off");
    assert!(!app.execute(&ctx, "file.save"), "saving is off");
}

#[test]
fn a_running_trial_edits_and_saves() {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let mut app = app_with(running_trial(&CLOCK, 10));
    let ctx = egui::Context::default();
    assert!(!app.licence_read_only);
    assert!(app.execute(&ctx, "page.rotate"), "a trial edits");
    assert!(enabled(&app, "file.save") && enabled(&app, "sign.digital") && enabled(&app, "export.docx"));
}

#[test]
fn without_a_licence_the_program_only_reads() {
    let mut app = app_with(gate_for(Kind::Unsigned));
    let ctx = egui::Context::default();
    assert!(app.licence_read_only, "nobody has signed in");
    assert!(!app.execute(&ctx, "page.rotate"), "editing is off");
    assert!(!app.execute(&ctx, "file.save"), "saving is off");
    assert_only_reads(&app);
}

/// The commands that would change, make, convert or sign something are off, the reading ones on.
#[test]
fn an_ended_plan_closes_every_way_to_make_or_change_a_file() {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let mut app = app_with(ended_trial(&CLOCK));
    assert_only_reads(&app);
    // An edit made on the page itself doesn't pass through a command: the engine refuses it.
    let id = app.session.docs()[0].id;
    assert!(app.session.apply(id, pdfwaraq_engine::Edit::DeletePages { pages: vec![0] }).is_err(), "the engine refuses the change");
    let doc = app.session.get(id).unwrap();
    assert!(!doc.dirty && !doc.allows_modification() && !doc.allows_form_filling() && !doc.allows_annotation());
    assert!(doc.allows_printing() && doc.allows_copying(), "reading rights stay");
}

/// Work done before the plan ended is saved once; then the document is read-only for good.
#[test]
fn an_ended_plan_leaves_one_last_save_for_unsaved_work() {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let dir = std::env::temp_dir().join(format!("pdfwaraq-last-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("work.pdf");
    let original = crate::support::fixtures::pdf_pages(2);
    std::fs::write(&file, &original).unwrap();

    let mut app = crate::control::new_app();
    let ctx = egui::Context::default();
    app.open_bytes(&ctx, "work.pdf", Some(file.to_string_lossy().into_owned()), original.clone()).unwrap();
    take_gate(&mut app, running_trial(&CLOCK, 10));
    assert!(app.execute(&ctx, "page.rotate"), "edited during the trial");

    take_gate(&mut app, ended_trial(&CLOCK));
    assert!(!app.execute(&ctx, "page.rotate"), "no new edits");
    assert!(enabled(&app, "file.save"), "the work can still be saved");
    assert!(app.save_active(&ctx, pdfwaraq_ui_egui::SaveTarget::InPlace), "the last save is written");
    let saved = std::fs::read(&file).unwrap();
    assert_ne!(saved, original, "with the work in it");

    assert!(!enabled(&app, "file.save"), "then saving is off");
    assert!(!app.save_active(&ctx, pdfwaraq_ui_egui::SaveTarget::InPlace));
    assert!(!app.execute(&ctx, "page.rotate"));
    assert_eq!(std::fs::read(&file).unwrap(), saved, "nothing more is written");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Opening a picture or a text file makes a PDF, and so do the page menus and the dialogs opened by name:
/// none of them pass through a command, and none works after the plan ended.
#[test]
fn an_ended_plan_makes_no_pdf_from_another_file_or_from_its_pages() {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let ctx = egui::Context::default();
    // While the plan runs every one of these works, so the refusals below come from the lock.
    let mut app = app_with(running_trial(&CLOCK, 10));
    app.open_extract(&ctx);
    assert!(!app.dialogs.is_empty(), "Extract opens during the trial");
    app.open_bytes(&ctx, "notes.txt", None, b"a line".to_vec()).expect("a text file opens as a new PDF");
    assert!(app.session.extract(app.session.docs()[0].id, &[0]).is_ok());

    let mut app = app_with(ended_trial(&CLOCK));
    assert!(app.open_bytes(&ctx, "notes.txt", None, b"a line".to_vec()).is_err(), "no new PDF from a text file");
    assert_eq!(app.session.docs().len(), 1);
    app.open_extract(&ctx);
    app.open_split(&ctx, false);
    app.open_split(&ctx, true);
    assert!(app.dialogs.is_empty(), "the page menus' Extract and Split open nothing");
    for dialog in ["split", "action-wizard", "sign", "certify", "protect", "watermark", "export-image", "optimize", "recognize-text"] {
        assert!(app.set_option(&ctx, "dialog", dialog).is_err(), "`{dialog}` stays closed");
    }
    assert!(app.dialogs.is_empty() && app.sign_draft.is_none());
    app.set_option(&ctx, "dialog", "properties").expect("reading dialogs still open");

    let id = app.session.docs()[0].id;
    let bytes = Arc::new(crate::support::fixtures::pdf_pages(1));
    assert!(app.session.extract(id, &[0]).is_err());
    assert!(app.session.split_by_size(id, 1).is_err());
    assert!(app.session.combine(&[("a".into(), bytes.clone()), ("b".into(), bytes)]).is_err());
    assert!(app.session.create_from_text("t", "words").is_err());
    assert!(app.session.create_blank(200.0, 300.0, 1).is_err());
}

/// The one last save is for work that was there when the plan ended, not for a document opened later.
#[test]
fn a_document_opened_after_the_plan_ended_has_no_last_save() {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let ctx = egui::Context::default();
    let mut app = app_with(ended_trial(&CLOCK));
    app.open_bytes(&ctx, "later.pdf", None, crate::support::fixtures::pdf_pages(2)).expect("a PDF still opens for reading");
    let id = app.session.docs()[1].id;
    assert!(app.session.get(id).unwrap().licence_ended(), "locked as it opens, before a frame is drawn");
    assert!(app.session.apply(id, pdfwaraq_engine::Edit::DeletePages { pages: vec![0] }).is_err());
    assert!(!enabled(&app, "file.save") && !enabled(&app, "file.save_as"));
    assert!(!app.save_active(&ctx, pdfwaraq_ui_egui::SaveTarget::InPlace));
}

/// Work done after a renewal is safe too: if that plan ends in its turn, it gets a last save of its own.
#[test]
fn work_done_after_a_renewal_gets_its_own_last_save() {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let dir = std::env::temp_dir().join(format!("pdfwaraq-renewed-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("work.pdf");
    let original = crate::support::fixtures::pdf_pages(2);
    std::fs::write(&file, &original).unwrap();
    let mut app = crate::control::new_app();
    let ctx = egui::Context::default();
    app.open_bytes(&ctx, "work.pdf", Some(file.to_string_lossy().into_owned()), original).unwrap();
    for round in ["the first plan", "the renewed plan"] {
        take_gate(&mut app, running_trial(&CLOCK, 10));
        assert!(app.execute(&ctx, "page.rotate"), "{round}: edited");
        let before = std::fs::read(&file).unwrap();
        take_gate(&mut app, ended_trial(&CLOCK));
        assert!(app.save_active(&ctx, pdfwaraq_ui_egui::SaveTarget::InPlace), "{round}: its last save is written");
        assert_ne!(std::fs::read(&file).unwrap(), before, "{round}: with the work in it");
        assert!(!app.save_active(&ctx, pdfwaraq_ui_egui::SaveTarget::InPlace), "{round}: once");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn enabled(app: &pdfwaraq_ui_egui::PdfWaraqApp, id: &str) -> bool {
    app.command_runs(id)
}

fn assert_only_reads(app: &pdfwaraq_ui_egui::PdfWaraqApp) {
    for id in [
        "file.save", "file.save_as", "create.blank", "create.file", "create.images", "page.combine", "page.rotate", "sign.digital", "sign.certify",
        "optimize.reduce", "optimize.advanced", "export.docx", "export.image", "export.text", "standards.pdfa", "actions.wizard",
        "ocr.recognize_batch", "edit.bates_files", "a11y.autotag", "form.merge_data",
    ] {
        assert!(pdfwaraq_engine::commands::command(id).is_some(), "{id} is a command");
        assert!(!enabled(app, id), "{id} is off without a licence");
    }
    for id in ["file.open", "file.close", "file.properties", "file.summary", "print.dialog", "edit.find", "view.zoom.in", "view.next_page", "help.licence", "help.about"] {
        assert!(enabled(app, id), "{id} stays on");
    }
}

/// The licence states the design gate photographs.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Nobody has signed in.
    Unsigned,
    /// The owner: never locked.
    Owner,
    /// A trial that has ended.
    Ended,
}

/// A gate in the state `kind`, as the program would hold it.
pub(crate) fn gate_for(kind: Kind) -> Gate {
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    match kind {
        Kind::Ended => ended_trial(&CLOCK),
        Kind::Unsigned => Gate::with_licence(Arc::new(licence(&CLOCK)), name()),
        Kind::Owner => {
            let l = licence(&CLOCK);
            let t = token(&l, json!({"plan": "owner", "start": format_day(NOW / DAY), "end": null}), true);
            assert!(l.accept(&t));
            Gate::with_licence(Arc::new(l), name())
        }
    }
}

/// What a document's comments say.
fn comments(app: &pdfwaraq_ui_egui::PdfWaraqApp) -> Vec<String> {
    let doc = app.session.get(app.views[0].id).unwrap();
    doc.info.annotations.iter().filter_map(|a| a.contents.clone()).collect()
}

/// The plan ends while the program is open, in the frames as they run: dialogs close, what was being
/// written is in the document, and the last save writes it.
#[test]
fn a_plan_that_ends_while_working_closes_dialogs_and_keeps_what_was_typed() {
    use pdfwaraq_ui_egui::comments::{Composer, ComposerKind};
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let dir = std::env::temp_dir().join(format!("pdfwaraq-ending-plan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("work.pdf");
    let original = crate::support::fixtures::pdf_pages(2);
    std::fs::write(&file, &original).unwrap();
    let (path, bytes) = (file.to_string_lossy().into_owned(), original.clone());
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "work.pdf", Some(path), bytes).unwrap();
        app.install_gate(running_trial(&CLOCK, 10));
        app
    });
    h.run_steps(4);
    let ctx = h.ctx.clone();
    h.state_mut().open_extract(&ctx);
    let note = Composer { page: 0, at: [60.0, 200.0], kind: ComposerKind::Note, text: "Check the total".into(), focus: false };
    h.state_mut().views[0].session.comments.composer = Some(note);
    h.run_steps(2);
    assert!(!h.state().licence_read_only && !h.state().dialogs.is_empty());
    assert!(comments(h.state()).is_empty(), "not posted yet");

    h.state_mut().gate = Some(ended_trial(&CLOCK));
    h.run_steps(4);
    assert!(h.state().licence_read_only, "locked");
    assert!(h.state().dialogs.is_empty(), "the dialog that makes a file is closed");
    assert_eq!(comments(h.state()), ["Check the total"], "the comment is in the document");
    assert!(h.state().views[0].session.comments.composer.is_none());
    assert!(!h.state_mut().execute(&ctx, "page.rotate"), "nothing more is edited");
    assert!(h.state_mut().save_active(&ctx, pdfwaraq_ui_egui::SaveTarget::InPlace), "the last save");
    assert_ne!(std::fs::read(&file).unwrap(), original);
    assert!(!h.state_mut().save_active(&ctx, pdfwaraq_ui_egui::SaveTarget::InPlace), "once");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Text being added to a page, text added before and being retyped, and a comment written in the
/// panel: all of it is in the document when the lock closes.
#[test]
fn text_and_comments_being_written_go_into_the_last_save() {
    use pdfwaraq_engine::{AddedContent, AddedText, Edit};
    static CLOCK: AtomicU64 = AtomicU64::new(NOW as u64);
    let ctx = egui::Context::default();
    let texts = |app: &pdfwaraq_ui_egui::PdfWaraqApp| -> Vec<String> {
        let doc = app.session.get(app.views[0].id).unwrap();
        doc.added().iter().filter_map(|a| if let AddedContent::Text(t) = &a.content { Some(t.text.clone()) } else { None }).collect()
    };
    let end = |app: &mut pdfwaraq_ui_egui::PdfWaraqApp| {
        app.finish_open_work(&ctx);
        take_gate(app, ended_trial(&CLOCK));
        assert!(enabled(app, "file.save"), "there is a last save");
    };
    let rect = [40.0, 195.0, 140.0, 210.0];

    let mut app = app_with(running_trial(&CLOCK, 10));
    app.views[0].session.content.draft = Some(pdfwaraq_ui_egui::TextDraft::new(0, None, rect, "New words".into(), Default::default()));
    app.views[0].session.comments.panel.new_comment = "From the panel".into();
    end(&mut app);
    assert_eq!(texts(&app), ["New words"]);
    assert_eq!(comments(&app), ["From the panel"]);
    assert!(app.views[0].session.content.draft.is_none() && app.views[0].session.comments.panel.new_comment.is_empty());

    let mut app = app_with(running_trial(&CLOCK, 10));
    let before = AddedText { rect, text: "Before".into(), ..Default::default() };
    assert!(app.apply_edit(&ctx, Edit::AddText { page: 0, text: before.clone() }));
    app.views[0].session.content.draft = Some(pdfwaraq_ui_egui::TextDraft::new(0, Some(0), rect, "After".into(), before));
    end(&mut app);
    assert_eq!(texts(&app), ["After"]);
}
