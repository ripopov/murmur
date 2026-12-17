//! Small per-account cache for server artwork, fetched only when used.
use crate::Murmur;
use gpui_kit::{Image, ImageFormat, Task, div, img, prelude::*, px};
use murmur_core::{
    Command, Feature,
    custom::{self, Custom, Picture, Reply, Request},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::Arc,
};

const CAPACITY: usize = 160;
#[derive(Default)]
pub struct Art {
    pub records: BTreeMap<String, Custom>,
    pending: RefCell<HashSet<String>>,
    missing: HashSet<String>,
    cached: HashMap<String, Arc<Image>>,
    order: VecDeque<String>,
    pub next: Option<u32>,
    pub busy: bool,
    pub message: &'static str,
    timer: Option<Task<()>>,
}

impl Art {
    fn forget(&mut self, name: &str) {
        self.order.retain(|entry| entry != name);
        self.cached.remove(name);
        self.missing.remove(name);
        self.records.remove(name);
    }
    fn register(&mut self, row: Custom) {
        if self.records.get(&row.name).is_some_and(|r| r.id != row.id) {
            self.forget(&row.name);
        }
        self.missing.remove(&row.name);
        self.records.insert(row.name.clone(), row);
    }
    fn load(&mut self, name: String, result: Result<(Custom, Picture), &'static str>) {
        self.pending.get_mut().remove(&name);
        if let Ok((row, picture)) = result {
            self.register(row);
            let image = match picture {
                Picture::Png(bytes) => Image::from_bytes(ImageFormat::Png, bytes),
                Picture::Gif(bytes) => Image::from_bytes(ImageFormat::Gif, bytes),
                Picture::Webp(bytes) => Image::from_bytes(ImageFormat::Webp, bytes),
            };
            self.order.retain(|key| key != &name);
            self.order.push_back(name.clone());
            self.cached.insert(name, Arc::new(image));
            if self.cached.len() > CAPACITY
                && let Some(old) = self.order.pop_front()
            {
                self.cached.remove(&old);
            }
        } else if self.missing.len() < 4096 {
            self.missing.insert(name);
        }
    }
}

impl Murmur {
    pub fn picture(&self, name: &str) -> Option<Arc<Image>> {
        let name = name.to_ascii_lowercase();
        if let Some(img) = self.art.cached.get(&name) {
            return Some(img.clone());
        }
        if self.config.enabled(Feature::CustomEmoji)
            && self.commands.is_some()
            && custom::allowed(&name)
            && !self.art.missing.contains(&name)
            && self.art.missing.len() < 4096
            && self.art.pending.borrow().len() < 64
            && self.art.pending.borrow_mut().insert(name.clone())
        {
            self.request(Command::Custom(Request::Load(name)));
        }
        None
    }
    pub fn glyph(&self, name: &str, side: f32) -> gpui_kit::Div {
        if murmur_core::emoji::lookup(name).is_some() {
            return crate::picker::glyph(name);
        }
        self.picture(name).map_or_else(
            || {
                div()
                    .max_w(px(side * 4.))
                    .truncate()
                    .child(format!(":{name}:"))
            },
            |image| {
                div().child(
                    img(image)
                        .size(px(side))
                        .object_fit(gpui_kit::ObjectFit::Contain),
                )
            },
        )
    }
    pub fn catalog(&mut self, page: u32) {
        if self.config.enabled(Feature::CustomEmoji) && !self.art.busy {
            self.art.busy = true;
            self.art.message = "";
            self.art.missing.clear();
            self.request(Command::Custom(Request::Page(page)));
        }
    }
    pub fn search_custom(&mut self, term: String, cx: &Context<Self>) {
        self.art.timer = None;
        if self.config.enabled(Feature::CustomEmoji)
            && !term.is_empty()
            && (self.art.next.is_some() || self.art.busy)
        {
            self.art.timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(170))
                    .await;
                let _ = this.update(cx, |v, _| v.request(Command::Custom(Request::Find(term))));
            }));
        }
    }
    fn record_page(&mut self, page: u32, result: Result<Vec<Custom>, &'static str>) {
        self.art.busy = false;
        match result {
            Ok(rows) => {
                self.art.next = (rows.len() == custom::PAGE).then_some(page.saturating_add(1));
                if page == 0 && self.art.next.is_none() {
                    self.art
                        .records
                        .retain(|name, _| rows.iter().any(|r| r.name == *name));
                    self.art
                        .cached
                        .retain(|key, _| self.art.records.contains_key(key));
                }
                for row in rows {
                    self.art.register(row);
                }
            }
            Err(msg) => {
                self.art.message = msg;
                self.art.next = Some(page);
            }
        }
    }
    pub fn artwork(&mut self, r: Reply, cx: &Context<Self>) {
        match r {
            Reply::Loaded(name, result) => {
                self.art.load(name, result);
                return;
            }
            Reply::Page(page, result) => self.record_page(page, result),
            Reply::Found(_, Ok(rows)) => {
                for row in rows {
                    self.art.register(row);
                }
            }
            Reply::Found(_, Err(msg)) => self.art.message = msg,
            Reply::Created(result) => {
                self.art.busy = false;
                match result {
                    Ok(row) => {
                        self.art.register(row);
                        self.art.message = "Emoji added";
                        self.finish_custom();
                    }
                    Err(e) => self.art.message = e,
                }
            }
            Reply::Removed(row, result) => {
                self.art.busy = false;
                match result {
                    Ok(()) => {
                        self.art.forget(&row.name);
                        self.state.reactions.forget(&row.name);
                        self.persist();
                        self.art.message = "Emoji deleted";
                        self.finish_custom();
                    }
                    Err(e) => self.art.message = e,
                }
            }
            Reply::Added => {
                self.art.missing.clear();
                if self.picker.is_some() {
                    self.catalog(0);
                }
            }
        }
        self.refresh_picker(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(index: usize) -> Custom {
        Custom {
            name: format!("picture_{index}"),
            creator: "me".into(),
            id: index.to_string(),
        }
    }
    #[test]
    fn bounded_images_per_account_and_changed_ids() {
        let mut server = Art::default();
        let other = Art::default();
        for index in 0..=CAPACITY {
            let item = row(index);
            server.load(item.name.clone(), Ok((item, Picture::Png(vec![0]))));
        }
        assert_eq!(server.cached.len(), CAPACITY);
        assert!(server.records.contains_key("picture_0"));
        assert!(!server.cached.contains_key("picture_0"));
        assert!(other.cached.is_empty());
        let mut next = row(2);
        next.id = "new".into();
        server.register(next);
        assert!(!server.cached.contains_key("picture_2"));
        server.load("hidden".into(), Err("missing"));
        assert!(server.missing.contains("hidden"));
        server.forget("hidden");
        assert!(!server.missing.contains("hidden"));
    }
}
