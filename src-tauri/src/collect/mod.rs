//! Collecteurs système en lecture seule, partagés par l'interface, les
//! rapports et la ligne de commande.
//!
//! Contrat : chaque collecteur renvoie une [`Section`]. Un champ `null` signifie
//! « non renseigné » ; en cas d'échec de lecture, la cause figure dans `issues` ; une liste vide
//! signifie « rien à signaler ». Aucune valeur de remplacement n'est inventée.

use crate::exec::run_powershell_json;
use crate::util::now_iso;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Semaphore};

const PRELUDE: &str = include_str!("scripts/_prelude.ps1");

/// Catégories de collecte. L'ordre est celui des rapports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    System,
    Hardware,
    Storage,
    Drivers,
    Network,
    Connections,
    Security,
    Updates,
    Performance,
    Power,
    Services,
    Startup,
    Tasks,
    Events,
    Software,
}

impl Category {
    pub const ALL: [Category; 15] = [
        Category::System,
        Category::Hardware,
        Category::Storage,
        Category::Drivers,
        Category::Network,
        Category::Connections,
        Category::Security,
        Category::Updates,
        Category::Performance,
        Category::Power,
        Category::Services,
        Category::Startup,
        Category::Tasks,
        Category::Events,
        Category::Software,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Category::System => "system",
            Category::Hardware => "hardware",
            Category::Storage => "storage",
            Category::Drivers => "drivers",
            Category::Network => "network",
            Category::Connections => "connections",
            Category::Security => "security",
            Category::Updates => "updates",
            Category::Performance => "performance",
            Category::Power => "power",
            Category::Services => "services",
            Category::Startup => "startup",
            Category::Tasks => "tasks",
            Category::Events => "events",
            Category::Software => "software",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.id().eq_ignore_ascii_case(id.trim()))
    }

    /// Script de collecte ; `None` quand la donnée vient du module d'édition.
    fn script(self) -> Option<&'static str> {
        Some(match self {
            Category::System => include_str!("scripts/system.ps1"),
            Category::Hardware => include_str!("scripts/hardware.ps1"),
            Category::Storage => include_str!("scripts/storage.ps1"),
            Category::Drivers => include_str!("scripts/drivers.ps1"),
            Category::Network => include_str!("scripts/network.ps1"),
            Category::Connections => include_str!("scripts/connections.ps1"),
            Category::Security => include_str!("scripts/security.ps1"),
            Category::Updates => include_str!("scripts/updates.ps1"),
            Category::Performance => include_str!("scripts/performance.ps1"),
            Category::Power => include_str!("scripts/power.ps1"),
            Category::Services => include_str!("scripts/services.ps1"),
            Category::Events => include_str!("scripts/events.ps1"),
            Category::Software => include_str!("scripts/software.ps1"),
            Category::Startup | Category::Tasks => return None,
        })
    }

    fn timeout(self) -> Duration {
        Duration::from_secs(match self {
            // La recherche de mises à jour interroge le service de Microsoft.
            Category::Updates => 240,
            Category::Drivers | Category::Startup => 120,
            _ => 90,
        })
    }

    /// Durée de validité du cache : court pour ce qui bouge, long sinon.
    fn ttl(self) -> Duration {
        Duration::from_secs(match self {
            Category::Performance | Category::Connections => 3,
            Category::Startup | Category::Tasks | Category::Services => 15,
            Category::Updates | Category::Drivers | Category::Hardware => 600,
            _ => 60,
        })
    }
}

/// Cause d'une donnée indisponible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub scope: String,
    /// `denied`, `unsupported` ou `error`.
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SectionStatus {
    /// Collecte complète.
    Ok,
    /// Certaines données sont indisponibles : voir `issues`.
    Partial,
    /// Aucune donnée.
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Section {
    pub category: Category,
    pub status: SectionStatus,
    pub collected_at: String,
    pub duration_ms: u64,
    pub data: Value,
    pub issues: Vec<Issue>,
}

#[derive(Deserialize)]
struct RawSection {
    data: Value,
    #[serde(default)]
    issues: Value,
}

/// Corrige les particularités de `ConvertTo-Json` (PowerShell 5.1) : tableaux
/// emballés dans `{value, Count}` et éléments nuls issus de `@($null)`.
fn normalize(value: Value) -> Value {
    match value {
        Value::Object(mut map) => {
            if map.len() == 2 && map.contains_key("Count") && map.contains_key("value") {
                if let Some(inner) = map.remove("value") {
                    return normalize(inner);
                }
            }
            // `ConvertTo-Json` rend l'absence de résultat par un objet vide.
            if map.is_empty() {
                return Value::Null;
            }
            Value::Object(map.into_iter().map(|(k, v)| (k, normalize(v))).collect())
        }
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(normalize)
                .filter(|item| !item.is_null())
                .collect(),
        ),
        other => other,
    }
}

fn build_section(category: Category, raw: RawSection, duration: Duration) -> Section {
    let mut data = normalize(raw.data);
    let mut issues: Vec<Issue> = serde_json::from_value(normalize(raw.issues)).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    issues.retain(|issue| seen.insert(issue.scope.clone()));

    // Une liste vide dont la lecture a échoué n'est pas « rien à signaler ».
    if let Value::Object(map) = &mut data {
        for issue in &issues {
            if let Some(field) = map.get_mut(&issue.scope) {
                if field.as_array().is_some_and(|items| items.is_empty()) {
                    *field = Value::Null;
                }
            }
        }
    }
    let empty = data
        .as_object()
        .is_none_or(|map| map.values().all(Value::is_null));
    Section {
        category,
        status: if empty {
            SectionStatus::Failed
        } else if issues.is_empty() {
            SectionStatus::Ok
        } else {
            SectionStatus::Partial
        },
        collected_at: now_iso(),
        duration_ms: duration.as_millis() as u64,
        data,
        issues,
    }
}

fn failed_section(category: Category, message: String, duration: Duration) -> Section {
    Section {
        category,
        status: SectionStatus::Failed,
        collected_at: now_iso(),
        duration_ms: duration.as_millis() as u64,
        data: Value::Null,
        issues: vec![Issue {
            scope: category.id().to_string(),
            code: "error".to_string(),
            message,
        }],
    }
}

/// Exécute un collecteur, sans cache. N'échoue jamais : l'erreur est portée
/// par la section.
pub async fn collect(category: Category) -> Section {
    let started = Instant::now();
    let raw = match category {
        Category::Startup => crate::toolkit::list_startup_entries()
            .await
            .map(|entries| serde_json::json!({ "data": { "startup_entries": entries } })),
        Category::Tasks => crate::toolkit::list_scheduled_tasks()
            .await
            .map(|tasks| serde_json::json!({ "data": { "scheduled_tasks": tasks } })),
        _ => {
            let script = format!("{}\n{}", PRELUDE, category.script().unwrap_or_default());
            run_powershell_json::<Value>(
                &script,
                category.timeout(),
                &format!("la collecte « {} »", category.id()),
            )
            .await
        }
    };
    match raw.and_then(|value| {
        serde_json::from_value::<RawSection>(value).map_err(|e| format!("Réponse invalide : {}", e))
    }) {
        Ok(raw) => build_section(category, raw, started.elapsed()),
        Err(message) => {
            log::warn!("Collecte {} : {}", category.id(), message);
            failed_section(category, message, started.elapsed())
        }
    }
}

type Slot = Arc<Mutex<Option<(Instant, Section)>>>;

/// Accès mutualisé aux collecteurs : cache, dédoublonnage des demandes
/// simultanées et limitation du nombre de processus PowerShell.
#[derive(Clone)]
pub struct Collector {
    slots: Arc<Mutex<HashMap<Category, Slot>>>,
    permits: Arc<Semaphore>,
}

impl Default for Collector {
    fn default() -> Self {
        Self {
            slots: Arc::default(),
            permits: Arc::new(Semaphore::new(3)),
        }
    }
}

impl Collector {
    pub async fn get(&self, category: Category, refresh: bool) -> Section {
        let requested = Instant::now();
        let slot = self.slots.lock().await.entry(category).or_default().clone();
        let mut entry = slot.lock().await;
        if let Some((at, section)) = entry.as_ref() {
            // Une demande arrivée pendant une collecte en réutilise le résultat.
            if *at >= requested || (!refresh && at.elapsed() < category.ttl()) {
                return section.clone();
            }
        }
        let _permit = self.permits.acquire().await;
        let section = collect(category).await;
        *entry =
            (section.status != SectionStatus::Failed).then(|| (Instant::now(), section.clone()));
        section
    }

    /// Collecte plusieurs catégories en parallèle, dans l'ordre demandé.
    pub async fn get_many(
        &self,
        categories: &[Category],
        refresh: bool,
        mut on_done: impl FnMut(&Section),
    ) -> Vec<Section> {
        let mut tasks = tokio::task::JoinSet::new();
        for (index, category) in categories.iter().copied().enumerate() {
            let collector = self.clone();
            tasks.spawn(async move { (index, collector.get(category, refresh).await) });
        }
        let mut sections: Vec<(usize, Section)> = Vec::new();
        while let Some(result) = tasks.join_next().await {
            if let Ok((index, section)) = result {
                on_done(&section);
                sections.push((index, section));
            }
        }
        sections.sort_by_key(|(index, _)| *index);
        sections.into_iter().map(|(_, section)| section).collect()
    }
}

#[tauri::command]
pub async fn collect_section(
    collector: tauri::State<'_, Collector>,
    category: Category,
    refresh: Option<bool>,
) -> Result<Section, String> {
    Ok(collector.get(category, refresh.unwrap_or(false)).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn section(value: Value) -> Section {
        build_section(
            Category::Storage,
            serde_json::from_value(value).expect("valid raw section"),
            Duration::ZERO,
        )
    }

    #[test]
    fn category_ids_round_trip() {
        for category in Category::ALL {
            assert_eq!(Category::from_id(category.id()), Some(category));
            assert_eq!(
                serde_json::to_value(category).ok(),
                Some(json!(category.id()))
            );
        }
        assert_eq!(Category::from_id("nope; calc"), None);
    }

    #[test]
    fn failed_list_becomes_unavailable_but_empty_list_is_kept() {
        let result = section(json!({
            "data": { "disks": [null], "volumes": [], "x": 1 },
            "issues": [{ "scope": "disks", "code": "denied", "message": "refus" }]
        }));
        assert!(result.data["disks"].is_null());
        assert_eq!(result.data["volumes"], json!([]));
        assert_eq!(result.status, SectionStatus::Partial);
    }

    #[test]
    fn powershell_array_wrappers_are_removed() {
        let result = section(json!({
            "data": { "disks": { "value": [{ "a": 1 }], "Count": 1 } },
            "issues": { "value": [], "Count": 0 }
        }));
        assert_eq!(result.data["disks"], json!([{ "a": 1 }]));
        assert_eq!(result.status, SectionStatus::Ok);
    }

    #[test]
    fn empty_objects_are_missing_values() {
        let result = section(json!({ "data": { "tpm": {}, "disks": [{}], "x": 1 } }));
        assert!(result.data["tpm"].is_null());
        assert_eq!(result.data["disks"], json!([]));
    }

    #[test]
    fn section_without_any_data_is_failed() {
        assert_eq!(
            section(json!({ "data": { "disks": null } })).status,
            SectionStatus::Failed
        );
    }

    #[test]
    fn scripts_are_read_only() {
        for category in Category::ALL {
            let Some(script) = category.script() else {
                continue;
            };
            for forbidden in [
                "Set-",
                "Remove-ItemProperty",
                "New-ItemProperty",
                "Stop-",
                "Disable-",
                "Enable-",
                "Invoke-Expression",
                "Invoke-WebRequest",
                "RecoveryPassword",
                "KeyProtector",
            ] {
                assert!(
                    !script.contains(forbidden),
                    "{} contient {}",
                    category.id(),
                    forbidden
                );
            }
        }
    }

    /// Contrat réel : chaque collecteur doit répondre sur un vrai Windows.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "interroge le poste ; lancé explicitement par la CI Windows"]
    async fn every_collector_answers_on_a_real_host() {
        let mut failures = Vec::new();
        for section in Collector::default()
            .get_many(&Category::ALL, true, |_| {})
            .await
        {
            println!(
                "{:<12} {:?} {} ms {}",
                section.category.id(),
                section.status,
                section.duration_ms,
                serde_json::to_string(&section.issues).unwrap_or_default()
            );
            if section.status == SectionStatus::Failed {
                failures.push(section.category.id());
            }
        }
        assert!(failures.is_empty(), "collecteurs en échec : {failures:?}");
    }
}
