//! `services.extract_cv_text`: text of an uploaded CV. `.pdf` through lopdf's text extraction, `.docx` from
//! `word/document.xml` (paragraph ends as newlines, then the scrape crate's HTML-to-text), anything else read
//! as UTF-8 (lossy).

use std::io::Read;
use std::path::Path;

use types::{Error, Result};

/// Per-page decompression cap for PDFs (bomb guard).
const PDF_PAGE_LIMIT: usize = 64 * 1024 * 1024;
/// `document.xml` larger than this is refused.
const DOCX_XML_LIMIT: u64 = 64 * 1024 * 1024;
const TEXT_MAX_CHARS: usize = 1_000_000;

fn io(path: &Path, e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("{}: {e}", path.display()))
}

pub fn extract_cv_text(path: &Path) -> Result<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => pdf_text(path),
        "docx" => docx_text(path),
        _ => {
            let bytes = std::fs::read(path).map_err(|e| io(path, e))?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        }
    }
}

fn pdf_text(path: &Path) -> Result<String> {
    let doc = lopdf::Document::load(path).map_err(|e| io(path, format!("not a readable PDF: {e}")))?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    // One page at a time so a page lopdf cannot decode does not lose the rest (pypdf yields "" for it).
    let texts: Vec<String> = pages
        .iter()
        .map(|n| doc.extract_text_with_limit(&[*n], PDF_PAGE_LIMIT).unwrap_or_default())
        .collect();
    Ok(texts.join("\n"))
}

fn docx_text(path: &Path) -> Result<String> {
    let file = std::fs::File::open(path).map_err(|e| io(path, e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| io(path, format!("not a .docx archive: {e}")))?;
    let entry = zip
        .by_name("word/document.xml")
        .map_err(|e| io(path, format!("word/document.xml: {e}")))?;
    let mut raw = Vec::new();
    entry
        .take(DOCX_XML_LIMIT)
        .read_to_end(&mut raw)
        .map_err(|e| io(path, e))?;
    Ok(xml_text(&String::from_utf8_lossy(&raw)))
}

/// Python ran `html_to_text(xml.replace("</w:p>", "\n"))`. The scrape crate's HTML parser renders unknown
/// elements' text inline, so paragraph ends get a `<br>` to become line breaks.
fn xml_text(xml: &str) -> String {
    // Drop the XML declaration, which an HTML parser would keep as a bogus comment at best.
    let body = match xml.find("?>") {
        Some(i) if xml.trim_start().starts_with("<?xml") => &xml[i + 2..],
        _ => xml,
    };
    let html = body.replace("</w:p>", "</w:p><br>");
    scrape::html_to_text(&html, "", TEXT_MAX_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn docx_paragraphs_become_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cv.docx");
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?><w:document><w:body><w:p><w:r><w:t>Jane Doe</w:t></w:r></w:p><w:p><w:r><w:t>Rust &amp; Python</w:t></w:r></w:p></w:body></w:document>"#,
        )
        .unwrap();
        zip.finish().unwrap();
        let text = extract_cv_text(&path).unwrap();
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        assert_eq!(lines, ["Jane Doe", "Rust & Python"]);
    }

    #[test]
    fn plain_text_and_bad_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let tex = dir.path().join("cv.tex");
        std::fs::write(&tex, "\\section{Experience}").unwrap();
        assert_eq!(extract_cv_text(&tex).unwrap(), "\\section{Experience}");
        let pdf = dir.path().join("cv.pdf");
        std::fs::write(&pdf, "not a pdf").unwrap();
        assert!(matches!(extract_cv_text(&pdf), Err(Error::Invalid(_))));
    }
}
