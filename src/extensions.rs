//! Read-only inventory of macOS Quick Look generators, Spotlight importers,
//! Safari app extensions, and Chromium-family browser extensions. Never
//! modifies browser profiles or deletes plugins directly — offers Reveal.

use crate::locale::text as l;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Browser,
    Safari,
    QuickLook,
    Spotlight,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Browser => l("Browser extensions", "Nettleserutvidelser"),
            Self::Safari => l("Safari extensions", "Safari-utvidelser"),
            Self::QuickLook => l("Quick Look plugins", "Hurtigvisning-tillegg"),
            Self::Spotlight => l("Spotlight importers", "Spotlight-importører"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionItem {
    pub kind: Kind,
    pub host: String,
    pub name: String,
    pub version: Option<String>,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub items: Vec<ExtensionItem>,
}

pub fn scan() -> Inventory {
    let home = crate::cleanup::gate::home().unwrap_or_default();
    scan_roots(&home, Path::new("/Library"), Path::new("/Applications"))
}

pub fn scan_roots(home: &Path, system_library: &Path, applications: &Path) -> Inventory {
    let mut items = Vec::new();
    // Quick Look generators
    for (dir, scope) in [
        (home.join("Library/QuickLook"), l("User Library", "Brukerbibliotek")),
        (system_library.join("QuickLook"), l("System Library", "Systembibliotek")),
    ] {
        collect_bundle_ext(&dir, "qlgenerator", Kind::QuickLook, scope, &mut items);
    }
    // Spotlight importers
    for (dir, scope) in [
        (home.join("Library/Spotlight"), l("User Library", "Brukerbibliotek")),
        (system_library.join("Spotlight"), l("System Library", "Systembibliotek")),
    ] {
        collect_bundle_ext(&dir, "mdimporter", Kind::Spotlight, scope, &mut items);
    }
    // Safari app extensions inside installed .app bundles
    for app_dir in [applications.to_path_buf(), home.join("Applications")] {
        collect_safari_extensions(&app_dir, &mut items);
    }
    // Chromium-family browsers (read-only manifest inspection)
    let app_support = home.join("Library/Application Support");
    let browsers = [
        ("Google Chrome", "Google/Chrome"),
        ("Arc", "Arc/User Data"),
        ("Brave", "BraveSoftware/Brave-Browser"),
        ("Microsoft Edge", "Microsoft Edge"),
    ];
    for (browser_name, rel) in browsers {
        let base = app_support.join(rel);
        for profile in ["Default", "Profile 1"] {
            let ext_root = base.join(profile).join("Extensions");
            if ext_root.is_dir() {
                collect_chromium_extensions(&ext_root, browser_name, &mut items);
            }
        }
    }

    items.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.host.to_lowercase().cmp(&b.host.to_lowercase()))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    items.dedup_by(|a, b| a.path == b.path);
    Inventory { items }
}

fn collect_bundle_ext(dir: &Path, ext: &str, kind: Kind, host: &str, out: &mut Vec<ExtensionItem>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) != Some(ext) {
            continue;
        }
        let name = p
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push(ExtensionItem {
            kind,
            host: host.to_string(),
            name,
            version: None,
            path: p,
        });
    }
}

fn collect_safari_extensions(app_dir: &Path, out: &mut Vec<ExtensionItem>) {
    let Ok(entries) = std::fs::read_dir(app_dir) else { return };
    for e in entries.flatten() {
        let app = e.path();
        if app.extension().and_then(|s| s.to_str()) != Some("app") {
            continue;
        }
        let plugins = app.join("Contents/PlugIns");
        let Ok(plugs) = std::fs::read_dir(&plugins) else { continue };
        let app_name = app
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        for pe in plugs.flatten() {
            let appex = pe.path();
            if appex.extension().and_then(|s| s.to_str()) != Some("appex") {
                continue;
            }
            let plist_path = appex.join("Contents/Info.plist");
            let Ok(raw) = std::fs::read(&plist_path) else { continue };
            let text = String::from_utf8_lossy(&raw);
            if !text.contains("com.apple.Safari") {
                continue;
            }
            let name = appex
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| app_name.clone());
            out.push(ExtensionItem {
                kind: Kind::Safari,
                host: app_name.clone(),
                name,
                version: None,
                path: appex,
            });
        }
    }
}

fn collect_chromium_extensions(ext_root: &Path, browser: &str, out: &mut Vec<ExtensionItem>) {
    let Ok(ext_dirs) = std::fs::read_dir(ext_root) else { return };
    for ext_entry in ext_dirs.flatten() {
        let ext_path = ext_entry.path();
        if !ext_path.is_dir() {
            continue;
        }
        let ext_id = ext_entry.file_name().to_string_lossy().into_owned();
        if ext_id.starts_with('.') {
            continue;
        }
        let Ok(versions) = std::fs::read_dir(&ext_path) else { continue };
        let mut ver_dirs: Vec<PathBuf> = versions
            .flatten()
            .map(|v| v.path())
            .filter(|p| p.is_dir())
            .collect();
        ver_dirs.sort();
        let Some(latest_dir) = ver_dirs.pop() else { continue };
        let manifest_path = latest_dir.join("manifest.json");
        let Ok(raw) = std::fs::read_to_string(&manifest_path) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        let raw_name = v["name"].as_str().unwrap_or(&ext_id);
        let name = resolve_chromium_msg(&latest_dir, raw_name).unwrap_or_else(|| ext_id.clone());
        let version = v["version"].as_str().map(str::to_string);
        out.push(ExtensionItem {
            kind: Kind::Browser,
            host: browser.to_string(),
            name,
            version,
            path: latest_dir,
        });
    }
}

fn resolve_chromium_msg(ext_dir: &Path, raw_name: &str) -> Option<String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Some(inner) = trimmed.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) else {
        return Some(trimmed.to_string());
    };
    for locale in ["en", "en_US", "en_GB"] {
        let p = ext_dir.join("_locales").join(locale).join("messages.json");
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        if let Some(obj) = json.as_object() {
            for (k, val) in obj {
                if k.eq_ignore_ascii_case(inner) {
                    if let Some(msg) = val["message"].as_str() {
                        if !msg.trim().is_empty() {
                            return Some(msg.trim().to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_quicklook_spotlight_and_chromium_manifests_with_i18n() {
        let root = std::env::temp_dir().join(format!(
            "tidegauge-ext-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let home = root.join("home");
        let sys = root.join("sys");
        let apps = root.join("apps");
        std::fs::create_dir_all(home.join("Library/QuickLook/SyntaxHighlight.qlgenerator")).unwrap();
        std::fs::create_dir_all(sys.join("Spotlight/Markdown.mdimporter")).unwrap();
        let ext = home.join("Library/Application Support/Google/Chrome/Default/Extensions/abcdef123/1.2.3");
        std::fs::create_dir_all(ext.join("_locales/en")).unwrap();
        std::fs::write(
            ext.join("manifest.json"),
            r#"{"name":"__MSG_extName__","version":"1.2.3"}"#,
        )
        .unwrap();
        std::fs::write(
            ext.join("_locales/en/messages.json"),
            r#"{"extName":{"message":"Sample Helper"}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(&apps).unwrap();

        let inv = scan_roots(&home, &sys, &apps);
        assert_eq!(inv.items.len(), 3);
        assert!(inv.items.iter().any(|i| i.kind == Kind::QuickLook && i.name == "SyntaxHighlight"));
        assert!(inv.items.iter().any(|i| i.kind == Kind::Spotlight && i.name == "Markdown"));
        assert!(inv
            .items
            .iter()
            .any(|i| i.kind == Kind::Browser && i.name == "Sample Helper" && i.version.as_deref() == Some("1.2.3")));

        std::fs::remove_dir_all(root).unwrap();
    }
}
