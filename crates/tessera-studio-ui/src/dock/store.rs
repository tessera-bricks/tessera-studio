//! Keeping the layouts between runs: a small text file per mode.

use super::{Dock, Item, Place, Side};
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn write(path: &Path, text: &str) -> bool {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, text).is_ok()
}

/// In a browser the "path" is a name in the page's local storage.
#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[cfg(target_arch = "wasm32")]
fn read(path: &Path) -> Option<String> {
    storage()?.get_item(path.to_str()?).ok()?
}

#[cfg(target_arch = "wasm32")]
fn write(path: &Path, text: &str) -> bool {
    path.to_str().zip(storage()).is_some_and(|(name, s)| s.set_item(name, text).is_ok())
}

fn encode_items(items: &[Item]) -> String {
    let mut out = String::new();
    for i in items {
        let place = match i.place {
            Place::Rail(Side::Left) => "rail-left".to_string(),
            Place::Rail(Side::Right) => "rail-right".to_string(),
            Place::Dock(Side::Left) => "dock-left".to_string(),
            Place::Dock(Side::Right) => "dock-right".to_string(),
            Place::Float(p) => format!("float {} {}", p[0], p[1]),
        };
        out.push_str(&format!("{} {} {} {} {}", i.id, i.open as u8, i.folded as u8, i.width, place));
        if i.height > 0.0 {
            out.push_str(&format!(" h={}", i.height));
        }
        out.push('\n');
    }
    out
}

/// Reads item lines back onto the panels of `factory`: unknown ids are dropped, panels the text
/// does not mention are put where the code defines them.
pub(super) fn decode_items(text: &str, factory: &[Item]) -> Vec<Item> {
    let mut items: Vec<Item> = vec![];
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        let Some(base) = w.first().and_then(|id| factory.iter().find(|f| f.id == *id)) else { continue };
        if w.len() < 5 || items.iter().any(|i| i.id == base.id) {
            continue;
        }
        let place = match (w[4], w.get(5), w.get(6)) {
            ("rail-left", ..) => Place::Rail(Side::Left),
            ("rail-right", ..) => Place::Rail(Side::Right),
            ("dock-left", ..) => Place::Dock(Side::Left),
            ("dock-right", ..) => Place::Dock(Side::Right),
            ("float", Some(x), Some(y)) => match (x.parse(), y.parse()) {
                (Ok(x), Ok(y)) => Place::Float([x, y]),
                _ => continue,
            },
            _ => continue,
        };
        let mut item = base.clone();
        item.place = place;
        item.open = w[1] == "1";
        item.folded = w[2] == "1";
        item.width = w[3].parse().unwrap_or(item.width);
        item.height = w.iter().find_map(|v| v.strip_prefix("h=")?.parse().ok()).unwrap_or(item.height);
        items.push(item);
    }
    for (k, f) in factory.iter().enumerate() {
        if !items.iter().any(|i| i.id == f.id) {
            // before the first panel the code places after it, so that a new one is not lost at the bottom
            let at = items.iter().position(|i| i.place == f.place && factory[k + 1..].iter().any(|n| n.id == i.id));
            items.insert(at.unwrap_or(items.len()), f.clone());
        }
    }
    items
}

impl Dock {
    /// What is kept between runs: the layout in use, the default one and the profiles.
    pub(super) fn store_text(&self) -> String {
        let mut out = format!("[current]\n{}[default]\n{}", encode_items(&self.items), encode_items(&self.default));
        for (name, l) in &self.profiles {
            out.push_str(&format!("[profile {name}]\n{}", encode_items(l)));
        }
        out
    }

    pub(super) fn load_store_text(&mut self, text: &str) {
        let mut sections: Vec<(String, String)> = vec![];
        for line in text.lines() {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                sections.push((name.to_string(), String::new()));
            } else if let Some((_, body)) = sections.last_mut() {
                body.push_str(line);
                body.push('\n');
            }
        }
        self.profiles.clear();
        for (name, body) in sections {
            let layout = decode_items(&body, &self.factory);
            match name.as_str() {
                "current" => self.items = layout,
                "default" => self.default = layout,
                _ => {
                    if let Some(p) = name.strip_prefix("profile ") {
                        self.profiles.push((p.to_string(), layout));
                    }
                }
            }
        }
    }

    /// Keeps this dock's layouts in `path`: reads them now if the file exists, writes them back
    /// whenever they change.
    pub fn persist_at(mut self, path: std::path::PathBuf) -> Dock {
        if let Some(text) = read(&path) {
            self.load_store_text(&text);
        }
        self.saved = self.store_text();
        self.store = Some(path);
        self
    }

    /// Keeps this dock's layouts under `key` (one per mode): a file of the config folder, or the
    /// local storage of the page.
    pub fn persist(self, key: &str) -> Dock {
        if cfg!(target_arch = "wasm32") {
            return self.persist_at(format!("tessera.layout-{key}").into());
        }
        match crate::config::config_dir() {
            Some(d) => self.persist_at(d.join(format!("layout-{key}.txt"))),
            None => self,
        }
    }

    pub(super) fn write_store(&mut self) {
        let Some(path) = &self.store else { return };
        let text = self.store_text();
        if text == self.saved {
            return;
        }
        if write(path, &text) {
            self.saved = text;
        }
    }
}

