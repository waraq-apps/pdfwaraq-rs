//! Windows only: embed version info (VERSIONINFO) into `pdfwaraq-cli.exe`, so Explorer's
//! Details tab, `(Get-Item pdfwaraq-cli.exe).VersionInfo` and inventory tools can read the version
//! and publisher, as they can for `pdfwaraq.exe` (`apps/pdfwaraq/build.rs`).
//!
//! On every other target this does nothing. A missing resource compiler is a warning, so a
//! cross-compile from macOS or Linux still links, unless `PDFWARAQ_REQUIRE_WINRES=1` turns it
//! into an error (for release builds).

/// The in-box DLLs only printing uses (Windows.Data.Pdf draws the job, prntvpt reads the
/// driver's print capabilities). Trimmed Windows installations (NTLite) can lack them, and a
/// load-time import of a missing DLL stops the program before `main` (#2630). Delay-loaded, they
/// load on the first print; `pdfwaraq_print::spool` checks they exist before calling in.
/// Same list in `apps/pdfwaraq{,-cli}/build.rs`, `crates/print/build.rs` and `crates/print/src/spool.rs`.
const DELAY_LOADED: [&str; 2] = ["windows.data.pdf.dll", "prntvpt.dll"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=PDFWARAQ_REQUIRE_WINRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for dll in DELAY_LOADED {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}");
        }
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    let mut res = winresource::WindowsResource::new();
    res.set("ProductName", "PDFWaraq")
        .set("FileDescription", "PDFWaraq command-line tool")
        .set("CompanyName", "Waraq")
        .set("LegalCopyright", "Copyright (c) 2026 Waraq Software. MIT OR Apache-2.0; see the licenses folder.")
        .set("OriginalFilename", "pdfwaraq-cli.exe")
        .set("InternalName", "pdfwaraq-cli");
    if let Err(e) = res.compile() {
        if std::env::var_os("PDFWARAQ_REQUIRE_WINRES").is_some() {
            println!("cargo::error=embedding Windows resources failed: {e}");
            return;
        }
        println!("cargo:warning=pdfwaraq-cli.exe built without version resources: {e}");
    }
}
