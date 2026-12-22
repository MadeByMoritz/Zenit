// SPDX-License-Identifier: LicenseRef-MOL-1.0
// Standalone tools must also work outside an Orbit session.
use std::{env, path::PathBuf, sync::OnceLock};

fn resolve(setting: Option<&str>, get: impl Fn(&str) -> Option<String>) -> bool {
    if let Some("de" | "en") = setting {
        return setting == Some("de");
    }
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(get)
        .find(|v| !v.trim().is_empty())
        .is_some_and(|v| {
            v.to_ascii_lowercase()
                .split(['_', '-', '.', ':', '@'])
                .next()
                == Some("de")
        })
}
pub fn german() -> bool {
    static DE: OnceLock<bool> = OnceLock::new();
    *DE.get_or_init(|| {
        let dir = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|v| PathBuf::from(v).join(".config")));
        let config = dir
            .map(|p| p.join("pinkstaros/desktop.toml"))
            .filter(|p| {
                p.is_absolute() && p.metadata().is_ok_and(|m| m.is_file() && m.len() < 1048576)
            })
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| toml::from_str::<toml::Table>(&s).ok());
        let setting = config
            .as_ref()
            .and_then(|t| t.get("locale")?.get("language")?.as_str());
        resolve(setting, |k| env::var(k).ok())
    })
}

#[test]
fn language_precedence() {
    assert!(resolve(Some("de"), |_| Some("en".into())));
    assert!(!resolve(Some("en"), |_| Some("de".into())));
    assert!(resolve(None, |k| (k == "LANGUAGE").then(|| "de:de@orbit".into())));
    assert!(!resolve(Some("system"), |k| Some(if k == "LANGUAGE" {
        String::new()
    } else {
        "en_US.UTF-8".into()
    })));
}
