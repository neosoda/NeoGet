//! Catalogue déclaratif des règles de nettoyage.
//!
//! Le catalogue est embarqué dans le binaire (`include_str!`) : aucune règle
//! ne provient du frontend, d'un fichier téléchargé ou d'un script externe.
//! Chaque règle est validée au chargement (identifiants, bases de chemins
//! autorisées, cohérence mode/chemins, motifs).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::OnceLock;

/// Catalogue JSON embarqué.
pub const CATALOG_JSON: &str = include_str!("../../resources/cleanup-rules.json");

/// Version de schéma supportée par ce binaire.
pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;

/// Bases de chemins autorisées. Aucune autre source n'est acceptée.
pub const ALLOWED_BASES: &[&str] = &[
    "TEMP",
    "TMP",
    "LOCALAPPDATA",
    "APPDATA",
    "USERPROFILE",
    "WINDIR",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES_X86",
];

/// Actions natives autorisées (maintenance non réalisée par suppression brute).
pub const ALLOWED_NATIVE_ACTIONS: &[&str] =
    &["recycle_bin", "delivery_optimization", "component_store"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Risk {
    pub fn as_str(&self) -> &'static str {
        match self {
            Risk::Low => "low",
            Risk::Medium => "medium",
            Risk::High => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleMode {
    /// Supprime les fichiers correspondants, conserve l'arborescence.
    Files,
    /// Supprime les fichiers correspondants puis les dossiers devenus vides.
    Contents,
    /// Délègue à un outil natif du système (aucune suppression de chemin).
    Native,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RulePath {
    pub base: String,
    #[serde(default)]
    pub subpath: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CleanupRule {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub risk: Risk,
    pub requires_admin: bool,
    pub requires_process_closed: Option<String>,
    pub min_age_days: u32,
    pub mode: RuleMode,
    pub native_action: Option<String>,
    pub default_selected: bool,
    pub paths: Vec<RulePath>,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Catalog {
    pub schema_version: u32,
    pub catalog_version: String,
    pub rules: Vec<CleanupRule>,
}

static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();

/// Charge et valide le catalogue embarqué (mis en cache).
pub fn catalog() -> Result<&'static Catalog, String> {
    CATALOG
        .get_or_init(|| {
            let catalog: Catalog = serde_json::from_str(CATALOG_JSON)
                .map_err(|e| format!("Catalogue de règles illisible : {}", e))?;
            validate_catalog(&catalog)?;
            Ok(catalog)
        })
        .as_ref()
        .map_err(|e| e.clone())
}

/// Retourne une règle par identifiant.
pub fn rule_by_id(id: &str) -> Result<&'static CleanupRule, String> {
    let catalog = catalog()?;
    catalog
        .rules
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| format!("Règle de nettoyage inconnue : {}", id))
}

/// Valide l'intégralité du catalogue.
pub fn validate_catalog(catalog: &Catalog) -> Result<(), String> {
    if catalog.schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(format!(
            "Version de schéma de règles non supportée : {} (attendu : {}).",
            catalog.schema_version, SUPPORTED_SCHEMA_VERSION
        ));
    }
    if catalog.catalog_version.trim().is_empty() {
        return Err("Le catalogue doit déclarer une version.".to_string());
    }
    if catalog.rules.is_empty() {
        return Err("Le catalogue ne contient aucune règle.".to_string());
    }

    let mut seen = std::collections::HashSet::new();
    for rule in &catalog.rules {
        validate_rule(rule)?;
        if !seen.insert(rule.id.clone()) {
            return Err(format!("Identifiant de règle dupliqué : {}", rule.id));
        }
    }
    Ok(())
}

/// Valide une règle individuelle.
pub fn validate_rule(rule: &CleanupRule) -> Result<(), String> {
    if rule.id.is_empty() || rule.id.len() > 64 {
        return Err("Identifiant de règle vide ou trop long.".to_string());
    }
    if !rule
        .id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(format!(
            "Identifiant de règle invalide (caractères autorisés : a-z, 0-9, _) : {}",
            rule.id
        ));
    }
    if rule.name.trim().is_empty() || rule.description.trim().is_empty() {
        return Err(format!(
            "Règle {} : nom et description obligatoires.",
            rule.id
        ));
    }
    if rule.category.trim().is_empty() {
        return Err(format!("Règle {} : catégorie obligatoire.", rule.id));
    }
    if rule.min_age_days > 3650 {
        return Err(format!("Règle {} : min_age_days excessif.", rule.id));
    }

    match rule.mode {
        RuleMode::Native => {
            let action = rule
                .native_action
                .as_deref()
                .ok_or_else(|| format!("Règle {} : action native manquante.", rule.id))?;
            if !ALLOWED_NATIVE_ACTIONS.contains(&action) {
                return Err(format!(
                    "Règle {} : action native non autorisée ({}).",
                    rule.id, action
                ));
            }
            if !rule.paths.is_empty() {
                return Err(format!(
                    "Règle {} : une règle native ne doit déclarer aucun chemin.",
                    rule.id
                ));
            }
        }
        RuleMode::Files | RuleMode::Contents => {
            if rule.native_action.is_some() {
                return Err(format!(
                    "Règle {} : action native incompatible avec un mode basé sur des chemins.",
                    rule.id
                ));
            }
            if rule.paths.is_empty() {
                return Err(format!("Règle {} : aucun chemin déclaré.", rule.id));
            }
            if rule.include.is_empty() {
                return Err(format!("Règle {} : aucun motif d'inclusion.", rule.id));
            }
            for pattern in &rule.include {
                if pattern.trim().is_empty()
                    || pattern.contains('\\')
                    || pattern.contains('/')
                    || pattern.contains('\0')
                {
                    return Err(format!(
                        "Règle {} : motif d'inclusion invalide ({}).",
                        rule.id, pattern
                    ));
                }
            }
        }
    }

    for path in &rule.paths {
        if !ALLOWED_BASES.contains(&path.base.as_str()) {
            return Err(format!(
                "Règle {} : base de chemin non autorisée ({}).",
                rule.id, path.base
            ));
        }
        validate_subpath(&rule.id, &path.subpath)?;
    }

    for pattern in &rule.exclude {
        if pattern.trim().is_empty() || pattern.contains('\0') || pattern.len() > 260 {
            return Err(format!("Règle {} : motif d'exclusion invalide.", rule.id));
        }
    }

    if let Some(process) = &rule.requires_process_closed {
        let valid = process.ends_with(".exe")
            && process.len() <= 64
            && process
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-');
        if !valid {
            return Err(format!(
                "Règle {} : nom de processus invalide ({}).",
                rule.id, process
            ));
        }
    }

    if rule.default_selected && (rule.risk != Risk::Low || rule.requires_admin) {
        return Err(format!(
            "Règle {} : seule une règle à risque faible sans privilèges peut être présélectionnée.",
            rule.id
        ));
    }

    Ok(())
}

fn validate_subpath(rule_id: &str, subpath: &str) -> Result<(), String> {
    if subpath.contains('\0') || subpath.contains('\\') || subpath.contains(':') {
        return Err(format!(
            "Règle {} : sous-chemin invalide ({}).",
            rule_id, subpath
        ));
    }
    for segment in subpath.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(format!(
                "Règle {} : traversal interdit dans un sous-chemin.",
                rule_id
            ));
        }
        if segment == "*" {
            continue;
        }
        if !segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-' | '(' | ')'))
        {
            return Err(format!(
                "Règle {} : segment de sous-chemin non autorisé ({}).",
                rule_id, segment
            ));
        }
    }
    Ok(())
}

/// Variable d'environnement correspondant à une base autorisée.
pub fn base_env_key(base: &str) -> Option<&'static str> {
    match base {
        "TEMP" => Some("TEMP"),
        "TMP" => Some("TMP"),
        "LOCALAPPDATA" => Some("LOCALAPPDATA"),
        "APPDATA" => Some("APPDATA"),
        "USERPROFILE" => Some("USERPROFILE"),
        "WINDIR" => Some("WINDIR"),
        "PROGRAMDATA" => Some("PROGRAMDATA"),
        "PROGRAMFILES" => Some("ProgramFiles"),
        "PROGRAMFILES_X86" => Some("ProgramFiles(x86)"),
        _ => None,
    }
}

/// Développe les chemins déclarés d'une règle en chemins concrets.
///
/// Les segments `*` sont résolus en énumérant les sous-dossiers directs du
/// dossier courant, sans jamais suivre de point de jonction.
pub fn expand_paths(rule: &CleanupRule) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for declared in &rule.paths {
        let Some(env_key) = base_env_key(&declared.base) else {
            continue;
        };
        let Ok(base_value) = std::env::var(env_key) else {
            continue;
        };
        if base_value.trim().is_empty() {
            continue;
        }
        let mut current = vec![PathBuf::from(base_value)];
        for segment in declared.subpath.split('/') {
            if segment.is_empty() || segment == "." {
                continue;
            }
            let mut next = Vec::new();
            for dir in &current {
                if segment == "*" {
                    let Ok(entries) = std::fs::read_dir(dir) else {
                        continue;
                    };
                    for entry in entries.flatten() {
                        let path = entry.path();
                        let Ok(meta) = std::fs::symlink_metadata(&path) else {
                            continue;
                        };
                        if !meta.is_dir() || crate::cleanup::safety::is_reparse_point(&meta) {
                            continue;
                        }
                        next.push(path);
                    }
                } else {
                    next.push(dir.join(segment));
                }
            }
            current = next;
            if current.is_empty() {
                break;
            }
        }
        out.extend(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_catalog_is_valid() {
        let catalog = catalog().expect("le catalogue embarqué doit être valide");
        assert!(catalog.rules.len() >= 15);
        assert_eq!(catalog.schema_version, SUPPORTED_SCHEMA_VERSION);
    }

    #[test]
    fn catalog_ids_are_unique_and_safe() {
        let catalog = catalog().unwrap();
        let mut ids = std::collections::HashSet::new();
        for rule in &catalog.rules {
            assert!(ids.insert(rule.id.clone()), "doublon : {}", rule.id);
            assert!(rule
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
        }
    }

    #[test]
    fn no_rule_targets_an_arbitrary_base() {
        let catalog = catalog().unwrap();
        for rule in &catalog.rules {
            for path in &rule.paths {
                assert!(
                    ALLOWED_BASES.contains(&path.base.as_str()),
                    "base non autorisée dans {}",
                    rule.id
                );
            }
        }
    }

    #[test]
    fn native_rules_declare_a_known_action() {
        let catalog = catalog().unwrap();
        for rule in catalog.rules.iter().filter(|r| r.mode == RuleMode::Native) {
            let action = rule.native_action.as_deref().unwrap();
            assert!(ALLOWED_NATIVE_ACTIONS.contains(&action));
            assert!(rule.paths.is_empty());
        }
    }

    #[test]
    fn default_selection_is_conservative() {
        let catalog = catalog().unwrap();
        for rule in catalog.rules.iter().filter(|r| r.default_selected) {
            assert_eq!(rule.risk, Risk::Low, "{}", rule.id);
            assert!(!rule.requires_admin, "{}", rule.id);
        }
    }

    #[test]
    fn rejects_unknown_base() {
        let mut rule = rule_by_id("user_temp").unwrap().clone();
        rule.paths[0].base = "C:\\".to_string();
        assert!(validate_rule(&rule).is_err());
    }

    #[test]
    fn rejects_traversal_in_subpath() {
        let mut rule = rule_by_id("user_temp").unwrap().clone();
        rule.paths[0].subpath = "a/../../b".to_string();
        assert!(validate_rule(&rule).is_err());
    }

    #[test]
    fn rejects_native_action_on_path_rule() {
        let mut rule = rule_by_id("user_temp").unwrap().clone();
        rule.native_action = Some("recycle_bin".to_string());
        assert!(validate_rule(&rule).is_err());
    }

    #[test]
    fn rejects_unknown_native_action() {
        let mut rule = rule_by_id("recycle_bin").unwrap().clone();
        rule.native_action = Some("format_disk".to_string());
        assert!(validate_rule(&rule).is_err());
    }

    #[test]
    fn rejects_invalid_process_name() {
        let mut rule = rule_by_id("browser_edge_cache").unwrap().clone();
        rule.requires_process_closed = Some("msedge.exe; del /f".to_string());
        assert!(validate_rule(&rule).is_err());
    }

    #[test]
    fn rejects_duplicate_ids() {
        let mut catalog = catalog().unwrap().clone();
        let duplicate = catalog.rules[0].clone();
        catalog.rules.push(duplicate);
        assert!(validate_catalog(&catalog).is_err());
    }

    #[test]
    fn rejects_unsupported_schema_version() {
        let mut catalog = catalog().unwrap().clone();
        catalog.schema_version = 99;
        assert!(validate_catalog(&catalog).is_err());
    }

    #[test]
    fn rejects_preselected_high_risk_rule() {
        let mut rule = rule_by_id("recycle_bin").unwrap().clone();
        rule.default_selected = true;
        assert!(validate_rule(&rule).is_err());
    }
}
