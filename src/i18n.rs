//! Interface translations. OCR model languages are configured separately.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use log::warn;

#[path = "i18n_keys.rs"]
pub mod keys;

const ENGLISH: &str = include_str!("../locales/en.toml");
const RUSSIAN: &str = include_str!("../locales/ru.toml");
type Messages = HashMap<String, String>;

static TRANSLATIONS: OnceLock<Translations> = OnceLock::new();

struct Translations {
    selected: Messages,
    english: Messages,
}

impl Translations {
    fn load(language: &str, directory: Option<&Path>) -> Self {
        let locale = normalize_locale(language);
        let language = locale.split('-').next().unwrap_or("en");
        let mut english = parse_catalog(ENGLISH).expect("invalid embedded English translations");
        if let Some(directory) = directory {
            overlay_file(&mut english, &directory.join("en.toml"));
        }

        let mut selected = match language {
            "en" => Messages::new(),
            "ru" => parse_catalog(RUSSIAN).expect("invalid embedded Russian translations"),
            _ => Messages::new(),
        };
        if language != "en"
            && let Some(directory) = directory
        {
            overlay_file(&mut selected, &directory.join(format!("{language}.toml")));
        }
        if let Some(directory) = directory {
            for (index, _) in locale.match_indices('-') {
                let variant = &locale[..index];
                if variant == language {
                    continue;
                }
                let target = if language == "en" {
                    &mut english
                } else {
                    &mut selected
                };
                overlay_file(target, &directory.join(format!("{variant}.toml")));
            }
            if locale != language {
                let target = if language == "en" {
                    &mut english
                } else {
                    &mut selected
                };
                overlay_file(target, &directory.join(format!("{locale}.toml")));
            }
        }
        Self { selected, english }
    }

    fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.selected
            .get(key)
            .or_else(|| self.english.get(key))
            .map(String::as_str)
            .unwrap_or(key)
    }
}

/// Normalize locale variants and reject paths and invalid language tags.
fn normalize_locale(locale: &str) -> String {
    let tag = locale
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .replace('_', "-");
    let parts: Vec<_> = tag.split('-').collect();
    if !(2..=8).contains(&parts[0].len())
        || !parts[0].bytes().all(|c| c.is_ascii_alphabetic())
        || parts
            .iter()
            .skip(1)
            .any(|p| p.is_empty() || p.len() > 8 || !p.bytes().all(|c| c.is_ascii_alphanumeric()))
    {
        return "en".to_owned();
    }
    parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            if i > 0 && part.len() == 2 && part.bytes().all(|c| c.is_ascii_alphabetic()) {
                part.to_ascii_uppercase()
            } else if i > 0 && part.len() == 4 && part.bytes().all(|c| c.is_ascii_alphabetic()) {
                let mut script = part.to_ascii_lowercase();
                script[..1].make_ascii_uppercase();
                script
            } else {
                part.to_ascii_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

fn parse_catalog(source: &str) -> Result<Messages, String> {
    let table = source.parse::<toml::Table>().map_err(|e| e.to_string())?;
    fn flatten(prefix: &str, table: toml::Table, result: &mut Messages) -> Result<(), String> {
        for (key, value) in table {
            let key = if prefix.is_empty() {
                key
            } else {
                format!("{prefix}.{key}")
            };
            match value {
                toml::Value::String(value) => {
                    if result.insert(key.clone(), value).is_some() {
                        return Err(format!("duplicate translation key: {key}"));
                    }
                }
                toml::Value::Table(table) => flatten(&key, table, result)?,
                _ => return Err(format!("translation is not text: {key}")),
            }
        }
        Ok(())
    }
    let mut result = Messages::new();
    flatten("", table, &mut result)?;
    Ok(result)
}

fn overlay_file(messages: &mut Messages, path: &Path) {
    match std::fs::read_to_string(path) {
        Ok(source) => match parse_catalog(&source) {
            Ok(overrides) => messages.extend(overrides),
            Err(error) => warn!("invalid translation file {}: {error}", path.display()),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => warn!("cannot read translation file {}: {error}", path.display()),
    }
}

fn selected_language(configured: &str, system_locale: Option<&str>) -> String {
    if configured.eq_ignore_ascii_case("auto") {
        normalize_locale(system_locale.unwrap_or("en"))
    } else {
        normalize_locale(configured)
    }
}

/// Load translations after configuration and logging have been initialized.
pub fn init() {
    let configured = &crate::config::get().general.language;
    let system_locale = sys_locale::get_locale();
    let language = selected_language(configured, system_locale.as_deref());
    let directory = dirs::config_dir().map(|p| p.join("LumineCapture").join("locales"));
    let _ = TRANSLATIONS.set(Translations::load(&language, directory.as_deref()));
}

/// Resolve a message in the configured locale, then English, then return the key itself.
pub fn tr(key: &str) -> &str {
    TRANSLATIONS
        .get()
        .map_or(key, |translations| translations.get(key))
}

/// Replace named placeholders in a translated message, without interpreting values as templates.
pub fn format_message(template: &str, values: &[(&str, &str)]) -> String {
    let mut result = String::new();
    let mut remaining = template;
    while let Some(start) = remaining.find('{') {
        result.push_str(&remaining[..start]);
        let rest = &remaining[start + 1..];
        let Some(end) = rest.find('}') else {
            result.push_str(&remaining[start..]);
            return result;
        };
        let name = &rest[..end];
        if let Some((_, value)) = values.iter().find(|(key, _)| *key == name) {
            result.push_str(value);
        } else {
            result.push('{');
            result.push_str(name);
            result.push('}');
        }
        remaining = &rest[end + 1..];
    }
    result.push_str(remaining);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_codes_are_normalized_and_safe() {
        assert_eq!(normalize_locale("ru_RU.UTF-8"), "ru-RU");
        assert_eq!(normalize_locale("EN-us"), "en-US");
        assert_eq!(normalize_locale("de"), "de");
        assert_eq!(normalize_locale("zh_Hant_TW.UTF-8"), "zh-Hant-TW");
        assert_eq!(normalize_locale("../../other"), "en");
        assert_eq!(selected_language("auto", Some("ru_RU.UTF-8")), "ru-RU");
        assert_eq!(selected_language("auto", None), "en");
        assert_eq!(selected_language("de", Some("ru_RU")), "de");
    }

    #[test]
    fn embedded_translations_and_fallbacks() {
        let translations = Translations::load("ru", None);
        assert_eq!(translations.get("ocr.scan_all"), "Распознать всё");
        assert_eq!(translations.get("unknown.key"), "unknown.key");
        let english = Translations::load("de", None);
        assert_eq!(english.get("ocr.scan_all"), "Scan all");
        assert_eq!(
            Translations::load("en", None).get("ocr.scan_all"),
            "Scan all"
        );
    }

    #[test]
    fn user_overrides_and_missing_translations() {
        let dir = std::env::temp_dir().join(format!("lumine-i18n-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ru.toml"), "[ocr]\nscan_all = 'Мой перевод'\n").unwrap();
        std::fs::write(
            dir.join("en.toml"),
            "[custom]\nmessage = 'English override'\n",
        )
        .unwrap();
        let ru = Translations::load("ru", Some(&dir));
        assert_eq!(ru.get("ocr.scan_all"), "Мой перевод");
        assert_eq!(ru.get("ocr.reading"), "Распознавание текста...");
        assert_eq!(ru.get("custom.message"), "English override");
        assert_eq!(ru.get("missing.key"), "missing.key");
        assert_eq!(
            std::fs::read_to_string(dir.join("ru.toml")).unwrap(),
            "[ocr]\nscan_all = 'Мой перевод'\n"
        );
        std::fs::write(dir.join("de.toml"), "[ocr]\nscan_all = 'Alles lesen'\n").unwrap();
        std::fs::write(dir.join("de-DE.toml"), "[ocr]\nreading = 'Regional'\n").unwrap();
        std::fs::write(dir.join("zh.toml"), "[ocr]\nreading = 'base'\n").unwrap();
        std::fs::write(dir.join("zh-Hant.toml"), "[ocr]\nreading = 'script'\n").unwrap();
        let zh = Translations::load("zh-Hant-TW", Some(&dir));
        assert_eq!(zh.get("ocr.reading"), "script");
        let de = Translations::load("de_DE", Some(&dir));
        assert_eq!(de.get("ocr.scan_all"), "Alles lesen");
        assert_eq!(de.get("ocr.reading"), "Regional");
        assert_eq!(de.get("general.copied"), "Copied");
        std::fs::write(dir.join("ru.toml"), "[ocr\n").unwrap();
        let invalid = Translations::load("ru", Some(&dir));
        assert_eq!(invalid.get("ocr.scan_all"), "Распознать всё");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn placeholders_can_be_reordered_and_values_are_not_reparsed() {
        assert_eq!(
            format_message("{close} / {copy}", &[("copy", "Ctrl+C"), ("close", "Esc")]),
            "Esc / Ctrl+C"
        );
        assert_eq!(
            format_message("{copy} {missing}", &[("copy", "{missing}")]),
            "{missing} {missing}"
        );
    }

    #[test]
    fn english_catalog_contains_all_used_keys() {
        let english = parse_catalog(ENGLISH).unwrap();
        for key in keys::ALL {
            assert!(
                english.contains_key(*key),
                "missing English translation: {key}"
            );
        }
    }

    #[test]
    fn embedded_template_placeholders_match() {
        let english = parse_catalog(ENGLISH).unwrap();
        let russian = parse_catalog(RUSSIAN).unwrap();
        for (key, placeholders) in [
            ("notice.also_saved", &["{path}"][..]),
            ("notice.pin_controls", &["{copy}", "{close}"][..]),
            ("color.copied_value", &["{value}"][..]),
            ("color.copy_error", &["{error}"][..]),
        ] {
            for placeholder in placeholders {
                assert!(english[key].contains(placeholder));
                assert!(russian[key].contains(placeholder));
            }
        }
    }

    #[test]
    fn invalid_catalogs_are_rejected() {
        assert!(parse_catalog("[ocr]\nscan_all = 42").is_err());
        assert!(parse_catalog("[ocr\n").is_err());
    }
}
