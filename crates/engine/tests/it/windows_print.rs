//! Printing through the real Windows spooler, on the build machine: the fixed PDFs in `bench/pdfs`
//! go to a printer whose port is a file, by the calls the Print dialog makes (`print_pdf`,
//! `spooler_copy`, `submit_with_progress`), and `ci/print-check/check-pdf.py` compares what the
//! printer made with what was sent. Run by `.github/workflows/print-proof.yml`, which adds the
//! printer and names it in `WARAQ_CI_PRINTER` and its file in `WARAQ_CI_PRINT_FILE`.

use pdfwaraq_engine::print::{self, spool};
use pdfwaraq_engine::{Session, spooler::spooler_copy};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const A4: (f64, f64) = (595.28, 841.89);

struct Case {
    file: &'static str,
    label: &'static str,
    arabic: bool,
    grey: bool,
}

const CASES: [Case; 6] = [
    Case { file: "ar_doc", label: "Arabic document, three pages", arabic: true, grey: false },
    Case { file: "ar_qa", label: "Arabic page from another program", arabic: true, grey: false },
    Case { file: "mixed_ar_en", label: "Arabic and English page", arabic: true, grey: false },
    Case { file: "a3_landscape", label: "A3 landscape pages on A4", arabic: false, grey: false },
    Case { file: "scanned_en", label: "scanned pages", arabic: false, grey: false },
    Case { file: "ar_doc", label: "Arabic document in grayscale", arabic: true, grey: true },
];

#[test]
#[ignore = "prints to the build machine's file printer; run by print-proof.yml"]
fn the_print_dialogs_calls_print_every_page_through_the_windows_spooler() {
    let printer = std::env::var("WARAQ_CI_PRINTER").expect("setup-file-printer.ps1 names the printer");
    let out = PathBuf::from(std::env::var_os("WARAQ_CI_PRINT_FILE").expect("setup-file-printer.ps1 names its file"));
    let manifest = PathBuf::from(std::env::var_os("WARAQ_PRINT_MANIFEST").expect("the workflow names the manifest"));
    let kept = manifest.parent().expect("the manifest is in a folder").to_path_buf();
    assert!(spool::printers().iter().any(|p| p.name == printer), "the Print dialog lists {printer}");

    let mut entries = Vec::new();
    for (at, case) in CASES.iter().enumerate() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/pdfs").join(format!("{}.pdf", case.file));
        let mut session = Session::new();
        let id = session.open(case.label, None, Arc::new(std::fs::read(&source).unwrap()), None).unwrap();
        let sizes: Vec<(f64, f64)> =
            session.get(id).unwrap().info.pages.iter().map(|p| (f64::from(p.width), f64::from(p.height))).collect();
        let settings = print::Settings {
            pages: (0..sizes.len()).collect(),
            paper: A4,
            orientation: print::Orientation::Auto,
            layout: print::Layout::default(),
            content: print::Content::default(),
            crops: Vec::new(),
            raster: None,
            area: None,
        };
        let sheets = print::layout(&sizes, &settings).unwrap();
        assert_eq!(sheets.len(), sizes.len(), "{}: one sheet for each page", case.label);

        let mut job = spool::Job {
            printer: Some(printer.clone()),
            copies: 1,
            collate: true,
            scaling: spool::Scaling::Exact,
            grayscale: case.grey,
            title: case.label.to_owned(),
            options: vec![print::paper_media_option(Some("A4"), A4)],
            ..spool::Job::default()
        };
        let bytes = session.print_pdf(id, &settings).unwrap();
        let bytes = spooler_copy(bytes, &mut job, spool::gdi_driver(&printer));
        let _ = std::fs::remove_file(&out);
        let mut reached = (0, 0);
        let answer = spool::submit_with_progress(&bytes, &job, &mut |sent, all| reached = (sent, all))
            .unwrap_or_else(|e| panic!("{}: the spooler refused the job: {e}", case.label));
        println!("PRINT: {}: {answer}; {} of {} sheets reached the spooler", case.label, reached.0, reached.1);
        assert_eq!(reached, (sheets.len(), sheets.len()), "{}: every sheet reached the spooler", case.label);

        let sent = kept.join(format!("{at}-{}-sent.pdf", case.file));
        let printed = kept.join(format!("{at}-{}-printed.pdf", case.file));
        std::fs::write(&sent, &bytes).unwrap();
        std::fs::write(&printed, finished(&out)).unwrap();
        let size = sheets[0].size;
        for (what, file, from) in [("sent", &sent, None), ("printed", &printed, Some(&sent))] {
            let from = from.map_or(String::new(), |p| format!(r#", "source": {:?}"#, p.to_string_lossy()));
            entries.push(format!(
                r#"{{"label": "{} ({what})", "file": {:?}, "pages": {}, "page_size": [{}, {}], "arabic": {}{from}}}"#,
                case.label,
                file.to_string_lossy(),
                sheets.len(),
                size.0,
                size.1,
                case.arabic,
            ));
        }
    }
    std::fs::write(&manifest, format!("{{\"entries\": [\n{}\n]}}\n", entries.join(",\n"))).unwrap();
}

/// The PDF the file printer wrote, once it is whole: the driver writes it after the job was taken.
fn finished(out: &Path) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut last = 0;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let bytes = std::fs::read(out).unwrap_or_default();
        if !bytes.is_empty() && bytes.len() == last && bytes.trim_ascii_end().ends_with(b"%%EOF") {
            return bytes;
        }
        last = bytes.len();
        assert!(Instant::now() < deadline, "the printer wrote no finished file in 3 minutes ({last} bytes)");
    }
}
