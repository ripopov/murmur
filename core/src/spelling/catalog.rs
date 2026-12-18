use encoding_rs::{Encoding, UTF_8};
use spellbook::Dictionary;
use std::{
    collections::BTreeMap,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Catalog(BTreeMap<String, Source>);
enum Source {
    Files(PathBuf),
    #[cfg(target_os = "windows")]
    Native,
}

pub(super) enum Checker {
    Files(Box<Dictionary>),
    #[cfg(target_os = "windows")]
    Native(spellkit::Checker),
}

impl Checker {
    pub(super) fn accepts(&self, word: &str) -> bool {
        match self {
            Self::Files(dict) => dict.check(word),
            #[cfg(target_os = "windows")]
            Self::Native(dict) => dict.check(word).next().is_none(),
        }
    }
    pub(super) fn suggest(&self, word: &str) -> Vec<String> {
        match self {
            Self::Files(dict) => {
                let mut out = Vec::new();
                dict.suggest(word, &mut out);
                out
            }
            #[cfg(target_os = "windows")]
            Self::Native(dict) => dict.suggest(word),
        }
    }
}

// Read only regular local files. Hunspell's SET directive also covers older
// dictionaries distributed in single-byte encodings.
fn dictionary_file(path: &Path) -> Option<Vec<u8>> {
    const LIMIT: u64 = 64 * 1024 * 1024;
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return None;
    }
    let mut buffer = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut buffer)
        .ok()?;
    (buffer.len() as u64 <= LIMIT).then_some(buffer)
}
fn load(path: &Path) -> Option<Checker> {
    let aff = dictionary_file(&path.with_extension("aff"))?;
    let dic = dictionary_file(path)?;
    let charset = aff.split(|&byte| byte == b'\n').find_map(|line| {
        let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        let mut tokens = line
            .split(u8::is_ascii_whitespace)
            .filter(|v| !v.is_empty());
        (tokens.next()? == b"SET").then(|| tokens.next()).flatten()
    });
    let encoding = charset.map_or(Some(UTF_8), Encoding::for_label)?;
    let (aff, _, bad_aff) = encoding.decode(&aff);
    let (dic, _, bad_dic) = encoding.decode(&dic);
    if bad_aff || bad_dic {
        return None;
    }
    Dictionary::new(&aff, &dic)
        .ok()
        .map(Box::new)
        .map(Checker::Files)
}

impl Catalog {
    pub(super) fn discover() -> Self {
        let mut catalog = Self::default();
        for variable in ["MYSPELL_DICT_DIR", "DICPATH"] {
            if let Some(paths) = env::var_os(variable) {
                for path in env::split_paths(&paths) {
                    catalog.scan(&path);
                }
            }
        }
        #[cfg(target_os = "windows")]
        for locale in spellkit::Checker::available_locales() {
            catalog.0.entry(locale).or_insert(Source::Native);
        }
        let mut dirs = Vec::new();
        dirs.extend(dirs::data_dir());
        #[cfg(not(target_os = "windows"))]
        if let Some(paths) = env::var_os("XDG_DATA_DIRS") {
            dirs.extend(env::split_paths(&paths));
        }
        #[cfg(not(target_os = "windows"))]
        dirs.extend([
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ]);
        for base in dirs {
            for name in ["hunspell", "myspell", "myspell/dicts"] {
                catalog.scan(&base.join(name));
            }
        }
        // Portable archives carry a fallback dictionary. Prefer the user's
        // and system dictionaries, and never search the working directory.
        if let Ok(exe) = env::current_exe() {
            catalog.scan_portable(&exe);
        }
        catalog
    }

    pub(super) fn scan_portable(&mut self, exe: &Path) {
        if let Some(base) = exe.parent() {
            self.scan(&base.join("share/hunspell"));
        }
    }

    pub(super) fn scan(&mut self, dir: &Path) {
        if !dir.is_absolute() {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|s| s != "dic")
                || !path.is_file()
                || !path.with_extension("aff").is_file()
            {
                continue;
            }
            if let Some(tag) = path.file_stem().and_then(|v| v.to_str())
                && tag.len() <= 64
                && tag
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '@' | '.'))
            {
                self.0.entry(tag.to_owned()).or_insert(Source::Files(path));
            }
        }
    }

    pub(super) fn languages(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }
    pub(super) fn open(&self, key: &str) -> Option<Checker> {
        match self.0.get(key)? {
            Source::Files(path) => load(path),
            #[cfg(target_os = "windows")]
            Source::Native => spellkit::Checker::with_locale(key)
                .ok()
                .map(Checker::Native),
        }
    }
}
