//! Commandes Tauri du centre de nettoyage.

pub mod engine;
pub mod rules;
pub mod safety;

use crate::exec::run_powershell_action;
use crate::journal;
use crate::operations::OperationManager;
use crate::system::is_admin;
use crate::util;
use engine::{CancelFlag, CleanupReceipt, EngineOptions, RuleReport, RuleResult, ScanReport};
use rules::{CleanupRule, RuleMode};
use serde::Serialize;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// Délai maximal d'une analyse.
const SCAN_DEADLINE: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Serialize)]
pub struct CatalogInfo {
    pub schema_version: u32,
    pub catalog_version: String,
    pub rule_count: usize,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ProgressPayload {
    rule_id: String,
    status: String,
}

/// Informations sur le catalogue de règles embarqué.
#[tauri::command]
pub fn cleanup_catalog_info() -> Result<CatalogInfo, String> {
    let catalog = rules::catalog()?;
    let mut categories: Vec<String> = catalog
        .rules
        .iter()
        .map(|rule| rule.category.clone())
        .collect();
    categories.sort();
    categories.dedup();

    Ok(CatalogInfo {
        schema_version: catalog.schema_version,
        catalog_version: catalog.catalog_version.clone(),
        rule_count: catalog.rules.len(),
        categories,
    })
}

/// Analyse non destructive de toutes les règles du catalogue.
#[tauri::command]
pub async fn cleanup_scan(state: State<'_, crate::AppState>) -> Result<ScanReport, String> {
    let admin = is_admin().await?;
    let exclusions = journal::load_exclusions();
    let cancel_flag = state.cleanup_cancel.clone();

    let report = tokio::task::spawn_blocking(move || -> Result<ScanReport, String> {
        let catalog = rules::catalog()?;
        let opts = EngineOptions::new(exclusions.clone(), SCAN_DEADLINE);

        let mut reports: Vec<RuleReport> = Vec::new();
        let mut truncated = false;
        for rule in &catalog.rules {
            let mut visited = HashSet::new();
            let report = engine::scan_rule(rule, &opts, &cancel_flag, &mut visited);
            if report.unavailable_reason.is_some() && report.file_count == 0 {
                truncated = truncated || report.unavailable_reason.is_some();
            }
            reports.push(report);
        }

        let total_estimated_bytes = reports.iter().map(|r| r.estimated_bytes).sum();
        Ok(ScanReport {
            catalog_version: catalog.catalog_version.clone(),
            generated_at: util::now_iso(),
            is_admin: admin,
            exclusions,
            rules: reports,
            total_estimated_bytes,
            truncated,
        })
    })
    .await
    .map_err(|e| format!("Analyse interrompue : {}", e))??;

    Ok(report)
}

/// Exécute le nettoyage des règles sélectionnées.
#[tauri::command]
pub async fn cleanup_execute(
    app: AppHandle,
    manager: State<'_, OperationManager>,
    state: State<'_, crate::AppState>,
    ids: Vec<String>,
    confirm: bool,
) -> Result<CleanupReceipt, String> {
    if !confirm {
        return Err("Confirmation explicite requise avant tout nettoyage.".to_string());
    }
    if ids.is_empty() {
        return Err("Aucune règle de nettoyage sélectionnée.".to_string());
    }

    // Identifiants strictement autorisés : tout identifiant inconnu est refusé.
    let mut unique: Vec<String> = Vec::new();
    for id in &ids {
        if !unique.contains(id) {
            unique.push(id.clone());
        }
    }
    let mut selected: Vec<CleanupRule> = Vec::new();
    for id in &unique {
        selected.push(rules::rule_by_id(id)?.clone());
    }

    let admin = is_admin().await?;
    if let Some(rule) = selected.iter().find(|rule| rule.requires_admin) {
        if !admin {
            return Err(format!(
                "Droits administrateur requis pour « {} ». Relancez NeoGet en administrateur.",
                rule.name
            ));
        }
    }

    let _permit = manager.try_exclusive()?;
    let cancel_flag = state.cleanup_cancel.clone();
    cancel_flag.reset();

    let started_at = util::now_iso();
    let started = Instant::now();
    let exclusions = journal::load_exclusions();

    let mut results: Vec<RuleResult> = Vec::new();
    let mut cancelled = false;
    let mut timed_out = false;

    for rule in &selected {
        if cancel_flag.is_cancelled() {
            cancelled = true;
            results.push(skipped_result(rule, "Annulé par l'utilisateur."));
            continue;
        }

        let _ = app.emit(
            "cleanup-progress",
            ProgressPayload {
                rule_id: rule.id.clone(),
                status: "running".to_string(),
            },
        );

        let result = if rule.mode == RuleMode::Native {
            run_native_rule(rule, &exclusions, &cancel_flag).await
        } else {
            let rule_clone = rule.clone();
            let exclusions_clone = exclusions.clone();
            let flag = cancel_flag.clone();
            tokio::task::spawn_blocking(move || {
                let opts = EngineOptions::new(exclusions_clone, engine::DEFAULT_CLEAN_DEADLINE);
                let mut visited = HashSet::new();
                engine::clean_rule(&rule_clone, &opts, &flag, &mut visited)
            })
            .await
            .map_err(|e| format!("Tâche de nettoyage interrompue : {}", e))?
        };

        if result.status == "partial" && cancel_flag.is_cancelled() {
            cancelled = true;
        }
        if result
            .reason
            .as_deref()
            .map(|r| r.contains("Délai maximal"))
            .unwrap_or(false)
        {
            timed_out = true;
        }

        let _ = app.emit(
            "cleanup-progress",
            ProgressPayload {
                rule_id: rule.id.clone(),
                status: result.status.clone(),
            },
        );

        results.push(result);
    }

    let receipt = engine::build_receipt(started_at, started, results, cancelled, timed_out);
    if let Err(e) = journal::append_receipt(&receipt) {
        log::warn!("Journalisation du reçu impossible : {}", e);
    }

    Ok(receipt)
}

fn skipped_result(rule: &CleanupRule, reason: &str) -> RuleResult {
    RuleResult {
        id: rule.id.clone(),
        name: rule.name.clone(),
        status: "skipped".to_string(),
        reason: Some(reason.to_string()),
        estimated_bytes: 0,
        deleted_bytes: 0,
        deleted_files: 0,
        skipped_files: 0,
        error_count: 0,
        errors: Vec::new(),
        estimate_measurable: false,
    }
}

async fn run_native_rule(
    rule: &CleanupRule,
    exclusions: &[String],
    cancel: &CancelFlag,
) -> RuleResult {
    let mut result = skipped_result(rule, "");

    let Some(action) = rule.native_action.as_deref() else {
        result.reason = Some("Action native non déclarée.".to_string());
        return result;
    };
    let Some((script, timeout, label)) = engine::native_action_script(action) else {
        result.reason = Some(format!("Action native non autorisée : {}", action));
        return result;
    };

    if let Some(process) = &rule.requires_process_closed {
        if engine::is_process_running(process) {
            result.reason = Some(format!("{} est en cours d'exécution.", process));
            return result;
        }
    }

    // Estimation en lecture seule lorsque c'est possible.
    if action == "recycle_bin" {
        let opts = EngineOptions::new(exclusions.to_vec(), Duration::from_secs(120));
        let (bytes, files) = engine::estimate_recycle_bin(&opts, cancel);
        result.estimated_bytes = bytes;
        result.deleted_files = 0;
        result.estimate_measurable = true;
        let _ = files;
    } else {
        result.estimate_measurable = false;
    }

    match run_powershell_action(script, timeout, label).await {
        Ok(message) => {
            result.status = "cleaned".to_string();
            result.reason = None;
            result.errors = Vec::new();
            let _ = message;
        }
        Err(e) => {
            result.status = "failed".to_string();
            result.reason = Some("L'outil natif a retourné une erreur.".to_string());
            result.error_count = 1;
            result.errors = vec![e];
        }
    }

    result
}

/// Annule le nettoyage en cours.
#[tauri::command]
pub fn cleanup_cancel(state: State<'_, crate::AppState>) -> Result<(), String> {
    state.cleanup_cancel.cancel();
    Ok(())
}

/// Motifs d'exclusion configurés.
#[tauri::command]
pub fn cleanup_get_exclusions() -> Vec<String> {
    journal::load_exclusions()
}

/// Enregistre les motifs d'exclusion (ils ne peuvent que réduire le périmètre).
#[tauri::command]
pub fn cleanup_set_exclusions(patterns: Vec<String>) -> Result<Vec<String>, String> {
    journal::save_exclusions(&patterns)
}

/// Historique des reçus de nettoyage.
#[tauri::command]
pub fn cleanup_history() -> Vec<CleanupReceipt> {
    journal::load_receipts()
}
