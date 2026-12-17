//! Use Undoc's content detection, relationships, streaming worksheet/slide
//! reader and slide renderer. Never follow external links or run macros.
use super::{Failure, Format, MAX_PIXELS, Page, Result, text::Table};
use std::ops::ControlFlow;
use undoc::{
    Block, FormatType, ParseEvent, Section, SectionStreamOptions, pptx::PptxParser,
    raster::SlideRasterOptions, xlsx::XlsxParser,
};

impl From<undoc::Error> for Failure {
    fn from(e: undoc::Error) -> Self {
        if matches!(e, undoc::Error::Encrypted) {
            Self::Locked
        } else {
            Self::Invalid
        }
    }
}
const OPTIONS: SectionStreamOptions = SectionStreamOptions {
    lenient: false,
    extract_resources: false,
};

pub fn page(bytes: Vec<u8>, index: usize) -> Result<Page> {
    let kind = undoc::detect_format_from_bytes(&bytes)?;
    match kind {
        FormatType::Pptx => slide(bytes, index),
        FormatType::Xlsx => {
            let mut reader = XlsxParser::from_bytes(bytes)?;
            let mut page = Page::new(Format::Sheet, index, reader.sheet_count())?;
            reader.for_each_section(OPTIONS, |event| selected(&event, &mut page))?;
            Ok(page)
        }
        other => {
            let doc = undoc::parse_bytes(&bytes)?;
            let format = match other {
                FormatType::Xls => Format::Sheet,
                FormatType::Ppt => Format::Slide,
                _ => Format::Document,
            };
            let mut page = Page::new(format, index, doc.sections.len())?;
            let section = doc.sections.get(index).ok_or(Failure::Range)?;
            read_section(section, &mut page);
            Ok(page)
        }
    }
}

fn selected(event: &ParseEvent<'_>, page: &mut Page) -> ControlFlow<()> {
    if let ParseEvent::SectionParsed(section) = event
        && section.index == page.index
    {
        read_section(section, page);
        return ControlFlow::Break(());
    }
    ControlFlow::Continue(())
}

fn read_section(section: &Section, page: &mut Page) {
    if let Some(name) = &section.name {
        page.title = name.chars().filter(|c| !c.is_control()).take(128).collect();
    }
    let mut table = Table::default();
    for block in &section.content {
        match block {
            Block::Table(cells) if page.format == Format::Sheet => {
                for row in &cells.rows {
                    if !table.add(page, row.cells.iter().map(undoc::Cell::plain_text)) {
                        return;
                    }
                }
            }
            Block::Table(cells) => page.push(&cells.plain_text()),
            Block::Paragraph(para) => page.push(&para.plain_text()),
            Block::Image { alt_text, .. } => {
                page.approximate = true;
                page.push(alt_text.as_deref().unwrap_or("[Image]"));
            }
            Block::Note { label, content } => {
                page.push(label);
                for para in content {
                    page.push(" ");
                    page.push(&para.plain_text());
                }
            }
            Block::PageBreak | Block::SectionBreak => {}
        }
        page.push("\n");
        if page.truncated && page.format != Format::Sheet {
            break;
        }
    }
    if let Some(notes) = &section.notes {
        for para in notes {
            page.push("\n");
            page.push(&para.plain_text());
        }
    }
    page.text.truncate(page.text.trim_end().len());
}

fn slide(bytes: Vec<u8>, index: usize) -> Result<Page> {
    let mut reader = PptxParser::from_bytes(bytes)?;
    let mut page = Page::new(Format::Slide, index, reader.slide_count())?;
    reader.for_each_section(OPTIONS, |event| selected(&event, &mut page))?;
    let options = SlideRasterOptions {
        dpi: 120.,
        ..SlideRasterOptions::default()
    };
    if let Ok(frame) = reader.render_slide(index, &options)
        && let (Ok(w), Ok(h)) = (u16::try_from(frame.width), u16::try_from(frame.height))
        && usize::from(w) * usize::from(h) <= MAX_PIXELS
    {
        page.approximate = !frame.gaps.is_empty() || frame.substituted_text_runs > 0;
        page.image(w, h, frame.to_png())?;
    } else if page.text.is_empty() {
        return Err(Failure::Invalid);
    } else {
        page.approximate = true;
    }
    Ok(page)
}
