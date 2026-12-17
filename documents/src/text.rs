use super::{Failure, Format, Kind, MAX_TABLE_CELLS, MAX_TEXT, Page, Result};
use encoding_rs::{Encoding, UTF_8};

pub fn read(bytes: &[u8], kind: Kind, index: usize) -> Result<Page> {
    let (encoding, start) = Encoding::for_bom(bytes).unwrap_or((UTF_8, 0));
    let input = encoding
        .decode_without_bom_handling_and_without_replacement(&bytes[start..])
        .ok_or(Failure::Invalid)?;
    if input
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0c'))
    {
        return Err(Failure::Invalid);
    }
    if kind == Kind::Text {
        return section(&input, index);
    }
    let mut page = Page::new(Format::Sheet, index, 1)?;
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(if kind == Kind::Csv { b',' } else { b'\t' })
        .from_reader(input.as_bytes());
    let mut table = Table::default();
    for row in reader.records() {
        let row = row.map_err(|_| Failure::Invalid)?;
        if !table.add(&mut page, row.iter().map(str::to_owned)) {
            break;
        }
    }
    Ok(page)
}

// Keep line boundaries where possible. No single line can force the layout
// or syntax highlighter to allocate an unbounded text run.
fn section(mut input: &str, index: usize) -> Result<Page> {
    let mut count = 0;
    let mut body = "";
    while !input.is_empty() {
        let end = if input.len() <= MAX_TEXT {
            input.len()
        } else {
            let end = input.floor_char_boundary(MAX_TEXT);
            input[..end]
                .rfind('\n')
                .filter(|&n| n > MAX_TEXT / 2)
                .map_or(end, |n| n + 1)
        };
        let (chunk, remainder) = input.split_at(end);
        if count == index {
            body = chunk;
        }
        input = remainder;
        count += 1;
    }
    let mut page = Page::new(Format::Text, index, count.max(1))?;
    page.push(body);
    Ok(page)
}

#[derive(Default)]
pub struct Table {
    cells: usize,
    bytes: usize,
}
impl Table {
    pub fn add(&mut self, page: &mut Page, values: impl Iterator<Item = String>) -> bool {
        let mut row = Vec::new();
        let mut more = true;
        for value in values {
            self.cells += 1;
            self.bytes += value.len();
            if self.cells > MAX_TABLE_CELLS || self.bytes > MAX_TEXT {
                page.truncated = true;
                more = false;
                break;
            }
            if row.len() == 64 {
                page.truncated = true;
                break;
            }
            let end = value.floor_char_boundary(2048);
            page.truncated |= end < value.len();
            row.push(value[..end].replace(['\r', '\n', '\t'], " "));
        }
        if !row.is_empty() {
            page.rows.push(row);
        }
        more
    }
}
