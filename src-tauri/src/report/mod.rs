//! Moteur de rapports unifié : audit, synthèse et exports HTML, JSON, TXT.

pub mod anonymize;
mod render;

use crate::collect::{Category, Collector, Section};
use crate::findings::{analyze, Finding, State};
use crate::i18n::{tr, tr_params, Lang};
use crate::util::{now_iso, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Html,
    Json,
    Txt,
}

impl Format {
    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "html" => Some(Format::Html),
            "json" => Some(Format::Json),
            "txt" => Some(Format::Txt),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Html => "html",
            Format::Json => "json",
            Format::Txt => "txt",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Summary {
    pub critical: usize,
    pub warning: usize,
    pub unknown: usize,
    pub not_applicable: usize,
    pub ok: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    /// Version du contrat JSON, incrémentée à chaque rupture.
    pub schema_version: u32,
    pub generator: String,
    pub generated_at: String,
    pub language: Lang,
    pub anonymized: bool,
    /// Un audit non élevé contient davantage de données indisponibles.
    pub elevated: bool,
    pub host_name: Option<String>,
    pub summary: Summary,
    /// Constats, textes déjà traduits.
    pub findings: Vec<Finding>,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub language: Lang,
    pub anonymize: bool,
}

/// Assemble un rapport à partir de sections déjà collectées.
pub fn assemble(sections: Vec<Section>, options: Options) -> Result<Report, String> {
    let lang = options.language;
    let mut summary = Summary::default();
    let findings = analyze(&sections)
        .into_iter()
        .map(|mut finding| {
            match finding.state {
                State::Ok => summary.ok += 1,
                State::Warning => summary.warning += 1,
                State::Critical => summary.critical += 1,
                State::Unknown => summary.unknown += 1,
                State::NotApplicable => summary.not_applicable += 1,
            }
            finding.title = tr(lang, &finding.title);
            finding.detail = tr_params(lang, &finding.detail, &finding.params);
            finding.advice = finding.advice.map(|advice| tr(lang, &advice));
            finding
        })
        .collect();
    let host_name = sections
        .iter()
        .find_map(|s| s.data.pointer("/computer/host_name"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| std::env::var("COMPUTERNAME").ok());

    let report = Report {
        schema_version: 1,
        generator: format!("NeoGet {}", env!("CARGO_PKG_VERSION")),
        generated_at: now_iso(),
        language: lang,
        anonymized: options.anonymize,
        elevated: crate::system::is_elevated(),
        host_name,
        summary,
        findings,
        sections,
    };
    let mut value =
        serde_json::to_value(&report).map_err(|e| format!("Rapport illisible : {}", e))?;
    anonymize::redact_secrets(&mut value);
    if options.anonymize {
        anonymize::Anonymizer::default().apply(&mut value);
    }
    serde_json::from_value(value).map_err(|e| format!("Rapport illisible : {}", e))
}

pub fn render(report: &Report, format: Format) -> Result<String, String> {
    match format {
        Format::Html => Ok(render::html(report)),
        Format::Txt => Ok(render::text(report)),
        Format::Json => serde_json::to_string_pretty(report)
            .map_err(|e| format!("Sérialisation du rapport impossible : {}", e)),
    }
}

/// Nom de fichier : horodaté, sans nom de machine en mode anonyme.
pub fn file_name(report: &Report, format: Format) -> String {
    let stamp: String = report
        .generated_at
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let host: String = report
        .host_name
        .as_deref()
        .filter(|_| !report.anonymized)
        .unwrap_or("anonymous")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    format!("NeoGet-{host}-{stamp}.{}", format.extension())
}

pub fn write(report: &Report, format: Format, path: &Path) -> Result<(), String> {
    let content = render(report, format)?;
    // Le Bloc-notes des anciens Windows 10 a besoin de l'indicateur UTF-8.
    let prefix: &[u8] = if format == Format::Txt {
        b"\xEF\xBB\xBF"
    } else {
        b""
    };
    write_atomic(path, &[prefix, content.as_bytes()].concat())
}

/// `Documents\NeoGet`, y compris lorsque Documents est redirigé.
pub fn reports_dir() -> Result<PathBuf, String> {
    use crate::registry::{query_value, RegValue};
    let documents = query_value(
        "HKEY_CURRENT_USER",
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders",
        "Personal",
    )
    .ok()
    .flatten()
    .and_then(|value| match value {
        RegValue::String(path) | RegValue::ExpandString(path) => Some(path),
        _ => None,
    })
    .map(|path| match std::env::var("USERPROFILE") {
        Ok(profile) => path.replace("%USERPROFILE%", &profile),
        Err(_) => path,
    })
    .map(PathBuf::from)
    .filter(|path| path.is_dir());
    let dir = documents
        .unwrap_or_else(crate::util::data_dir)
        .join("NeoGet");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Impossible de créer {} : {}", dir.display(), e))?;
    Ok(dir)
}

/// Dernier rapport produit, conservé pour l'export sans nouvelle collecte.
#[derive(Default)]
pub struct LastReport(std::sync::Mutex<Option<Report>>);

#[derive(Clone, Serialize)]
struct AuditProgress {
    category: Category,
    done: usize,
    total: usize,
}

#[tauri::command]
pub async fn build_report(
    app: tauri::AppHandle,
    collector: tauri::State<'_, Collector>,
    last: tauri::State<'_, LastReport>,
    categories: Vec<Category>,
    anonymize: bool,
    language: Lang,
) -> Result<Report, String> {
    use tauri::Emitter;
    if categories.is_empty() {
        return Err("Sélectionnez au moins une catégorie.".to_string());
    }
    let total = categories.len();
    let mut done = 0;
    let sections = collector
        .get_many(&categories, true, |section| {
            done += 1;
            let _ = app.emit(
                "audit-progress",
                AuditProgress {
                    category: section.category,
                    done,
                    total,
                },
            );
        })
        .await;
    let report = assemble(
        sections,
        Options {
            language,
            anonymize,
        },
    )?;
    *last.0.lock().unwrap_or_else(|p| p.into_inner()) = Some(report.clone());
    Ok(report)
}

/// Exporte le dernier rapport et renvoie le nom du fichier créé.
#[tauri::command]
pub async fn export_report(
    last: tauri::State<'_, LastReport>,
    format: Format,
) -> Result<String, String> {
    let report = last
        .0
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or_else(|| "Lancez d'abord un audit.".to_string())?;
    let name = file_name(&report, format);
    write(&report, format, &reports_dir()?.join(&name))?;
    Ok(name)
}

/// Ouvre un rapport exporté, ou le dossier des rapports sans argument.
#[tauri::command]
pub async fn open_report(name: Option<String>) -> Result<(), String> {
    let mut path = reports_dir()?;
    if let Some(name) = name {
        // Seul un nom simple produit par NeoGet est accepté.
        let valid = name.starts_with("NeoGet-")
            && [".html", ".json", ".txt"].iter().any(|e| name.ends_with(e))
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !name.contains("..");
        if !valid {
            return Err("Nom de rapport invalide.".to_string());
        }
        path.push(name);
        if !path.is_file() {
            return Err("Rapport introuvable.".to_string());
        }
    }
    let script = format!(
        "Invoke-Item -LiteralPath '{}'",
        crate::exec::escape_powershell_single_quoted(&path.to_string_lossy())
    );
    crate::exec::run_powershell_action(
        &script,
        std::time::Duration::from_secs(30),
        "l'ouverture du rapport",
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::collect::{Issue, SectionStatus};
    use serde_json::json;

    pub fn sample(options: Options) -> Report {
        let section = |category, data| Section {
            category,
            status: SectionStatus::Partial,
            collected_at: "2026-12-24T12:00:00Z".into(),
            duration_ms: 12,
            data,
            issues: vec![Issue {
                scope: "tpm".into(),
                code: "denied".into(),
                message: "Accès refusé".into(),
            }],
        };
        assemble(
            vec![
                section(
                    Category::System,
                    json!({ "computer": { "host_name": "POSTE-17", "user_name": "neo" },
                            "os": { "build": 26100, "product_type": "client", "uptime_secs": 90000 },
                            "pending_reboot": false }),
                ),
                section(
                    Category::Startup,
                    json!({ "startup_entries": [{
                        "name": "<script>alert(1)</script>", "command": "x.exe --token abc",
                        "enabled": true, "invalid": true }] }),
                ),
            ],
            options,
        )
        .expect("rapport")
    }

    const FR: Options = Options {
        language: Lang::Fr,
        anonymize: false,
    };

    #[test]
    fn html_is_standalone_and_escaped() {
        let html = render(&sample(FR), Format::Html).expect("html");
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(!html.contains("<script"));
        assert!(html.contains("&lt;script&gt;"));
        for external in ["http://", "https://", "src=", "@import"] {
            assert!(!html.contains(external), "ressource externe : {external}");
        }
    }

    #[test]
    fn json_round_trips_and_keeps_its_contract() {
        let json = render(&sample(FR), Format::Json).expect("json");
        let value: Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(value["schema_version"], 1);
        for key in [
            "generator",
            "generated_at",
            "language",
            "anonymized",
            "elevated",
            "host_name",
            "summary",
            "findings",
            "sections",
        ] {
            assert!(value.get(key).is_some(), "champ absent : {key}");
        }
        assert!(serde_json::from_str::<Report>(&json).is_ok());
    }

    #[test]
    fn secrets_never_reach_a_report() {
        for format in [Format::Html, Format::Json, Format::Txt] {
            let out = render(&sample(FR), format).expect("render");
            assert!(!out.contains("abc"), "{format:?}");
        }
    }

    #[test]
    fn anonymized_report_hides_the_machine() {
        let report = sample(Options {
            language: Lang::En,
            anonymize: true,
        });
        for format in [Format::Html, Format::Json, Format::Txt] {
            let out = render(&report, format).expect("render");
            assert!(!out.contains("POSTE-17"), "{format:?}");
            assert!(!file_name(&report, format).contains("POSTE"));
        }
    }

    #[test]
    fn reports_follow_the_requested_language() {
        let en = render(
            &sample(Options {
                language: Lang::En,
                anonymize: false,
            }),
            Format::Txt,
        )
        .expect("txt");
        assert!(en.contains("Pending restart"));
        let fr = render(&sample(FR), Format::Txt).expect("txt");
        assert!(fr.contains("Redémarrage en attente"));
    }
}
