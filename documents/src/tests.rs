use super::*;
use std::sync::atomic::AtomicBool;

const PDF: &[u8] = include_bytes!("../tests/data/Review.pdf");
const BOOK: &[u8] = include_bytes!("../tests/data/Plan.xlsx");
const WORD: &[u8] = include_bytes!("../tests/data/Launch.docx");
const DECK: &[u8] = include_bytes!("../tests/data/Update.pptx");

fn read(kind: Kind, index: usize, data: &[u8]) -> Result<Page> {
    decode(Request { kind, index }, data.to_owned())
}

#[test]
fn renders_selected_pdf_page_and_checks_bounds() -> Result<()> {
    let first = read(Kind::Pdf, 0, PDF)?;
    let last = read(Kind::Pdf, 9, PDF)?;
    assert_eq!((first.total, first.format), (10, Format::Pdf));
    assert_eq!(last.index, 9);
    assert_ne!(first.png, last.png);
    assert!(first.png.starts_with(b"\x89PNG"));
    assert!(first.width > 400 && first.width < first.height && first.height <= 1920);
    assert!(matches!(read(Kind::Pdf, 10, PDF), Err(Failure::Range)));
    Ok(())
}

#[test]
fn word_sections_keep_table_text_and_unicode() -> Result<()> {
    let page = read(Kind::Office, 0, WORD)?;
    assert_eq!(page.format, Format::Document);
    for marker in [
        "Launch checklist",
        "Jamie Reed",
        "Engineering\tMila Park",
        "Привет!",
        "こんにちは",
    ] {
        assert!(page.copy_text().contains(marker), "Missing {marker}");
    }
    assert_eq!(page.png.len(), 0);
    assert!(read(Kind::Office, page.total, WORD).is_err());
    Ok(())
}
#[test]
fn workbook_uses_separate_sheets() -> Result<()> {
    let one = read(Kind::Office, 0, BOOK)?;
    let two = read(Kind::Office, 1, BOOK)?;
    assert_eq!((one.total, one.format), (2, Format::Sheet));
    assert_eq!(one.title, "Launch");
    assert_eq!(two.title, "Budget");
    assert!(one.copy_text().contains("Design\tJamie Reed\t98"));
    assert!(two.copy_text().contains("Workspace\t610"));
    assert!(!two.copy_text().contains("Jamie Reed"));
    assert!(read(Kind::Office, 2, BOOK).is_err());
    Ok(())
}

#[test]
fn slides_render_individually_with_extractable_text() -> Result<()> {
    let last = read(Kind::Office, 1, DECK)?;
    assert_eq!((last.total, last.format), (2, Format::Slide));
    assert!(last.copy_text().contains("Next steps"));
    assert!(!last.copy_text().contains("Launch review"));
    assert!(last.width > last.height && last.png.starts_with(b"\x89PNG"));
    assert!(read(Kind::Office, 2, DECK).is_err());
    Ok(())
}

#[test]
fn text_is_inert_and_unicode_boundaries_survive_paging() -> Result<()> {
    let xml = "<note><user>🙂</user></note>\r\n";
    let mut utf16 = vec![0xff, 0xfe];
    utf16.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(read(Kind::Text, 0, &utf16)?.text, xml);
    let joined = format!(
        "a\n{}\n{}",
        "😃".repeat(MAX_TEXT / 4),
        "line\n".repeat(MAX_TEXT / 12)
    );
    let first = read(Kind::Text, 0, joined.as_bytes())?;
    assert_eq!(first.total, 2);
    let last = read(Kind::Text, 1, joined.as_bytes())?;
    assert_eq!(first.text + &last.text, joined);
    assert!(read(Kind::Text, 2, joined.as_bytes()).is_err());
    Ok(())
}

#[test]
fn table_respects_quoting_and_limits() -> Result<()> {
    let row = read(Kind::Csv, 0, b"id,note\n6,\"inside,\ncell\"\n")?;
    assert_eq!(row.copy_text(), "id\tnote\n6\tinside, cell");
    let wide = read(Kind::Tsv, 0, "text\t".repeat(90).as_bytes())?;
    assert!(wide.truncated);
    assert_eq!(wide.rows[0].len(), 64);
    let many = read(Kind::Csv, 0, "a,b,c\n".repeat(5000).as_bytes())?;
    assert!(many.truncated);
    assert!(many.rows.iter().map(Vec::len).sum::<usize>() <= MAX_TABLE_CELLS);
    Ok(())
}
#[test]
fn format_and_error_handling() {
    for (name, kind) in [
        ("Review.PDF", Kind::Pdf),
        ("Table.XLSX", Kind::Office),
        ("hello.XML", Kind::Text),
        ("sample.CsV", Kind::Csv),
        ("Data.tsv", Kind::Tsv),
    ] {
        assert_eq!(Kind::from_name(name), Some(kind));
    }
    assert!(Kind::from_name("a.exe").is_none());
    for kind in [Kind::Pdf, Kind::Office, Kind::Text] {
        assert!(read(kind, 0, b"\0\x01\xff").is_err());
        assert!(read(kind, 0, b"").is_err());
    }
    assert!(read(Kind::Text, 0, PDF).is_err());
    assert!(read(Kind::Text, 0, b"ok\0hello").is_err());
    let exe = std::path::Path::new("/no-document-worker");
    assert!(matches!(
        render(exe, Kind::Text, 0, b"x", &AtomicBool::new(true)),
        Err(Failure::Canceled)
    ));
    assert!(matches!(
        render(
            exe,
            Kind::Text,
            0,
            &vec![0; INPUT_LIMIT + 1],
            &AtomicBool::new(false)
        ),
        Err(Failure::Limit)
    ));
}
