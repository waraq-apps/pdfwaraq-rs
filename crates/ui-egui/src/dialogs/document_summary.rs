//! Summarize document: the document's most important sentences with its dates, amounts, deadlines
//! and headings ([`pdfwaraq_engine::doc_summary`]). The text is read once on the host's job queue;
//! a change of the options picks again from it, and closing the dialog drops the queue. The summary
//! can be copied, saved as text or made into a new PDF.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use waraq::host::{PickRequest, Wake, WriteIntent};
use waraq::host::queue::{Cancel, JobQueue, Priority, QueueOptions};
use waraq::theme::variant::Tone;
use waraq::ui::choice::{Checkbox, Segmented};
use waraq::ui::contract::{Bind, Entry, Props as _, Scroll, Show as _, ShowContainer as _};
use waraq::ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use waraq::ui::display::{Shade, Spinner, Text};
use waraq::ui::form::Field;
use waraq::ui::layout_components::{Row, Stack};
use waraq::ui::notices::{Notice, NoticeLayout};
use waraq::ui::sections::{DialogRole, FooterButton};
use waraq::ui::style::TypeRole;
use waraq::ui::text::SelectableText;
use egui::Ui;
use pdfwaraq_engine::{
    DocId,
    doc_summary::{self, DocumentText, Length, Options, Summary},
    export::ExportSource,
};

use crate::PdfWaraqApp;

/// The document snapshot whose text was read.
type Snapshot = (DocId, u64);
type Made = Result<(Arc<DocumentText>, Summary), String>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    CreatePdf,
    Copy,
    SaveText,
    Close,
}

/// Summarize document, owned by the dialog host.
pub(crate) struct SummaryDialog {
    id: DialogId,
    options: Options,
    /// What the running or finished summary is of.
    key: Option<(Snapshot, Options)>,
    /// The text read for a snapshot, kept while only the options change.
    text: Option<(Snapshot, Arc<DocumentText>)>,
    queue: JobQueue<u64, Made>,
    /// The serial of the job for `key`; a result of any other serial is stale.
    serial: u64,
    wake: Wake,
    /// Pages the running job has read.
    done: Arc<AtomicUsize>,
    shown: Option<Result<Summary, String>>,
    /// `shown` is the summary of the last options, on screen until the new one arrives.
    stale: bool,
    /// The licence has ended: the summary can be read and copied, not written to a file.
    locked: bool,
    /// The button pressed since the last pass.
    pressed: Option<Action>,
}

impl SummaryDialog {
    fn new(options: Options, queue: JobQueue<u64, Made>, wake: Wake) -> Self {
        SummaryDialog {
            id: dialog_id("document-summary"),
            options,
            key: None,
            text: None,
            queue,
            serial: 0,
            wake,
            done: Arc::new(AtomicUsize::new(0)),
            shown: None,
            stale: false,
            locked: false,
            pressed: None,
        }
    }

    /// The summary of the chosen options, once it is made.
    fn summary(&self) -> Option<&Summary> {
        if self.stale { None } else { self.shown.as_ref().and_then(|shown| shown.as_ref().ok()) }
    }

    /// Shows `message` in place of a summary and cancels any running job.
    fn refuse(&mut self, message: String) {
        self.queue.reprioritize(|_, _| None);
        self.key = None;
        self.stale = false;
        self.shown = Some(Err(message));
    }

    /// Starts a job when `snapshot` or the options are not the ones summarized, cancelling the old one, and takes
    /// the result that arrived for the current job.
    fn update(&mut self, name: &str, snapshot: Snapshot, source: impl FnOnce() -> ExportSource) {
        let options = self.options;
        if self.key != Some((snapshot, options)) {
            self.queue.reprioritize(|_, _| None);
            // With other options the summary stays until the new one is there: without it the dialog would shrink
            // and move, and the next click would miss its option.
            self.stale = self.key.is_some_and(|(of, _)| of == snapshot) && matches!(self.shown, Some(Ok(_)));
            if !self.stale {
                self.shown = None;
            }
            self.key = Some((snapshot, options));
            self.serial += 1;
            let read = self.text.as_ref().filter(|(of, _)| *of == snapshot).map(|(_, text)| text.clone());
            let source = if read.is_none() { Some(source()) } else { None };
            let done = Arc::new(AtomicUsize::new(0));
            self.done = done.clone();
            let (name, wake) = (name.to_string(), self.wake.clone());
            self.queue.submit(self.serial, Priority::VISIBLE, move |cancel: &Cancel| {
                let text = match (read, source) {
                    (Some(text), _) => text,
                    (None, Some(source)) => Arc::new(doc_summary::read(&name, source, |n| {
                        done.store(n, Ordering::Relaxed);
                        wake.wake();
                        !cancel.is_cancelled()
                    })?),
                    (None, None) => return Err("the document could not be read".into()),
                };
                let summary = doc_summary::summarize(&text, options);
                Ok((text, summary))
            });
        }
        while let Some(finished) = self.queue.try_recv() {
            if finished.key != self.serial {
                continue;
            }
            self.stale = false;
            self.shown = Some(finished.result.map(|(text, summary)| {
                self.text = Some((snapshot, text));
                summary
            }));
        }
    }

    fn body(&mut self, ui: &mut Ui) {
        // A document that can't be summarized has nothing to choose.
        if self.key.is_none()
            && let Some(Err(error)) = &self.shown
        {
            Text::new(error.clone()).show(ui);
            return;
        }
        let o = &mut self.options;
        let lengths = Length::ALL.map(|length| Entry::new(length, length_name(length)));
        Field::new(tl!("Summary length")).show(ui, |ui, _| {
            if let Some(length) = Segmented::new(tl!("Summary length"), Bind::given(o.length), &lengths).show(ui).value() {
                o.length = *length;
            }
        });
        Row::new().wrap(true).show(ui, |ui, _| {
            Checkbox::new(Bind::bound(&mut o.facts)).label(tl!("Key facts")).show(ui);
            Checkbox::new(Bind::bound(&mut o.headings)).label(tl!("Main headings")).show(ui);
            Checkbox::new(Bind::bound(&mut o.keywords)).label(tl!("Keywords")).show(ui);
            Checkbox::new(Bind::bound(&mut o.pages)).label(tl!("Page by page")).show(ui);
        });
        let empty_pages = self.text.as_ref().map_or(0, |(_, text)| text.pages_without_text());
        match &self.shown {
            Some(Ok(summary)) => {
                if empty_pages > 0 {
                    Text::new(tl!("Some pages have no text. Recognize text (OCR) first to include scanned pages.")).show(ui);
                }
                Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
                    for section in &summary.sections {
                        Text::new(section.title).role(TypeRole::BodyStrong).show(ui);
                        let lines = section.lines.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
                        SelectableText::new(section.title, &lines).multiline().show(ui);
                    }
                });
            }
            Some(Err(error)) => {
                Notice::new(Tone::Bad, error.clone()).layout(NoticeLayout::Inline).show(ui);
            }
            None => {
                Row::new().show(ui, |ui, _| {
                    Spinner::new().show(ui);
                    let n = self.done.load(Ordering::Relaxed);
                    Text::new(crate::i18n::fmt(tl!("Reading the document… {n} pages read"), &[("n", &n.to_string())])).show(ui);
                });
            }
        }
        Text::new(tl!("The sentences are taken from the document itself. Nothing leaves this computer."))
            .role(TypeRole::Caption)
            .shade(Shade::Muted)
            .show(ui);
    }

    /// The footer's buttons, in the order their picks are numbered.
    fn buttons(&self) -> [(Action, FooterButton); 4] {
        // A scan without text has a summary that only says so.
        let ready = self.summary().is_some() && self.text.as_ref().is_some_and(|(_, text)| !text.is_empty());
        let writes = |label: &'static str, role: DialogRole| {
            let button = FooterButton::new(label, role).stays_open(true).enabled(ready && !self.locked);
            if self.locked { button.disabled_reason(tl!("Your licence has ended. Renew it to edit and save.")) } else { button }
        };
        [
            (Action::CreatePdf, writes(tl!("Create PDF"), DialogRole::Accept)),
            (Action::Copy, FooterButton::new(tl!("Copy"), DialogRole::Other).stays_open(true).enabled(ready)),
            (Action::SaveText, writes(tl!("Save as text…"), DialogRole::Other)),
            (Action::Close, FooterButton::new(tl!("Close"), DialogRole::Cancel)),
        ]
    }
}

fn length_name(length: Length) -> &'static str {
    match length {
        Length::Short => tl!("Short (5 sentences)"),
        Length::Medium => tl!("Medium (10 sentences)"),
        Length::Long => tl!("Long (20 sentences)"),
    }
}

impl StackDialog for SummaryDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let actions = self.buttons();
        let buttons: Vec<FooterButton> = actions.iter().map(|(_, button)| button.clone()).collect();
        let shown = Dialog::new(tl!("Summarize document")).roomy(true).buttons(buttons).show(ui, |ui, _| self.body(ui));
        if let Some((action, _)) = shown.output.picked.and_then(|at| actions.get(at)) {
            self.pressed = Some(*action);
        }
        shown.output.closed.map(|_| DialogResult::Cancel)
    }
}

impl PdfWaraqApp {
    /// Opens Summarize document on the options the last one left, with its own one-lane queue on the host's jobs.
    pub(crate) fn open_document_summary(&mut self) {
        let wake = self.wake.clone();
        let options = QueueOptions { lanes: 1, name: "document-summary", ..QueueOptions::default() };
        let queue = JobQueue::new(self.host.jobs_shared().clone(), wake.clone(), options);
        let dialog = SummaryDialog::new(self.document_summary_options, queue, wake);
        crate::dialogs::host::open(self, dialog);
    }

    /// Feeds the open Summarize document dialog the active document, takes the summary and does what its buttons ask.
    pub(crate) fn document_summary_pass(&mut self, ctx: &egui::Context) {
        let Some(options) = self.dialogs.get::<SummaryDialog>().map(|d| d.options) else { return };
        self.document_summary_options = options;
        let Some(doc) = self.active_ids().and_then(|(_, id)| self.session.get(id)) else {
            self.dialogs.cancel::<SummaryDialog>(ctx);
            return;
        };
        let Some(dialog) = self.dialogs.get_mut::<SummaryDialog>() else { return };
        dialog.locked = self.licence_read_only;
        if let Err(error) = doc.check_copying() {
            dialog.refuse(error.to_string());
            return;
        }
        dialog.update(&doc.name, (doc.id, doc.edit_generation()), || doc.export_source());
        let Some((action, summary)) = dialog.pressed.take().zip(dialog.summary().cloned()) else { return };
        let stem = summary.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_string();
        match action {
            Action::CreatePdf => self.create_summary_pdf(ctx, &stem, &summary),
            Action::Copy => {
                if self.put_text(&summary.plain_text()) {
                    self.notify_tr("Copied the summary");
                }
            }
            Action::SaveText => self.save_summary_text(&stem, summary.plain_text()),
            Action::Close => {}
        }
    }

    /// The summary as a new unsaved document, shown in place of the dialog.
    fn create_summary_pdf(&mut self, ctx: &egui::Context, stem: &str, summary: &Summary) {
        if self.licence_refuses() {
            return;
        }
        match self.session.create_summary(summary) {
            Ok(bytes) => {
                self.dialogs.cancel::<SummaryDialog>(ctx);
                self.open_created(&format!("{stem}-summary.pdf"), bytes, "Created the summary");
            }
            Err(e) => self.notify_fmt("Couldn't create the summary: {e}", &[("e", &e.to_string())]),
        }
    }

    fn save_summary_text(&mut self, stem: &str, text: String) {
        if self.licence_refuses() {
            return;
        }
        let request = PickRequest::save("export.summary").filter("TXT", &["txt"]).file_name(format!("{stem}-summary.txt"));
        self.pick_file(request, None, move |app, _, picked| {
            let Some(path) = picked.first_path() else { return };
            // The licence can end while the place is being chosen.
            if app.licence_refuses() {
                return;
            }
            let shown = path.display().to_string();
            match app.host.files().write(&path, text.as_bytes(), WriteIntent::SaveAs) {
                Ok(_) => app.notify_fmt("Exported to {path}", &[("path", &shown)]),
                Err(e) => app.notify_fmt("Couldn't write {name}: {e}", &[("name", &shown), ("e", &e.to_string())]),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialogs::word_count_ui::tests::app_on;
    use waraq::host::ManualJobs;
    use egui::accesskit::Role;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    const TEXT: &str = "The contractor shall complete the parking building in Riyadh within 18 months. \
        The closing date for submission is 12 January 2027. The contract price of the building is SAR 45,000,000.";

    /// The open dialog over a document of `text`, with its summary made.
    fn open_on(jobs: &Arc<ManualJobs>, text: &str) -> Harness<'static, PdfWaraqApp> {
        let bytes = pdfwaraq_engine::Session::new().create_from_text("Tender", text).unwrap();
        let build_jobs = jobs.clone();
        let mut h = Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(move |cc| {
            crate::PdfWaraqApp::install_runtime(&cc.egui_ctx);
            let mut app = app_on(build_jobs);
            app.set_option(&cc.egui_ctx, "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "tender.pdf", None, bytes.as_ref().clone()).unwrap();
            app.run_command(&cc.egui_ctx, "file.summary");
            app
        });
        settle(&mut h, jobs);
        h
    }

    /// One frame submits the job, it runs, and the next frames take its result.
    fn settle(h: &mut Harness<'_, PdfWaraqApp>, jobs: &ManualJobs) {
        h.run_steps(1);
        jobs.run_all();
        h.run_steps(2);
    }

    fn summary(h: &Harness<'_, PdfWaraqApp>) -> Summary {
        h.state().dialogs.get::<SummaryDialog>().and_then(SummaryDialog::summary).cloned().expect("the summary is made")
    }

    fn titles(h: &Harness<'_, PdfWaraqApp>) -> Vec<&'static str> {
        summary(h).sections.iter().map(|s| s.title).collect()
    }

    #[test]
    fn the_document_summary_follows_its_options_and_becomes_a_pdf() {
        let jobs = Arc::new(ManualJobs::new());
        let mut h = open_on(&jobs, TEXT);
        assert!(titles(&h).contains(&"Key facts"), "{:?}", titles(&h));
        assert!(!titles(&h).contains(&"Page by page"));
        h.get_by_role_and_label(Role::CheckBox, "Key facts").click();
        h.get_by_role_and_label(Role::CheckBox, "Page by page").click();
        h.run_steps(1);
        settle(&mut h, &jobs);
        assert!(!titles(&h).contains(&"Key facts"), "{:?}", titles(&h));
        assert!(titles(&h).contains(&"Page by page"));
        let before = h.state().session.docs().len();
        h.get_by_role_and_label(Role::Button, "Create PDF").click();
        h.run_steps(3);
        assert_eq!(h.state().session.docs().len(), before + 1, "the summary opens as a document");
        assert!(h.state().dialogs.get::<SummaryDialog>().is_none(), "the dialog gives way to it");
        assert!(h.state().session.docs().last().is_some_and(|d| d.name == "tender-summary.pdf"));
        let ctx = h.ctx.clone();
        h.state_mut().run_command(&ctx, "file.summary");
        h.run_steps(1);
        assert!(!h.state().document_summary_options.facts, "the options are kept");
    }

    #[test]
    fn after_the_licence_ended_a_summary_is_read_not_written() {
        let jobs = Arc::new(ManualJobs::new());
        let mut h = open_on(&jobs, TEXT);
        h.state_mut().set_licence_read_only(true);
        h.run_steps(2);
        let before = h.state().session.docs().len();
        let made = summary(&h);
        for button in ["Create PDF", "Save as text…"] {
            assert!(h.get_by_role_and_label(Role::Button, button).accesskit_node().is_disabled(), "{button} is off");
        }
        let ctx = h.ctx.clone();
        h.state_mut().create_summary_pdf(&ctx, "tender", &made);
        assert_eq!(h.state().session.docs().len(), before, "nothing is made whichever way it is asked");
        assert!(!h.get_by_role_and_label(Role::Button, "Copy").accesskit_node().is_disabled(), "copying stays");
    }

    #[test]
    fn a_document_without_text_asks_for_recognition() {
        let jobs = Arc::new(ManualJobs::new());
        let h = open_on(&jobs, " ");
        assert!(h.query_by_label_contains("Recognize text (OCR) first").is_some());
        assert!(h.get_by_role_and_label(Role::Button, "Create PDF").accesskit_node().is_disabled());
    }
}
