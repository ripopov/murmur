use super::*;
use crate::{
    Command, Event, Feature, Session,
    fixture::{self, Exchange},
    media::{Format, inline, inline_raster},
};
use serde_json::json;

const FULL: &str = "https://media3.giphy.com/media/v1.abc/xyz/200.gif?cid=abc&ct=g";
const TINY: &str = "https://media1.giphy.com/media/v1.abc/xyz/100.gif?cid=abc&ct=g";
const TRENDING: &str =
    "api.giphy.com/v1/gifs/trending?api_key=synthetic&rating=g&limit=10&offset=0";

fn config() -> Value {
    json!({"EnableEmojiPicker":"true","EnableGifPicker":true,"GiphySdkKey":"synthetic"})
}
fn row() -> Value {
    json!({"title":" Balloon [GIF]\n by \\team  ", "images":{"fixed_height":{"url": FULL}, "fixed_height_small":{"url":TINY}}})
}
fn fixture(s: &Session) -> Result<Endpoint> {
    Ok(Endpoint::Fixture(
        Url::parse(&s.base)
            .ok()
            .and_then(|u| u.port())
            .ok_or(INVALID)?,
    ))
}

#[test]
fn respect_server_switches_and_key() -> fixture::Test {
    assert!(Provider::parse(&json!({"GiphySdkKey":"synthetic"})).is_none());
    for name in ["EnableEmojiPicker", "EnableGifPicker"] {
        let mut settings = config();
        settings[name] = json!("false");
        assert!(Provider::parse(&settings).is_none());
    }
    for key in [" ", "1?x=y", &"k".repeat(257)] {
        let mut settings = config();
        settings["GiphySdkKey"] = json!(key);
        assert!(Provider::parse(&settings).is_none());
    }
    let p = Provider::parse(&config()).ok_or(INVALID)?;
    assert!(p.endpoint() == Endpoint::Direct);
    assert_eq!(p.search(&"é".repeat(51), 0).err(), Some(TOO_LONG));
    assert_eq!(p.search("", 500).err(), Some(INVALID));
    fixture::run(
        vec![
            Exchange::new("GET", "config/client?format=old", config()),
            Exchange::new("GET", "config/client?format=old", json!({})),
            Exchange::new("GET", "config/client?format=old", Value::Null),
        ],
        |s| {
            let Event::ClientConfig(Ok(update)) = s.execute(Command::RefreshConfig)? else {
                return Err("missing client config".into());
            };
            assert!(update.gifs.is_some() && update.emoji);
            s.config.update_emoji_picker(false);
            assert!(!s.config.enabled(Feature::EmojiPicker));
            s.config.update_emoji_picker(true);
            assert!(s.config.enabled(Feature::EmojiPicker));
            assert!(s.refresh_config()?.gifs.is_none());
            assert!(s.refresh_config().is_err());
            Ok(())
        },
    )
}

#[test]
fn catalogue_and_previews_are_public_and_separate() -> fixture::Test {
    let get = |url: &str, data: Value| Exchange::new("GET", url, data).site().public();
    fixture::run(
        vec![
            get(TRENDING, json!({"data":[]})),
            get(
                "api.giphy.com/v1/gifs/search?api_key=synthetic&rating=g&limit=10&offset=10&q=hello+%26+%40name&lang=en",
                json!({"data":[row()],"pagination":{"total_count":12}}),
            ),
            get(&TINY[8..], json!({})).status(403),
            get(&TINY[8..], json!({})),
        ],
        |s| {
            let p = Provider::parse(&config()).ok_or(INVALID)?;
            let endpoint = fixture(s)?;
            let (empty, _) = p.load("", 0, "en", endpoint)?;
            assert!(empty.items.is_empty() && empty.next.is_none());
            let (page, loader) = p.load("hello & @name", 10, "en", endpoint)?;
            assert_eq!(page.next, Some(11));
            let gif = &page.items[0];
            assert_eq!(gif.source(), FULL);
            assert_eq!(loader.preview(gif).err(), Some(NETWORK));
            assert!(loader.preview(gif).is_err());
            assert!(matches!(
                inline::route(&s.base, &s.config, FULL),
                Some(inline::Route::Ask(_))
            ));
            Ok(())
        },
    )
}

#[test]
fn provider_errors_never_echo_urls_or_server_text() -> fixture::Test {
    let cases = [
        (401, KEY),
        (403, KEY),
        (429, THROTTLED),
        (302, NETWORK),
        (502, NETWORK),
        (200, INVALID),
    ];
    fixture::run(
        cases
            .iter()
            .map(|(code, _)| {
                Exchange::new("GET", TRENDING, json!({"message":"secret"}))
                    .site()
                    .public()
                    .status(*code)
                    .header("Location: http://127.0.0.1:1/\r\n")
            })
            .collect(),
        |s| {
            let p = Provider::parse(&config()).ok_or(INVALID)?;
            for (_, error) in cases {
                assert_eq!(p.load("", 0, "de", fixture(s)?).err(), Some(error));
            }
            Ok(())
        },
    )
}

#[test]
fn reject_untrusted_media_and_keep_order_and_original_urls() -> fixture::Test {
    for unsafe_url in [
        "https://media1.giphy.com@tracker.test/media/q.gif",
        "https://key@media1.giphy.com/media/q.gif",
        "https://media1.giphy.com:8080/media/q.gif",
        "https://media1.giphy.com/media/q.gif?API_KEY=secret",
        "http://media1.giphy.com/media/q.gif",
        "https://media1.giphy.com/media/q.gif)haha(",
        "https://media.giphy.com/other/file.gif",
        "https://media1.giphy.com/media/q.js",
    ] {
        assert!(!media(unsafe_url));
    }
    assert!(Gif::parse(&Value::Null).is_err());
    let mut second = row();
    second["title"] = json!("   ");
    second["images"]["fixed_height_small"]["url"] = json!("https://tracker.test/x.gif");
    let page = Page::parse(&json!({"data":[row(),second]}), 0)?;
    assert!(page.next.is_none());
    assert_eq!(page.items[0].title, r"Balloon [GIF] by \team");
    assert_eq!(page.items[1].title, "GIF");
    assert_eq!(page.items[1].small, FULL);
    let mut rows = vec![row(); LIMIT];
    assert_eq!(Page::parse(&json!({"data":rows}), 0)?.next, Some(10));
    assert_eq!(Page::parse(&json!({"data":rows}), 490)?.next, None);
    rows.push(row());
    assert!(Page::parse(&json!({"data":rows}), 0).is_err());
    Ok(())
}

#[test]
fn selected_text_is_replaced_by_a_single_editable_image() -> fixture::Test {
    let gif = Gif::parse(&row())?;
    let token = format!(r"![Balloon \[GIF\] by \\team]({FULL})");
    let body = "α🤗 end";
    assert!(gif.insert(body, 1..6).is_none());
    let edit = gif.insert(body, 2..6).ok_or(INVALID)?;
    assert_eq!(edit.remove, 2..6);
    assert_eq!(edit.text, format!(" {token}"));
    let end = 2 + edit.text.len();
    assert_eq!(edit.select, end..end);
    assert_eq!(
        gif.insert("", 0..0).ok_or(INVALID)?.text,
        format!("{token} ")
    );
    assert_eq!(
        gif.insert("go ", 3..3).ok_or(INVALID)?.text,
        format!("{token} ")
    );
    Ok(())
}

#[test]
fn animated_inline_gifs_keep_motion_within_a_decoded_pixel_budget() -> fixture::Test {
    let mut bytes = vec![];
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
        for _ in 0..2 {
            encoder.encode_frame(image::Frame::new(image::RgbaImage::new(4, 5)))?;
        }
    }
    let animation = inline_raster(bytes.clone(), 40)?;
    assert_eq!(animation.format, Format::Gif);
    assert_eq!(animation.bytes, bytes);
    assert_eq!(inline_raster(bytes.clone(), 39)?.format, Format::Png);
    assert_eq!(inline_raster(bytes, 1)?.format, Format::Png);
    Ok(())
}
