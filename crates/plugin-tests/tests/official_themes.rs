//! 公式テーマ（`themes/*`）を本体のテーマエンジンで確かめる: インストールの検査に通る、文言（`locales/`）の
//! キーが言語ごとにそろう、テンプレートの `t()` のキーがどれも引ける、両方の言語で描画でき、キーの名前が
//! そのまま出ない

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use aegis_theme::{messages, ThemeEngine};

fn themes_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes")
}

fn themes() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(themes_dir())
        .unwrap()
        .flatten()
        .filter(|e| e.path().join("theme.json").is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    ids.sort();
    assert!(!ids.is_empty(), "no themes found");
    ids
}

fn locale_keys(theme_dir: &Path, lang: &str) -> Option<BTreeSet<String>> {
    let bytes = std::fs::read(theme_dir.join("locales").join(format!("{lang}.json"))).ok()?;
    Some(
        messages::parse_locale_file(&bytes)
            .unwrap_or_else(|e| panic!("{}/locales/{lang}.json: {e}", theme_dir.display()))
            .into_keys()
            .collect(),
    )
}

/// テンプレートの `t("…")` のキー
fn template_keys(theme_dir: &Path) -> Vec<(String, String)> {
    let mut keys = Vec::new();
    for entry in std::fs::read_dir(theme_dir.join("templates"))
        .unwrap()
        .flatten()
    {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "html") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        for part in src.split("t(\"").skip(1) {
            let key = part.split('"').next().unwrap();
            if key.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' || c == '-'
            }) {
                keys.push((
                    entry.file_name().to_string_lossy().to_string(),
                    key.to_string(),
                ));
            }
        }
    }
    keys
}

#[test]
fn every_theme_passes_the_install_check() {
    let engine = ThemeEngine::new(&themes_dir(), "default");
    for id in themes() {
        let manifest = engine
            .validate_theme_package(&themes_dir().join(&id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(manifest.id, id);
    }
}

#[test]
fn every_language_has_the_same_keys() {
    for id in themes() {
        let dir = themes_dir().join(&id);
        let Some(en) = locale_keys(&dir, "en") else {
            continue;
        };
        for lang in messages::LOCALES.iter().filter(|l| **l != "en") {
            assert_eq!(
                locale_keys(&dir, lang).as_ref(),
                Some(&en),
                "{id}/locales/{lang}.json must have the same keys as en.json"
            );
        }
    }
}

#[test]
fn every_key_a_template_uses_resolves() {
    for id in themes() {
        let dir = themes_dir().join(&id);
        let theme = messages::ThemeMessages::load(&dir, "en");
        for (file, key) in template_keys(&dir) {
            let plural = format!("{key}.one");
            let found = messages::lookup("en", &key).is_some()
                || messages::lookup("en", &plural).is_some()
                || theme.get(&key).is_some()
                || theme.get(&plural).is_some();
            assert!(
                found,
                "{id}/templates/{file}: t(\"{key}\") is neither built in nor in locales/"
            );
        }
    }
}

#[test]
fn every_theme_renders_in_both_languages_without_raw_keys() {
    for id in themes() {
        let dir = themes_dir().join(&id);
        let keys: BTreeSet<String> = template_keys(&dir)
            .into_iter()
            .map(|(_, key)| key)
            .filter(|key| key.starts_with("theme."))
            .collect();
        for lang in messages::LOCALES {
            let engine = ThemeEngine::new(&themes_dir(), &id).with_locale(lang);
            for template in ["index.html", "404.html"] {
                if !dir.join("templates").join(template).is_file() {
                    continue;
                }
                let html = engine
                    .render(template, &Default::default())
                    .unwrap_or_else(|e| panic!("{id}/{template} ({lang}): {e}"));
                assert!(
                    html.contains(&format!("lang=\"{lang}\"")),
                    "{id}/{template} ({lang}): no lang attribute"
                );
                for key in &keys {
                    assert!(
                        !html.contains(key.as_str()),
                        "{id}/{template} ({lang}) shows the key {key}"
                    );
                }
            }
        }
    }
}
