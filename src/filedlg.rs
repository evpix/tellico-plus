// SPDX-License-Identifier: GPL-2.0-or-later
//! Native file dialogs on a BACKGROUND thread.
//!
//! The synchronous `rfd` dialogs block the UI thread: on Linux the
//! xdg-desktop-portal request can take seconds or hang (no portal
//! daemon, slow DBus), which froze the whole program whenever a
//! dialog was opened from a keyboard shortcut (Ctrl+O / Ctrl+S) or a
//! menu item. Every dialog now runs on its own thread; the result is
//! polled on the next frame and routed back by
//! [`FileDialogRequest`].

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// What the dialog is for and how its result must be applied.
#[derive(Clone, Debug, PartialEq)]
pub enum FileDialogRequest {
    /// Pick an existing `.tc`/`.xml` collection (Ctrl+O, menu,
    /// toolbar Открыть).
    OpenCollection,
    /// Save-as dialog for the collection (Ctrl+S with no file name,
    /// Сохранить как…).
    SaveCollectionAs { file_name: Option<String> },
    /// The export dialog: pick the output file for the chosen format.
    ExportCollection { format: String },
    /// The import dialog: pick the input file.
    ImportFile { format: String },
    /// The import dialog: pick the input directory (Alexandria/audio).
    ImportDirectory { format: String },
    /// Print dialog → Save as PDF.
    SavePdf,
    /// Report dialog → save the built chart as an image (этап 36).
    SaveChart { format: String },
    /// Pick a cover/any image for the entry editor field `field`.
    PickImage { field: String },
}

/// The export file name decides: with NO extension the default one
/// of the chosen export format is APPENDED; with an extension
/// written, the path stays EXACTLY as written — nothing is appended
/// or replaced («file.txt» stays «file.txt» even for a CSV export).
pub fn with_default_extension(p: &std::path::Path, format: &str) -> std::path::PathBuf {
    let default_ext = match format {
        "CSV" => Some("csv"),
        "HTML" => Some("html"),
        "Text" => Some("txt"),
        "XML" => Some("xml"),
        "Bibtex" => Some("bib"),
        "Bibtexml" => Some("xml"),
        // этап 35: the PDF export and the first save of a Tellico+
        // file append their extension when the user did not type one
        "PDF" => Some("pdf"),
        "Tellico+" => Some("tp"),
        // этап 36: the saved chart image formats
        "PNG" => Some("png"),
        "JPEG" => Some("jpg"),
        "BMP" => Some("bmp"),
        _ => None,
    };
    let mut path = p.to_path_buf();
    if path.extension().is_none() {
        if let Some(ext) = default_ext {
            let mut name = path.into_os_string();
            name.push(".");
            name.push(ext);
            path = std::path::PathBuf::from(name);
        }
    }
    path
}

/// Outcome of a background dialog: `Pending` while the thread runs,
/// `Done(None)` when the user cancelled.
#[derive(Debug)]
pub enum FileDialogOutcome {
    Pending,
    Done(Option<PathBuf>),
}

/// A dialog that runs on a background thread.
pub struct PendingFileDialog {
    pub request: FileDialogRequest,
    result: Arc<Mutex<FileDialogOutcome>>,
}

impl PendingFileDialog {
    /// Non-blocking poll: `None` while the dialog is still open,
    /// `Some(None)` when it finished with a cancel.
    pub fn poll(&self) -> Option<Option<PathBuf>> {
        match self.result.lock() {
            Ok(guard) => match &*guard {
                FileDialogOutcome::Pending => None,
                FileDialogOutcome::Done(p) => Some(p.clone()),
            },
            Err(_) => Some(None), // poisoned — treat as cancel
        }
    }
}

/// The file-type filter for an import format (shared by the dialog
/// UI and the background thread).
pub fn import_filter(format: &str) -> (&'static str, Vec<&'static str>) {
    match format {
        "Tellico" => ("Tellico files", vec!["tc", "xml"]),
        "CSV" => ("CSV", vec!["csv"]),
        "Bibtex" => ("Bibtex", vec!["bib", "txt"]),
        "RIS" => ("RIS", vec!["ris", "txt"]),
        "CIW (Web of Science)" => ("CIW", vec!["ciw", "txt"]),
        _ => ("All files", vec![]),
    }
}

/// Run a dialog on a background thread. `ctx.request_repaint()` wakes
/// the UI thread when the dialog closes.
pub fn spawn(ctx: &eframe::egui::Context, request: FileDialogRequest) -> PendingFileDialog {
    let result: Arc<Mutex<FileDialogOutcome>> =
        Arc::new(Mutex::new(FileDialogOutcome::Pending));
    let shared = result.clone();
    let ctx2 = ctx.clone();
    let thread_request = request.clone();
    std::thread::spawn(move || {
        let picked = run(&thread_request);
        if let Ok(mut guard) = shared.lock() {
            *guard = FileDialogOutcome::Done(picked);
        }
        // wakes eframe so the result is applied on the next frame
        ctx2.request_repaint();
    });
    PendingFileDialog { request, result }
}

/// The blocking rfd call — runs on the background thread only.
fn run(request: &FileDialogRequest) -> Option<PathBuf> {
    let dlg = rfd::FileDialog::new();
    match request {
        FileDialogRequest::OpenCollection => dlg
            .add_filter("Tellico+ files", &["tp"])
            .add_filter("Tellico files", &["tc", "xml"])
            .pick_file(),
        FileDialogRequest::SaveCollectionAs { file_name } => {
            // the new .tp format first (этап 34); the legacy Tellico
            // formats stay available for an explicit choice — then
            // ONLY the active collection is written
            let mut d = dlg
                .add_filter("Tellico+ files", &["tp"])
                .add_filter("Tellico files", &["tc", "xml"]);
            if let Some(name) = file_name {
                // an imported .tc/.xml saves as a .tp sibling — offer
                // the converted name by default
                let n = if name.to_lowercase().ends_with(".tc")
                    || name.to_lowercase().ends_with(".xml")
                {
                    format!(
                        "{}.tp",
                        name.trim_end_matches(".tc").trim_end_matches(".xml")
                    )
                } else {
                    name.clone()
                };
                d = d.set_file_name(n);
            }
            d.save_file()
        }
        FileDialogRequest::ExportCollection { format } => {
            let d = match format.as_str() {
                "CSV" => dlg.add_filter("CSV", &["csv"]),
                "HTML" => dlg.add_filter("HTML", &["html", "htm"]),
                "Text" => dlg.add_filter("Text", &["txt"]),
                "XML" => dlg.add_filter("XML", &["xml"]),
                "Bibtex" => dlg.add_filter("Bibtex", &["bib"]),
                "Bibtexml" => dlg.add_filter("Bibtexml", &["xml"]),
                _ => dlg,
            };
            d.save_file()
        }
        FileDialogRequest::ImportFile { format } => {
            let (name, exts) = import_filter(format);
            let d = dlg.set_title(crate::i18n::t("Файл импорта"));
            if exts.is_empty() {
                d.pick_file()
            } else {
                d.add_filter(name, &exts).pick_file()
            }
        }
        FileDialogRequest::ImportDirectory { format: _ } => dlg
            .set_title(crate::i18n::t("Каталог импорта"))
            .pick_folder(),
        FileDialogRequest::SavePdf => dlg.add_filter("PDF", &["pdf"]).save_file(),
        FileDialogRequest::SaveChart { format } => {
            // the image formats of the saved chart (этап 36); the
            // extension list matches with_default_extension
            let ext = match format.as_str() {
                "JPEG" => "jpg",
                "BMP" => "bmp",
                _ => "png",
            };
            dlg.add_filter(format, &[ext]).save_file()
        }
        FileDialogRequest::PickImage { field: _ } => dlg
            .add_filter("Images", &["png", "jpg", "jpeg", "gif", "bmp"])
            .pick_file(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_filter_covers_known_formats() {
        assert_eq!(import_filter("Tellico").1, vec!["tc", "xml"]);
        assert_eq!(import_filter("RIS").1, vec!["ris", "txt"]);
        // unknown formats get the all-files filter
        assert!(import_filter("nope").1.is_empty());
    }

    #[test]
    fn export_extension_added_only_when_missing() {
        use super::with_default_extension;
        use std::path::Path;
        // no extension: the format's default is appended
        assert_eq!(
            with_default_extension(Path::new("/tmp/book"), "CSV"),
            Path::new("/tmp/book.csv")
        );
        assert_eq!(
            with_default_extension(Path::new("/tmp/book"), "HTML"),
            Path::new("/tmp/book.html")
        );
        assert_eq!(
            with_default_extension(Path::new("/tmp/book"), "Bibtex"),
            Path::new("/tmp/book.bib")
        );
        // an extension the user wrote is kept VERBATIM — never a
        // second one appended, never replaced
        assert_eq!(
            with_default_extension(Path::new("/tmp/book.txt"), "CSV"),
            Path::new("/tmp/book.txt")
        );
        assert_eq!(
            with_default_extension(Path::new("/tmp/book.csv"), "HTML"),
            Path::new("/tmp/book.csv")
        );
    }
}
