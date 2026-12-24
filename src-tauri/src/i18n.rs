//! Traductions partagées avec l'interface (`src/i18n`).
//!
//! La source est le français : la clé est le texte français lui-même. Toute
//! autre langue système utilise l'anglais.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Fr,
    #[default]
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
        }
    }

    /// Langue d'affichage de Windows.
    pub fn system() -> Self {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // SAFETY: fonction sans paramètre. Les 10 bits de poids faible
            // portent la langue principale ; 0x0C est le français.
            if unsafe { GetUserDefaultUILanguage() } & 0x3FF == 0x0C {
                return Lang::Fr;
            }
        }
        Lang::En
    }
}

fn english() -> &'static HashMap<String, String> {
    static CATALOG: OnceLock<HashMap<String, String>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../src/i18n/en.json")).unwrap_or_default()
    })
}

#[derive(Deserialize, Default)]
struct Labels {
    fields: HashMap<String, String>,
    values: HashMap<String, String>,
    enums: Vec<String>,
}

fn labels() -> &'static Labels {
    static LABELS: OnceLock<Labels> = OnceLock::new();
    LABELS.get_or_init(|| {
        serde_json::from_str(include_str!("../../src/i18n/labels.json")).unwrap_or_default()
    })
}

/// Traduit un texte source français.
pub fn tr(lang: Lang, text: &str) -> String {
    match lang {
        Lang::Fr => text.to_string(),
        Lang::En => english()
            .get(text)
            .cloned()
            .unwrap_or_else(|| text.to_string()),
    }
}

pub fn tr_params(lang: Lang, text: &str, params: &BTreeMap<String, String>) -> String {
    params.iter().fold(tr(lang, text), |out, (key, value)| {
        out.replace(&format!("{{{key}}}"), value)
    })
}

/// Libellé d'un champ technique.
pub fn field_label(lang: Lang, key: &str) -> String {
    match labels().fields.get(key) {
        Some(label) => tr(lang, label),
        None => key.replace('_', " "),
    }
}

fn bytes(lang: Lang, value: f64) -> String {
    let units = match lang {
        Lang::Fr => ["o", "Ko", "Mo", "Go", "To"],
        Lang::En => ["B", "KB", "MB", "GB", "TB"],
    };
    let mut value = value;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", units[0])
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

/// Met en forme une valeur d'après le suffixe de sa clé. `null` est toujours
/// affiché comme indisponible, jamais comme zéro.
pub fn format_value(lang: Lang, key: &str, value: &Value) -> String {
    match value {
        Value::Null => tr(lang, "Indisponible"),
        Value::Bool(true) => tr(lang, "Oui"),
        Value::Bool(false) => tr(lang, "Non"),
        Value::Number(number) => {
            let raw = number.as_f64().unwrap_or_default();
            if key.ends_with("_bytes_per_sec") {
                format!("{}/s", bytes(lang, raw))
            } else if key.ends_with("_bytes") {
                bytes(lang, raw)
            } else if key.ends_with("_percent") {
                format!("{number} %")
            } else if key.ends_with("_celsius") {
                format!("{number} °C")
            } else if key.ends_with("_mhz") {
                format!("{number} MHz")
            } else if key.ends_with("_mts") {
                format!("{number} MT/s")
            } else if key.ends_with("_mbps") {
                format!("{number} Mbit/s")
            } else if key.ends_with("_mwh") {
                format!("{number} mWh")
            } else if key.ends_with("_hz") {
                format!("{number} Hz")
            } else if key.ends_with("_secs") {
                let secs = raw as u64;
                format!(
                    "{} {} {} h {} min",
                    secs / 86_400,
                    if lang == Lang::Fr { "j" } else { "d" },
                    secs % 86_400 / 3600,
                    secs % 3600 / 60
                )
            } else {
                number.to_string()
            }
        }
        Value::String(text) => {
            if key.ends_with("_at") && text.len() == 20 && text.ends_with('Z') {
                format!("{} {} UTC", &text[..10], &text[11..16])
            } else if key == "driver_date" && text.len() == 20 {
                text[..10].to_string()
            } else if labels().enums.iter().any(|name| name == key) {
                labels()
                    .values
                    .get(text)
                    .map_or_else(|| text.clone(), |label| tr(lang, label))
            } else {
                text.clone()
            }
        }
        Value::Array(items) => {
            if items.is_empty() {
                "—".to_string()
            } else {
                items
                    .iter()
                    .map(|item| format_value(lang, key, item))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
        Value::Object(_) => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn catalogs_are_loaded() {
        assert!(english().len() > 100);
        assert!(labels().fields.len() > 100);
        assert_eq!(tr(Lang::En, "Oui"), "Yes");
        assert_eq!(tr(Lang::Fr, "Oui"), "Oui");
    }

    #[test]
    fn unavailable_is_distinct_from_zero() {
        assert_eq!(
            format_value(Lang::Fr, "free_bytes", &Value::Null),
            "Indisponible"
        );
        assert_eq!(format_value(Lang::Fr, "free_bytes", &json!(0)), "0 o");
        assert_eq!(
            format_value(Lang::En, "free_bytes", &json!(1_610_612_736u64)),
            "1.5 GB"
        );
    }

    #[test]
    fn every_label_and_value_is_translated() {
        for text in labels().fields.values().chain(labels().values.values()) {
            assert!(english().contains_key(text), "traduction absente : {text}");
        }
    }

    /// Chaque champ émis par un collecteur doit avoir un libellé.
    #[test]
    fn every_collected_field_has_a_label() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/collect/scripts");
        let mut missing = Vec::new();
        for entry in std::fs::read_dir(dir).expect("scripts").flatten() {
            if entry.file_name() == "_prelude.ps1" {
                continue;
            }
            let script = std::fs::read_to_string(entry.path()).expect("script");
            for part in script.split(['\n', ';', '{']) {
                let Some((key, _)) = part.split_once(" = ") else {
                    continue;
                };
                let key = key.trim();
                let is_field = key.contains(|c: char| c.is_ascii_lowercase())
                    && key
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                if is_field && !labels().fields.contains_key(key) {
                    missing.push(key.to_string());
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "libellés absents : {missing:?}");
    }
}
