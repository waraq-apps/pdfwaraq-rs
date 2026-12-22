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
    app.licence_read_only = gate.is_read_only();
    app.gate = Some(gate);
    app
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
