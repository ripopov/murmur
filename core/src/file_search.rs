//! File references remain separate from posts. Files from the same message
//! have independent IDs and a jump must fetch the original post and thread.
use crate::{Attachment, Result, field, quote::safe_id};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    All,
    Documents,
    Spreadsheets,
    Presentations,
    Code,
    Images,
    Audio,
    Videos,
    Archives,
}
impl Kind {
    pub const ALL: [Self; 9] = [
        Self::All,
        Self::Documents,
        Self::Spreadsheets,
        Self::Presentations,
        Self::Code,
        Self::Images,
        Self::Audio,
        Self::Videos,
        Self::Archives,
    ];
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::All => "All files",
            Self::Documents => "Documents",
            Self::Spreadsheets => "Spreadsheets",
            Self::Presentations => "Presentations",
            Self::Code => "Code",
            Self::Images => "Images",
            Self::Audio => "Audio",
            Self::Videos => "Videos",
            Self::Archives => "Archives",
        }
    }
    pub(crate) const fn extensions(self) -> &'static str {
        match self {
            Self::All => "",
            Self::Documents => "pdf doc docx odt rtf pages txt md",
            Self::Spreadsheets => "csv xls xlsx ods tsv numbers",
            Self::Presentations => "ppt pptx odp key",
            Self::Code => {
                "rs go py c cpp h hpp cs m js jsx ts tsx vue html css scss php rb java kt swift sh sql yaml yml json xml diff patch"
            }
            Self::Images => "jpg jpeg gif png bmp webp svg tif tiff heic avif",
            Self::Audio => "mp3 aac m4a wav wma oga ogg flac opus",
            Self::Videos => "mp4 mov avi wmv mkv webm m4v mpg mpeg ogv",
            Self::Archives => "zip gz tar bz2 xz tgz rar 7z",
        }
    }
    #[must_use]
    pub fn terms(self, base: &str) -> String {
        let mut terms = base.trim().to_owned();
        for ext in self.extensions().split_whitespace() {
            if !terms.is_empty() {
                terms.push(' ');
            }
            terms.push_str("ext:");
            terms.push_str(ext);
        }
        terms
    }
}
pub struct Hit {
    pub file: Attachment,
    pub time: i64,
    pub uploader: String,
    pub channel: String,
    pub post: String,
    pub size: u64,
    pub archived: bool,
    pub bookmark: String,
}
impl Hit {
    pub(crate) fn parse(id: &str, info: &Value) -> Option<Self> {
        if info["id"] != id
            || info["delete_at"].as_i64().is_some_and(|t| t != 0)
            || info["redacted"] == true
            || info["restricted"] == true
        {
            return None;
        }
        let channel = field(info, "channel_id");
        let post = field(info, "post_id");
        let bookmark = field(info, "channel_bookmark_id");
        let uploader = field(info, "user_id");
        if !safe_id(&channel)
            || !(post.is_empty() || safe_id(&post))
            || !(bookmark.is_empty() || safe_id(&bookmark))
            || !(uploader.is_empty() || safe_id(&uploader))
        {
            return None;
        }
        Some(Self {
            file: Attachment::from_result(info)?,
            time: info["create_at"].as_i64().unwrap_or_default(),
            channel,
            post,
            uploader,
            bookmark,
            size: info["size"].as_u64().unwrap_or_default(),
            archived: info["archived"] == true,
        })
    }
}

pub(super) fn page(raw: &Value) -> Result<(Vec<Hit>, usize)> {
    let infos = raw["file_infos"]
        .as_object()
        .ok_or("Malformed file results")?;
    let list = raw["order"].as_array();
    let mut keys: Vec<_> = list.map_or_else(
        || infos.keys().map(String::as_str).collect(),
        |arr| arr.iter().filter_map(Value::as_str).collect(),
    );
    let count = keys.len();
    let mut seen = std::collections::HashSet::new();
    keys.retain(|id| seen.insert(*id));
    let mut hits: Vec<_> = keys
        .into_iter()
        .filter_map(|id| Hit::parse(id, infos.get(id)?))
        .collect();
    hits.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.file.id.cmp(&a.file.id)));
    Ok((hits, count))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Capabilities, Collection, Command,
        collections::Feed,
        fixture::{self, Exchange, Test},
    };
    use serde_json::json;

    fn sample(n: usize) -> Value {
        let keys: Vec<_> = (0..n).map(|i| format!("item{i}")).collect();
        let mut raw = json!({"order":keys,"file_infos":{},"first_inaccessible_file_time":21});
        for (i, key) in keys.iter().enumerate() {
            raw["file_infos"][key] = json!({"id":key,"name":"folder/notes.txt","create_at":i,"channel_id":"design",
                "post_id":"notes","user_id":"alice","size":300});
        }
        raw
    }
    #[test]
    fn restrict_deleted_mismatched_and_malformed_hits() -> Result<()> {
        let mut raw = sample(7);
        let files = &mut raw["file_infos"];
        files["item0"]["delete_at"] = json!(30);
        files["item1"]["id"] = json!("item0");
        files["item2"]["redacted"] = json!(true);
        files["item3"]["channel_id"] = json!("../");
        files["item4"]["post_id"] = json!("malformed id");
        let (hits, count) = page(&raw)?;
        assert_eq!(hits.len(), 2);
        assert_eq!(count, 7);
        assert_eq!(hits[0].file.name, "notes.txt");
        assert_eq!(hits[0].file.id, "item6");
        assert_eq!(hits[1].post, hits[0].post);
        assert!(page(&Value::Null).is_err());
        assert!(Hit::parse("../", &json!({"id":"../","channel_id":"room"})).is_none());
        Ok(())
    }
    #[test]
    fn type_terms_are_independent_modifiers() {
        for kind in Kind::ALL {
            let terms = kind.terms("   in:design ");
            assert!(terms.starts_with("in:design"));
            assert_ne!(kind.title(), "");
            assert_eq!(terms.contains("ext:"), kind != Kind::All);
        }
        assert!(Kind::Documents.terms("").starts_with("ext:pdf ext:doc "));
    }
    #[test]
    fn server_paging_duplicate_files_and_live_removal() -> Test {
        let search = |n| {
            Exchange::new("POST","teams/t/files/search",sample(20)).expect(json!({
            "terms":Kind::Images.terms("in:design"),"is_or_search":false,"include_deleted_channels":true,
            "time_zone_offset":0,"page":n,"per_page":20}))
        };
        fixture::run(
            vec![
                Exchange::new(
                    "GET",
                    "users/me",
                    json!({"id":"reader","timezone":{"useAutomaticTimezone":"false","manualTimezone":"UTC"}}),
                ),
                search(0),
                search(1),
            ],
            |s| {
                let mut feed = Feed::default();
                let Command::Collection(first) = feed.open(Collection::Files(
                    "t".into(),
                    "in:design".into(),
                    Kind::Images,
                )) else {
                    return Err("wrong command".into());
                };
                assert!(s.collection(&first).is_err());
                s.config = Capabilities::parse(&json!({"EnableFileSearch":true}), "");
                assert!(feed.apply(&first, s.collection(&first)));
                assert_eq!(feed.count(), 20);
                assert!(feed.limited);
                let Some(Command::Collection(second)) = feed.next_page() else {
                    return Err("expected next page".into());
                };
                assert!(!feed.apply(&first, Err("stale")));
                feed.remove("notes");
                assert!(feed.apply(&second, s.collection(&second)));
                assert_eq!(feed.count(), 0);
                assert!(!feed.more());
                Ok(())
            },
        )
    }
}
