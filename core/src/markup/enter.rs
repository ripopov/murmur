//! Decide what Enter means at the actual caret, independently of the
//! active channel, an open revision, and the number of thread windows.
use crate::ComposerOptions;

#[derive(Default)]
pub struct Lines {
    fence: Option<(u8, usize)>,
}
impl Lines {
    pub(crate) fn prose(&mut self, line: &str) -> bool {
        let start = line.trim_start_matches(' ');
        if line.len() - start.len() > 3 {
            return false;
        }
        if let Some((c, n)) = self.fence {
            let count = start.bytes().take_while(|b| *b == c).count();
            if count >= n && start[count..].trim().is_empty() {
                self.fence = None;
            }
            return false;
        }
        if let Some(&c @ (b'\x60' | b'~')) = start.as_bytes().first() {
            let count = start.bytes().take_while(|b| *b == c).count();
            if count >= 3 {
                self.fence = Some((c, count));
                return false;
            }
        }
        !start.starts_with(['>', '\t'])
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Enter {
    Newline,
    Send,
    Close(String),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SendKey {
    #[default]
    Enter,
    CtrlEnter,
    CodeBlocks,
}
impl SendKey {
    pub(crate) fn load<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        use serde::Deserialize as _;
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Legacy(bool),
            Current(SendKey),
        }
        Ok(match Stored::deserialize(input)? {
            Stored::Current(mode) => mode,
            Stored::Legacy(true) => Self::CtrlEnter,
            Stored::Legacy(false) => Self::Enter,
        })
    }
}
impl ComposerOptions {
    pub const fn cycle_send_key(&mut self) {
        self.send_key = match self.send_key {
            SendKey::Enter => SendKey::CtrlEnter,
            SendKey::CtrlEnter => SendKey::CodeBlocks,
            SendKey::CodeBlocks => SendKey::Enter,
        };
    }

    #[must_use]
    pub fn enter(&self, body: &str, caret: usize, ctrl: bool) -> Enter {
        if self.send_key == SendKey::Enter {
            return if ctrl { Enter::Newline } else { Enter::Send };
        }
        if self.send_key == SendKey::CtrlEnter && !ctrl {
            return Enter::Newline;
        }
        let Some((marker, count, line)) = fence(body, caret) else {
            return Enter::Send;
        };
        if !ctrl {
            return Enter::Newline;
        }
        // Don't append a second closer when the caret is inside a
        // complete block, or the document ends in a different block.
        if fence(body, body.len()) == Some((marker, count, line))
            && body[line..].lines().skip(1).any(|s| !s.trim().is_empty())
        {
            let blank = if body.ends_with('\n') { "" } else { "\n" };
            let end = char::from(marker).to_string().repeat(count);
            return Enter::Close(format!("{blank}{end}"));
        }
        Enter::Send
    }
}

pub(super) fn fence(body: &str, caret: usize) -> Option<(u8, usize, usize)> {
    let mut lines = Lines::default();
    let mut start = 0;
    let mut opened = 0;
    for line in body.get(..caret)?.split('\n') {
        if lines.fence.is_none() {
            opened = start;
        }
        lines.prose(line);
        start += line.len() + 1;
    }
    lines.fence.map(|(marker, n)| (marker, n, opened))
}

/// Rich paste and link expansion must leave literal source literal.
pub(super) fn in_code(body: &str, caret: usize) -> bool {
    if fence(body, caret).is_some() {
        return true;
    }
    let Some(prefix) = body.get(..caret) else {
        return false;
    };
    let start = prefix.rfind('\n').map_or(0, |i| i + 1);
    let line = body[start..].split('\n').next().unwrap_or_default();
    if line.len() > 65_536 || !prefix[start..].contains('`') {
        return false;
    }
    let Ok(doc) = markdown::to_mdast(line, &markdown::ParseOptions::gfm()) else {
        return false;
    };
    let mut stack = vec![&doc];
    while let Some(node) = stack.pop() {
        if let markdown::mdast::Node::InlineCode(code) = node
            && code
                .position
                .as_ref()
                .is_some_and(|p| start + p.start.offset < caret && caret < start + p.end.offset)
        {
            return true;
        }
        if let Some(children) = node.children() {
            stack.extend(children);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn code_only_uses_the_caret_and_matches_the_original_fence() {
        let mut options = ComposerOptions::default();
        let body = "paragraph\n````rust\n```\ncode";
        assert_eq!(options.enter(body, body.len(), false), Enter::Send);
        assert_eq!(options.enter(body, body.len(), true), Enter::Newline);
        options.cycle_send_key();
        assert_eq!(options.enter(body, 0, false), Enter::Newline);
        assert_eq!(options.enter(body, 0, true), Enter::Send);
        assert_eq!(
            options.enter(body, body.len(), true),
            Enter::Close("\n````".into())
        );
        options.cycle_send_key();
        assert_eq!(options.enter(body, 0, false), Enter::Send);
        assert_eq!(options.enter(body, body.len(), false), Enter::Newline);
        for (text, caret, secondary, expected) in [
            ("print(```)", 10, false, Enter::Send),
            ("```rust", 7, true, Enter::Send),
            ("  ~~~\nhello\n", 12, true, Enter::Close("~~~".into())),
            ("```\nx\n```", 5, true, Enter::Send),
            ("```\nx\n```", 5, false, Enter::Newline),
            ("```\nx\n```", 9, false, Enter::Send),
            ("```\nx\n```\n```\ny", 5, true, Enter::Send),
        ] {
            assert_eq!(options.enter(text, caret, secondary), expected, "{text}");
        }
        options.cycle_send_key();
        assert_eq!(options.send_key, SendKey::Enter);
    }

    #[test]
    fn legacy_accounts_keep_their_choice() -> Result<(), serde_json::Error> {
        let old: ComposerOptions = serde_json::from_str(r#"{"ctrl_enter":true}"#)?;
        assert_eq!(old.enter("text", 4, false), Enter::Newline);
        assert_eq!(old.enter("text", 4, true), Enter::Send);
        let recent: ComposerOptions = serde_json::from_slice(&serde_json::to_vec(&old)?)?;
        assert_eq!(recent.send_key, SendKey::CtrlEnter);
        Ok(())
    }
}
