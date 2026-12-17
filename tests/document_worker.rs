//! Exercise the shipped entry point and OS limits without a desktop session.
use murmur_documents::{Failure, Format, Kind, Page, render};
use std::{path::Path, sync::atomic::AtomicBool};

fn open(kind: Kind, index: usize, input: &[u8]) -> Result<Page, Failure> {
    render(
        Path::new(env!("CARGO_BIN_EXE_murmur")),
        kind,
        index,
        input,
        &AtomicBool::new(false),
    )
}

#[test]
fn desktop_process_can_render_images_and_unicode() -> Result<(), Failure> {
    let report = open(
        Kind::Pdf,
        4,
        include_bytes!("../documents/tests/data/Review.pdf"),
    )?;
    assert_eq!(
        (report.index, report.total, report.format),
        (4, 10, Format::Pdf)
    );
    assert!(report.png.len() > 1024);
    let slide = open(
        Kind::Office,
        1,
        include_bytes!("../documents/tests/data/Update.pptx"),
    )?;
    assert!(slide.text.contains("Next steps"));
    assert!(slide.png.starts_with(b"\x89PNG"));
    let payload = "Wednesdays • 水曜日\n".repeat(9000);
    let text = open(Kind::Text, 0, payload.as_bytes())?;
    assert_eq!(text.text, payload);
    Ok(())
}

#[test]
fn decoder_failures_do_not_prevent_later_requests() -> Result<(), Failure> {
    assert!(matches!(
        open(Kind::Pdf, 0, b"missing"),
        Err(Failure::Invalid)
    ));
    assert!(matches!(open(Kind::Text, 1, b"one"), Err(Failure::Range)));
    let book = open(
        Kind::Office,
        1,
        include_bytes!("../documents/tests/data/Plan.xlsx"),
    )?;
    assert_eq!(
        (book.format, book.title.as_str()),
        (Format::Sheet, "Budget")
    );
    assert!(book.copy_text().contains("Workspace\t610"));
    Ok(())
}
