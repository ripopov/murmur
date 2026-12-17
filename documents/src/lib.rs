//! Page-at-a-time attachment previews. Parsers run in a disposable copy of
//! the desktop executable. It receives only bytes, a format and a page number.
//! A document never gets a client, a credential, a URL or a destination path.
mod office;
mod pdf;
mod process;
mod text;
pub use process::{SWITCH, render, worker};
use serde::{Deserialize, Serialize};

pub const INPUT_LIMIT: usize = 24 * 1024 * 1024;
const MAX_TEXT: usize = 256 * 1024;
const MAX_IMAGE: usize = 16 * 1024 * 1024;
const MAX_PIXELS: usize = 4_000_000;
const MAX_TABLE_CELLS: usize = 10_000;
const MAX_PAGES: usize = 10_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    Office,
    Text,
    Csv,
    Tsv,
}
impl Kind {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => Some(Self::Pdf),
            "docx" | "docm" | "doc" | "xlsx" | "xlsm" | "xls" | "pptx" | "pptm" | "ppt" => {
                Some(Self::Office)
            }
            "csv" => Some(Self::Csv),
            "tsv" => Some(Self::Tsv),
            "txt" | "text" | "log" | "xml" | "html" | "htm" | "svg" | "md" | "markdown" | "mdx"
            | "rst" | "json" | "jsonl" | "yaml" | "yml" | "toml" | "ini" | "conf" | "cfg"
            | "css" | "js" | "ts" | "jsx" | "tsx" | "py" | "rs" | "java" | "c" | "cpp" | "h"
            | "hpp" | "go" | "sh" | "ps1" | "swift" | "kt" | "sql" | "rb" | "php" | "diff"
            | "patch" | "srt" | "vtt" | "tex" => Some(Self::Text),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Format {
    Pdf,
    Document,
    Slide,
    Sheet,
    Text,
}
impl Format {
    #[must_use]
    pub const fn unit(self) -> &'static str {
        match self {
            Self::Pdf => "Page",
            Self::Document => "Section",
            Self::Slide => "Slide",
            Self::Sheet => "Sheet",
            Self::Text => "Part",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Failure {
    Invalid,
    Locked,
    Limit,
    Range,
    Timeout,
    Unavailable,
    Canceled,
}
impl Failure {
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Invalid => {
                "Cannot preview this document. It may be damaged or in a different format."
            }
            Self::Locked => {
                "This document requires a password. Save it to open it in a document reader."
            }
            Self::Limit => "This document is too large or complex to preview.",
            Self::Range => "The requested page is unavailable.",
            Self::Timeout => "Preparing this preview took too long.",
            Self::Unavailable => {
                "The document reader could not finish. Retry or save the original file."
            }
            Self::Canceled => "Preview canceled.",
        }
    }
}
type Result<T> = std::result::Result<T, Failure>;

#[derive(Debug, Serialize, Deserialize)]
pub struct Page {
    pub format: Format,
    pub index: usize,
    pub total: usize,
    pub title: String,
    pub text: String,
    pub rows: Vec<Vec<String>>,
    pub truncated: bool,
    pub approximate: bool,
    pub width: u16,
    pub height: u16,
    #[serde(skip)]
    pub png: Vec<u8>,
}
impl Page {
    const fn new(format: Format, index: usize, total: usize) -> Result<Self> {
        if total > MAX_PAGES {
            return Err(Failure::Limit);
        }
        if index >= total {
            return Err(Failure::Range);
        }
        Ok(Self {
            format,
            index,
            total,
            title: String::new(),
            text: String::new(),
            rows: vec![],
            truncated: false,
            approximate: false,
            width: 0,
            height: 0,
            png: vec![],
        })
    }
    fn image(&mut self, width: u16, height: u16, png: Vec<u8>) -> Result<()> {
        if width == 0
            || height == 0
            || usize::from(width) * usize::from(height) > MAX_PIXELS
            || png.is_empty()
            || png.len() > MAX_IMAGE
        {
            return Err(Failure::Limit);
        }
        self.width = width;
        self.height = height;
        self.png = png;
        Ok(())
    }
    fn push(&mut self, value: &str) {
        let max = MAX_TEXT.saturating_sub(self.text.len());
        self.truncated |= value.len() > max;
        self.text.push_str(&value[..value.floor_char_boundary(max)]);
    }
    #[must_use]
    pub fn copy_text(&self) -> String {
        if self.rows.is_empty() {
            self.text.clone()
        } else {
            self.rows
                .iter()
                .map(|r| r.join("\t"))
                .collect::<Vec<_>>()
                .join("\n")
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Request {
    kind: Kind,
    index: usize,
}
fn decode(request: Request, bytes: Vec<u8>) -> Result<Page> {
    if bytes.len() > INPUT_LIMIT {
        return Err(Failure::Limit);
    }
    if bytes.is_empty() {
        return Err(Failure::Invalid);
    }
    let page = request.index;
    match request.kind {
        Kind::Pdf => pdf::page(bytes, page),
        Kind::Office => office::page(bytes, page),
        kind => text::read(&bytes, kind, page),
    }
}
#[cfg(test)]
mod tests;
