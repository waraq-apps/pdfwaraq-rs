/// An app on the default host with test services: no wake-ups, no autosave folder, the GitHub update
/// source, a fresh intake and an inline watch (as `tests/it/control.rs`' `new_app`).
pub fn new_app() -> pdfwaraq_ui_egui::PdfWaraqApp {
    use waraq::host::{AppInfo, Host, Wake};
    use waraq::platform::clipboard::{Clipboard, SystemClipboard};
    use waraq::platform::open::FileIntake;
    use waraq::platform::watch::FileWatch;
    let host = Host::builder(AppInfo { id: "pdfwaraq", name: "PDFWaraq", version: "test" }).build();
    let services = pdfwaraq_ui_egui::AppServices::new(
        Wake::none(),
        Clipboard::new(SystemClipboard::new()),
        None,
        None,
        FileIntake::new(Wake::none()).0,
        FileWatch::new(Wake::none()).inline(),
    );
    pdfwaraq_ui_egui::PdfWaraqApp::with_host(std::sync::Arc::new(host), services)
}
