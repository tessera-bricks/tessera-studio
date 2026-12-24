//! The web addresses Tessera downloads from, kept in the published `version.json` (block `links`) so that they can be
//! changed without a new release if a site moves or goes away. What was last read is kept in the data folder
//! (`links.json`); without it, or when the file says nothing, the addresses built in below are used.
//!
//! ```json
//! "links": {
//!   "ldraw": { "site": "https://…", "updates_page": "https://…",
//!              "complete_zip": ["https://…", "https://mirror…"], "unofficial_zip": ["https://…"],
//!              "release_zip": "https://…/lcad{code}.zip" },
//!   "rebrickable": { "site": "https://…", "elements": "https://…", "color_mappings": "https://…", "part_relationships": "https://…" }
//! }
//! ```
//!
//! Only `https://` addresses are accepted: the file is a source of downloads.

use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Links {
    pub ldraw_site: String,
    pub ldraw_updates_page: String,
    /// Tried in this order.
    pub ldraw_complete_zip: Vec<String>,
    pub ldraw_unofficial_zip: Vec<String>,
    /// With `{code}` for the release (`2610`).
    pub ldraw_release_zip: String,
    pub rebrickable_site: String,
    pub rebrickable_elements: String,
    pub rebrickable_color_mappings: String,
    pub rebrickable_part_relationships: String,
}

impl Default for Links {
    fn default() -> Links {
        let cdn = "https://cdn.rebrickable.com/media/downloads";
        Links {
            ldraw_site: "https://library.ldraw.org/".into(),
            ldraw_updates_page: "https://library.ldraw.org/updates".into(),
            ldraw_complete_zip: vec!["https://library.ldraw.org/library/updates/complete.zip".into()],
            ldraw_unofficial_zip: vec!["https://library.ldraw.org/library/unofficial/ldrawunf.zip".into()],
            ldraw_release_zip: "https://library.ldraw.org/library/updates/lcad{code}.zip".into(),
            rebrickable_site: "https://rebrickable.com/downloads/".into(),
            rebrickable_elements: format!("{cdn}/elements.csv.gz"),
            rebrickable_color_mappings: format!("{cdn}/color_mappings.csv.gz"),
            rebrickable_part_relationships: format!("{cdn}/part_relationships.csv.gz"),
        }
    }
}

fn https(v: &serde_json::Value) -> Option<String> {
    v.as_str().filter(|s| s.starts_with("https://")).map(str::to_string)
}

/// One address or a list of them; the ones that are not `https://` are dropped; `None` if nothing is left.
fn https_list(v: Option<&serde_json::Value>) -> Option<Vec<String>> {
    let list: Vec<String> = match v? {
        serde_json::Value::Array(a) => a.iter().filter_map(https).collect(),
        one => https(one).into_iter().collect(),
    };
    (!list.is_empty()).then_some(list)
}

impl Links {
    /// The built-in addresses with those of `json` (a whole `version.json`, or its `links` block) laid over them.
    pub fn parse(json: &str) -> Links {
        let mut links = Links::default();
        let Ok(root) = serde_json::from_str::<serde_json::Value>(json) else { return links };
        let block = root.get("links").unwrap_or(&root);
        if let Some(ld) = block.get("ldraw") {
            if let Some(s) = ld.get("site").and_then(https) {
                links.ldraw_site = s;
            }
            if let Some(s) = ld.get("updates_page").and_then(https) {
                links.ldraw_updates_page = s;
            }
            if let Some(l) = https_list(ld.get("complete_zip")) {
                links.ldraw_complete_zip = l;
            }
            if let Some(l) = https_list(ld.get("unofficial_zip")) {
                links.ldraw_unofficial_zip = l;
            }
            if let Some(s) = ld.get("release_zip").and_then(https).filter(|s| s.contains("{code}")) {
                links.ldraw_release_zip = s;
            }
        }
        if let Some(rb) = block.get("rebrickable") {
            for (key, slot) in [
                ("site", &mut links.rebrickable_site),
                ("elements", &mut links.rebrickable_elements),
                ("color_mappings", &mut links.rebrickable_color_mappings),
                ("part_relationships", &mut links.rebrickable_part_relationships),
            ] {
                if let Some(s) = rb.get(key).and_then(https) {
                    *slot = s;
                }
            }
        }
        links
    }

    pub fn release_zip(&self, code: &str) -> String {
        self.ldraw_release_zip.replace("{code}", code)
    }
}

static CURRENT: Mutex<Option<Links>> = Mutex::new(None);

fn cache_file() -> Option<std::path::PathBuf> {
    crate::config::data_dir().map(|d| d.join("links.json"))
}

/// The addresses to use now: what was last read, else the built-in ones.
pub fn get() -> Links {
    let Ok(mut slot) = CURRENT.lock() else { return Links::default() };
    slot.get_or_insert_with(|| cache_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Links::parse(&t)).unwrap_or_default()).clone()
}

/// Keeps what the version file says (it is stored as it was read, and checked again whenever it is used).
pub fn remember(json: &str) {
    if serde_json::from_str::<serde_json::Value>(json).ok().and_then(|v| v.get("links").cloned()).is_none() {
        return;
    }
    if let Ok(mut slot) = CURRENT.lock() {
        *slot = Some(Links::parse(json));
    }
    if let Some(file) = cache_file() {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_read_gives_the_built_in_addresses() {
        assert_eq!(Links::parse("not json"), Links::default());
        assert_eq!(Links::parse(r#"{ "version": "0.2.0" }"#), Links::default());
    }

    #[test]
    fn the_file_replaces_what_it_names_and_only_with_https() {
        let json = r#"{ "links": { "ldraw": { "complete_zip": ["https://a.org/c.zip", "http://b.org/c.zip"], "site": "ftp://x", "release_zip": "https://a.org/no-code.zip" },
                        "rebrickable": { "color_mappings": "https://c.org/color_mappings.csv.gz" } } }"#;
        let l = Links::parse(json);
        assert_eq!(l.ldraw_complete_zip, vec!["https://a.org/c.zip".to_string()]);
        assert_eq!(l.ldraw_site, Links::default().ldraw_site);
        assert_eq!(l.ldraw_release_zip, Links::default().ldraw_release_zip, "a release address without {{code}} is refused");
        assert_eq!(l.rebrickable_color_mappings, "https://c.org/color_mappings.csv.gz");
        assert_eq!(l.rebrickable_elements, Links::default().rebrickable_elements);
        assert_eq!(l.release_zip("2610"), "https://library.ldraw.org/library/updates/lcad2610.zip");
    }
}
