//! Analyse des sections collectées : constats et recommandations.
//!
//! Règle centrale : une donnée absente produit un constat `unknown`, jamais
//! `ok`. Les textes sont des clés de traduction (source française, voir
//! `src/i18n`) ; les valeurs techniques voyagent dans `params`.

use crate::collect::{Category, Section};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ok,
    NotApplicable,
    Unknown,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub category: Category,
    pub state: State,
    pub title: String,
    pub detail: String,
    pub params: BTreeMap<String, String>,
    pub advice: Option<String>,
    /// Opération de réparation proposée (identifiant du module `repair`).
    pub action: Option<String>,
}

struct Builder<'a> {
    sections: &'a [Section],
    findings: Vec<Finding>,
}

const UNAVAILABLE: &str = "Information indisponible sur ce poste.";
const DENIED: &str = "Lecture refusée : relancez l'analyse avec les droits administrateur.";

impl<'a> Builder<'a> {
    fn has(&self, category: Category) -> bool {
        self.sections.iter().any(|s| s.category == category)
    }

    /// Valeur au chemin donné ; `None` si absente ou nulle.
    fn at(&self, category: Category, path: &str) -> Option<&'a Value> {
        let section = self.sections.iter().find(|s| s.category == category)?;
        section.data.pointer(path).filter(|v| !v.is_null())
    }

    fn list(&self, category: Category, path: &str) -> Option<&'a Vec<Value>> {
        self.at(category, path).and_then(Value::as_array)
    }

    fn denied(&self, category: Category, scope: &str) -> bool {
        self.sections
            .iter()
            .filter(|s| s.category == category)
            .flat_map(|s| &s.issues)
            .any(|issue| issue.scope == scope && issue.code == "denied")
    }

    fn push(
        &mut self,
        id: &str,
        category: Category,
        title: &str,
        state: State,
        detail: &str,
        params: &[(&str, String)],
    ) -> &mut Finding {
        self.findings.push(Finding {
            id: id.to_string(),
            category,
            state,
            title: title.to_string(),
            detail: detail.to_string(),
            params: params
                .iter()
                .map(|(key, value)| (key.to_string(), value.clone()))
                .collect(),
            advice: None,
            action: None,
        });
        let last = self.findings.len() - 1;
        &mut self.findings[last]
    }

    fn unknown(&mut self, id: &str, category: Category, title: &str, scope: &str) {
        let denied = self.denied(category, scope);
        self.push(
            id,
            category,
            title,
            State::Unknown,
            if denied { DENIED } else { UNAVAILABLE },
            &[],
        );
    }
}

impl Finding {
    fn advise(&mut self, advice: &str) -> &mut Self {
        self.advice = Some(advice.to_string());
        self
    }
    fn act(&mut self, action: &str) -> &mut Self {
        self.action = Some(action.to_string());
        self
    }
}

fn text(value: &Value, key: &str) -> String {
    match &value[key] {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn names(items: &[&Value], key: &str) -> String {
    let mut list: Vec<String> = items.iter().take(5).map(|v| text(v, key)).collect();
    if items.len() > 5 {
        list.push("…".to_string());
    }
    list.join(", ")
}

/// Évalue toutes les règles applicables aux sections fournies.
pub fn analyze(sections: &[Section]) -> Vec<Finding> {
    let mut b = Builder {
        sections,
        findings: Vec::new(),
    };
    if b.has(Category::System) {
        system(&mut b);
    }
    if b.has(Category::Storage) {
        storage(&mut b);
    }
    if b.has(Category::Hardware) {
        hardware(&mut b);
    }
    if b.has(Category::Drivers) {
        drivers(&mut b);
    }
    if b.has(Category::Network) {
        network(&mut b);
    }
    if b.has(Category::Security) {
        security(&mut b);
    }
    if b.has(Category::Updates) {
        updates(&mut b);
    }
    if b.has(Category::Performance) {
        performance(&mut b);
    }
    if b.has(Category::Services) {
        services(&mut b);
    }
    if b.has(Category::Startup) {
        startup(&mut b);
    }
    if b.has(Category::Events) {
        events(&mut b);
    }
    // Les problèmes d'abord ; l'ordre d'origine est conservé à gravité égale.
    b.findings.sort_by_key(|f| std::cmp::Reverse(f.state));
    b.findings
}

fn system(b: &mut Builder) {
    const C: Category = Category::System;
    let title = "Version de Windows";
    match b.at(C, "/os/build").and_then(Value::as_u64) {
        Some(build) => {
            let client = b.at(C, "/os/product_type").and_then(Value::as_str) == Some("client");
            let params = [("build", build.to_string())];
            if client && build < 22000 {
                b.push("windows_version", C, title, State::Warning, "Windows 10 (build {build}) n'est plus pris en charge gratuitement depuis octobre 2025.", &params)
                    .advise("Migrez vers Windows 11 ou vérifiez l'inscription au programme ESU.");
            } else {
                b.push(
                    "windows_version",
                    C,
                    title,
                    State::Ok,
                    "Build {build}.",
                    &params,
                );
            }
        }
        None => b.unknown("windows_version", C, title, "os"),
    }

    let title = "Redémarrage en attente";
    match b.at(C, "/pending_reboot").and_then(Value::as_bool) {
        Some(true) => {
            b.push(
                "pending_reboot",
                C,
                title,
                State::Warning,
                "Des opérations système attendent un redémarrage.",
                &[],
            )
            .advise("Redémarrez le poste avant toute réparation ou mise à jour.");
        }
        Some(false) => {
            b.push(
                "pending_reboot",
                C,
                title,
                State::Ok,
                "Aucun redémarrage en attente.",
                &[],
            );
        }
        None => b.unknown("pending_reboot", C, title, "pending_reboot"),
    }

    let title = "Temps de fonctionnement";
    match b.at(C, "/os/uptime_secs").and_then(Value::as_u64) {
        Some(secs) => {
            let days = secs / 86_400;
            let params = [("days", days.to_string())];
            if days >= 30 {
                b.push(
                    "uptime",
                    C,
                    title,
                    State::Warning,
                    "Le poste n'a pas redémarré depuis {days} jours.",
                    &params,
                )
                .advise("Planifiez un redémarrage pour finaliser les mises à jour.");
            } else {
                b.push(
                    "uptime",
                    C,
                    title,
                    State::Ok,
                    "{days} jour(s) depuis le dernier démarrage.",
                    &params,
                );
            }
        }
        None => b.unknown("uptime", C, title, "os"),
    }
}

fn storage(b: &mut Builder) {
    const C: Category = Category::Storage;
    let title = "Espace disque";
    match b.list(C, "/volumes") {
        Some(volumes) => {
            for volume in volumes {
                let Some(free) = volume["free_percent"].as_f64() else {
                    continue;
                };
                let state = if free < 5.0 {
                    State::Critical
                } else if free < 15.0 {
                    State::Warning
                } else {
                    State::Ok
                };
                let drive = text(volume, "drive_letter");
                let finding = b.push(
                    &format!("free_space_{}", drive.trim_end_matches(':').to_lowercase()),
                    C,
                    title,
                    state,
                    "{drive} dispose de {free} % d'espace libre.",
                    &[("drive", drive.clone()), ("free", format!("{free:.0}"))],
                );
                if state != State::Ok {
                    finding.advise(
                        "Libérez de l'espace depuis le nettoyage ou l'analyse du stockage.",
                    );
                }
            }
        }
        None => b.unknown("free_space", C, title, "volumes"),
    }

    let title = "Santé des disques";
    match b.list(C, "/disks") {
        Some(disks) if !disks.is_empty() => {
            for disk in disks {
                let health = text(disk, "health");
                let predicted = disk["smart_failure_predicted"].as_bool() == Some(true);
                let worn = disk["wear_percent"].as_f64().is_some_and(|w| w >= 90.0);
                let errors = disk["read_errors"].as_u64().unwrap_or(0)
                    + disk["write_errors"].as_u64().unwrap_or(0);
                let (state, detail) = if predicted {
                    (
                        State::Critical,
                        "{disk} : le disque annonce une panne prochaine (SMART).",
                    )
                } else if health == "unhealthy" {
                    (
                        State::Critical,
                        "{disk} est signalé défaillant par Windows.",
                    )
                } else if health == "warning" {
                    (State::Warning, "{disk} est signalé en alerte par Windows.")
                } else if worn {
                    (State::Warning, "{disk} : usure SSD de {wear} %.")
                } else if errors > 0 {
                    (
                        State::Warning,
                        "{disk} : {errors} erreur(s) non corrigée(s).",
                    )
                } else if health == "healthy" {
                    (State::Ok, "{disk} : aucun défaut signalé.")
                } else {
                    (State::Unknown, "{disk} : état de santé non communiqué.")
                };
                let finding = b.push(
                    &format!("disk_health_{}", text(disk, "number")),
                    C,
                    title,
                    state,
                    detail,
                    &[
                        ("disk", text(disk, "name")),
                        ("wear", text(disk, "wear_percent")),
                        ("errors", errors.to_string()),
                    ],
                );
                if state >= State::Warning {
                    finding.advise("Sauvegardez les données sans attendre et prévoyez le remplacement du disque.");
                }
                if let Some(celsius) = disk["temperature_celsius"].as_f64().filter(|t| *t >= 70.0) {
                    b.push(
                        &format!("disk_temperature_{}", text(disk, "number")),
                        C,
                        "Température des disques",
                        State::Warning,
                        "{disk} atteint {celsius} °C.",
                        &[
                            ("disk", text(disk, "name")),
                            ("celsius", format!("{celsius:.0}")),
                        ],
                    )
                    .advise("Vérifiez la ventilation du boîtier.");
                }
            }
        }
        _ => b.unknown("disk_health", C, title, "disks"),
    }

    if let Some(volumes) = b.list(C, "/volumes") {
        for volume in volumes
            .iter()
            .filter(|v| v["dirty"].as_bool() == Some(true))
        {
            b.push(
                "volume_dirty",
                C,
                "Intégrité des volumes",
                State::Warning,
                "{drive} est marqué à vérifier par Windows.",
                &[("drive", text(volume, "drive_letter"))],
            )
            .advise("Lancez une vérification du volume.")
            .act("chkdsk_scan");
        }
    }
}

fn hardware(b: &mut Builder) {
    const C: Category = Category::Hardware;
    let title = "Usure de la batterie";
    match b.list(C, "/batteries") {
        Some(batteries) if batteries.is_empty() => {
            b.push(
                "battery_wear",
                C,
                title,
                State::NotApplicable,
                "Aucune batterie sur ce poste.",
                &[],
            );
        }
        Some(batteries) => {
            for battery in batteries {
                match battery["wear_percent"].as_f64() {
                    Some(wear) => {
                        let params = [("wear", format!("{wear:.0}"))];
                        if wear >= 40.0 {
                            b.push("battery_wear", C, title, State::Warning, "La batterie a perdu {wear} % de sa capacité d'origine.", &params)
                                .advise("Prévoyez le remplacement de la batterie si l'autonomie ne suffit plus.");
                        } else {
                            b.push(
                                "battery_wear",
                                C,
                                title,
                                State::Ok,
                                "Capacité perdue : {wear} %.",
                                &params,
                            );
                        }
                    }
                    None => b.unknown("battery_wear", C, title, "batteries"),
                }
            }
        }
        None => b.unknown("battery_wear", C, title, "batteries"),
    }
}

fn drivers(b: &mut Builder) {
    const C: Category = Category::Drivers;
    let title = "Périphériques en erreur";
    match b.list(C, "/problem_devices") {
        Some(devices) => {
            // Code 22 : désactivé volontairement ; 45 : débranché.
            let faulty: Vec<&Value> = devices
                .iter()
                .filter(|d| !matches!(d["error_code"].as_u64(), Some(22 | 45)))
                .collect();
            if faulty.is_empty() {
                b.push(
                    "problem_devices",
                    C,
                    title,
                    State::Ok,
                    "Aucun périphérique en erreur.",
                    &[],
                );
            } else {
                b.push(
                    "problem_devices",
                    C,
                    title,
                    State::Warning,
                    "{count} périphérique(s) en erreur : {names}.",
                    &[
                        ("count", faulty.len().to_string()),
                        ("names", names(&faulty, "name")),
                    ],
                )
                .advise(
                    "Installez ou réinstallez le pilote depuis le Gestionnaire de périphériques.",
                );
            }
        }
        None => b.unknown("problem_devices", C, title, "problem_devices"),
    }
}

fn network(b: &mut Builder) {
    const C: Category = Category::Network;
    let title = "Accès Internet";
    match b.at(C, "/internet_access").and_then(Value::as_bool) {
        Some(true) => {
            b.push(
                "internet",
                C,
                title,
                State::Ok,
                "Windows confirme l'accès à Internet.",
                &[],
            );
        }
        Some(false) => {
            b.push(
                "internet",
                C,
                title,
                State::Warning,
                "Windows ne détecte pas d'accès à Internet.",
                &[],
            )
            .advise("Contrôlez la passerelle, le DNS et le proxy depuis la page Réseau.");
        }
        None => b.unknown("internet", C, title, "internet_access"),
    }
}

fn security(b: &mut Builder) {
    const C: Category = Category::Security;

    // Antivirus : un produit tiers actif remplace légitimement Defender.
    let title = "Protection antivirus";
    let third_party: Option<Vec<&Value>> = b.list(C, "/antivirus_products").map(|products| {
        products
            .iter()
            .filter(|p| {
                p["enabled"].as_bool() == Some(true)
                    && !text(p, "name").to_lowercase().contains("defender")
            })
            .collect()
    });
    let realtime = b
        .at(C, "/defender/realtime_enabled")
        .and_then(Value::as_bool);
    if let Some(products) = third_party.as_ref().filter(|p| !p.is_empty()) {
        b.push(
            "antivirus",
            C,
            title,
            State::Ok,
            "Protection assurée par {names}.",
            &[("names", names(products, "name"))],
        );
    } else {
        match realtime {
            Some(true) => {
                b.push(
                    "antivirus",
                    C,
                    title,
                    State::Ok,
                    "La protection en temps réel de Microsoft Defender est active.",
                    &[],
                );
            }
            Some(false) => {
                b.push(
                    "antivirus",
                    C,
                    title,
                    State::Critical,
                    "La protection en temps réel est désactivée.",
                    &[],
                )
                .advise("Réactivez la protection, sauf si une stratégie d'entreprise l'impose.")
                .act("defender_enable");
            }
            None => b.unknown("antivirus", C, title, "defender"),
        }
    }
    if realtime == Some(true) {
        let title = "Signatures antivirus";
        match b
            .at(C, "/defender/signature_age_days")
            .and_then(Value::as_u64)
        {
            Some(days) => {
                let params = [("days", days.to_string())];
                if days > 7 {
                    b.push(
                        "antivirus_signatures",
                        C,
                        title,
                        State::Warning,
                        "Les signatures datent de {days} jours.",
                        &params,
                    )
                    .advise("Lancez Windows Update pour actualiser les signatures.");
                } else {
                    b.push(
                        "antivirus_signatures",
                        C,
                        title,
                        State::Ok,
                        "Signatures à jour ({days} jour(s)).",
                        &params,
                    );
                }
            }
            None => b.unknown("antivirus_signatures", C, title, "defender"),
        }
    }

    let title = "Pare-feu Windows";
    match b.list(C, "/firewall").filter(|p| !p.is_empty()) {
        Some(profiles) => {
            let off: Vec<&Value> = profiles
                .iter()
                .filter(|p| p["enabled"].as_bool() != Some(true))
                .collect();
            if off.is_empty() {
                b.push(
                    "firewall",
                    C,
                    title,
                    State::Ok,
                    "Actif sur tous les profils réseau.",
                    &[],
                );
            } else {
                b.push(
                    "firewall",
                    C,
                    title,
                    State::Critical,
                    "Désactivé pour : {names}.",
                    &[("names", names(&off, "profile_category"))],
                )
                .advise("Réactivez le pare-feu, sauf si un pare-feu tiers le remplace.");
            }
        }
        None => b.unknown("firewall", C, title, "firewall"),
    }

    let title = "Démarrage sécurisé";
    match b.at(C, "/secure_boot").and_then(Value::as_str) {
        Some("enabled") => {
            b.push(
                "secure_boot",
                C,
                title,
                State::Ok,
                "Secure Boot est actif.",
                &[],
            );
        }
        Some("disabled") => {
            b.push(
                "secure_boot",
                C,
                title,
                State::Warning,
                "Secure Boot est désactivé dans le firmware.",
                &[],
            )
            .advise("Activez-le dans l'UEFI après avoir vérifié la compatibilité du poste.");
        }
        Some("not_applicable") => {
            b.push(
                "secure_boot",
                C,
                title,
                State::NotApplicable,
                "Le poste démarre en mode BIOS hérité.",
                &[],
            );
        }
        _ => b.unknown("secure_boot", C, title, "secure_boot"),
    }

    let title = "Module TPM";
    let enabled = b.at(C, "/tpm/enabled").and_then(Value::as_bool);
    let present = b.at(C, "/tpm_present").and_then(Value::as_bool);
    match (enabled, present) {
        (Some(true), _) => {
            let version = b
                .at(C, "/tpm/spec_version")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string();
            b.push(
                "tpm",
                C,
                title,
                State::Ok,
                "TPM actif, version {version}.",
                &[("version", version)],
            );
        }
        (Some(false), _) => {
            b.push(
                "tpm",
                C,
                title,
                State::Warning,
                "Le TPM est présent mais désactivé.",
                &[],
            )
            .advise("Activez le TPM dans l'UEFI.");
        }
        (None, Some(true)) => {
            b.push(
                "tpm",
                C,
                title,
                State::Unknown,
                "TPM présent ; son état exige les droits administrateur.",
                &[],
            );
        }
        (None, Some(false)) => {
            b.push("tpm", C, title, State::Warning, "Aucun TPM détecté.", &[])
                .advise("Vérifiez que le TPM est activé dans l'UEFI.");
        }
        _ => b.unknown("tpm", C, title, "tpm"),
    }

    let title = "Chiffrement BitLocker";
    let protection = b.list(C, "/bitlocker").and_then(|volumes| {
        volumes
            .iter()
            .find(|v| v["system"].as_bool() == Some(true))
            .map(|v| text(v, "protection"))
    });
    match protection.as_deref() {
        Some("enabled") => {
            b.push(
                "bitlocker",
                C,
                title,
                State::Ok,
                "Le volume système est protégé.",
                &[],
            );
        }
        Some("encrypting") => {
            b.push(
                "bitlocker",
                C,
                title,
                State::Ok,
                "Chiffrement du volume système en cours.",
                &[],
            );
        }
        Some("disabled" | "decrypting") => {
            b.push(
                "bitlocker",
                C,
                title,
                State::Warning,
                "Le volume système n'est pas chiffré.",
                &[],
            )
            .advise(
                "Activez BitLocker sur les postes mobiles et sauvegardez la clé de récupération.",
            );
        }
        Some("suspended" | "awaiting_activation") => {
            b.push(
                "bitlocker",
                C,
                title,
                State::Warning,
                "Le volume est chiffré mais la protection n'est pas active.",
                &[],
            )
            .advise("Reprenez ou finalisez la protection BitLocker.");
        }
        Some("not_applicable") => {
            b.push(
                "bitlocker",
                C,
                title,
                State::NotApplicable,
                "Le volume système ne prend pas en charge BitLocker.",
                &[],
            );
        }
        _ => b.unknown("bitlocker", C, title, "bitlocker"),
    }

    let title = "Contrôle de compte (UAC)";
    match b.at(C, "/uac/enabled").and_then(Value::as_bool) {
        Some(true) => {
            if b.at(C, "/uac/admin_prompt").and_then(Value::as_str) == Some("never") {
                b.push(
                    "uac",
                    C,
                    title,
                    State::Warning,
                    "UAC est actif mais élève les administrateurs sans confirmation.",
                    &[],
                )
                .advise("Rétablissez la demande de confirmation par défaut.");
            } else {
                b.push("uac", C, title, State::Ok, "UAC est actif.", &[]);
            }
        }
        Some(false) => {
            b.push("uac", C, title, State::Critical, "UAC est désactivé.", &[])
                .advise("Réactivez UAC puis redémarrez le poste.");
        }
        None => b.unknown("uac", C, title, "uac"),
    }

    let title = "Comptes locaux sensibles";
    match b.list(C, "/accounts") {
        Some(accounts) => {
            let exposed: Vec<&Value> = accounts
                .iter()
                .filter(|a| {
                    a["enabled"].as_bool() == Some(true)
                        && (matches!(a["built_in"].as_str(), Some("administrator" | "guest"))
                            || a["password_required"].as_bool() == Some(false))
                })
                .collect();
            if exposed.is_empty() {
                b.push(
                    "local_accounts",
                    C,
                    title,
                    State::Ok,
                    "Aucun compte intégré actif ni compte sans mot de passe obligatoire.",
                    &[],
                );
            } else {
                b.push(
                    "local_accounts",
                    C,
                    title,
                    State::Warning,
                    "Comptes à vérifier : {names}.",
                    &[("names", names(&exposed, "account_name"))],
                )
                .advise("Désactivez les comptes intégrés inutiles et imposez un mot de passe.");
            }
        }
        None => b.unknown("local_accounts", C, title, "accounts"),
    }

    let title = "Bureau à distance";
    match b.at(C, "/remote_desktop/enabled").and_then(Value::as_bool) {
        Some(false) => {
            b.push(
                "remote_desktop",
                C,
                title,
                State::Ok,
                "Le Bureau à distance est désactivé.",
                &[],
            );
        }
        Some(true) => {
            if b.at(C, "/remote_desktop/network_authentication")
                .and_then(Value::as_bool)
                == Some(true)
            {
                b.push(
                    "remote_desktop",
                    C,
                    title,
                    State::Ok,
                    "Actif avec authentification au niveau du réseau.",
                    &[],
                );
            } else {
                b.push(
                    "remote_desktop",
                    C,
                    title,
                    State::Warning,
                    "Actif sans authentification au niveau du réseau.",
                    &[],
                )
                .advise("Exigez l'authentification au niveau du réseau (NLA).");
            }
        }
        None => b.unknown("remote_desktop", C, title, "remote_desktop"),
    }

    let title = "Protocole SMBv1";
    match b.at(C, "/smb1_server").and_then(Value::as_bool) {
        Some(false) => {
            b.push(
                "smb1",
                C,
                title,
                State::Ok,
                "Le serveur SMBv1 est désactivé.",
                &[],
            );
        }
        Some(true) => {
            b.push(
                "smb1",
                C,
                title,
                State::Critical,
                "Le serveur SMBv1, vulnérable et obsolète, est actif.",
                &[],
            )
            .advise("Désactivez SMBv1 après avoir vérifié qu'aucun équipement ancien n'en dépend.");
        }
        None => b.unknown("smb1", C, title, "smb1_server"),
    }
}

fn updates(b: &mut Builder) {
    const C: Category = Category::Updates;
    let title = "Mises à jour en attente";
    match b.list(C, "/pending") {
        Some(pending) => {
            let security = pending
                .iter()
                .filter(|u| u["security"].as_bool() == Some(true))
                .count();
            let params = [
                ("count", pending.len().to_string()),
                ("security", security.to_string()),
            ];
            if security > 0 {
                b.push(
                    "pending_updates",
                    C,
                    title,
                    State::Critical,
                    "{security} mise(s) à jour de sécurité en attente ({count} au total).",
                    &params,
                )
                .advise("Installez les mises à jour depuis Windows Update.");
            } else if pending.is_empty() {
                b.push(
                    "pending_updates",
                    C,
                    title,
                    State::Ok,
                    "Aucune mise à jour en attente.",
                    &[],
                );
            } else {
                b.push(
                    "pending_updates",
                    C,
                    title,
                    State::Warning,
                    "{count} mise(s) à jour en attente, aucune de sécurité.",
                    &params,
                )
                .advise("Installez les mises à jour depuis Windows Update.");
            }
        }
        None => b.unknown("pending_updates", C, title, "pending"),
    }

    let title = "Service Windows Update";
    match b.at(C, "/service/start_mode").and_then(Value::as_str) {
        Some("disabled") => {
            b.push(
                "update_service",
                C,
                title,
                State::Critical,
                "Le service Windows Update est désactivé.",
                &[],
            )
            .advise("Rétablissez le démarrage manuel du service, sauf stratégie contraire.");
        }
        // Service à la demande : « arrêté » est son état normal au repos.
        Some(_) => {
            b.push(
                "update_service",
                C,
                title,
                State::Ok,
                "Le service est disponible.",
                &[],
            );
        }
        None => b.unknown("update_service", C, title, "service"),
    }
}

fn performance(b: &mut Builder) {
    const C: Category = Category::Performance;
    let title = "Mémoire vive";
    match b.at(C, "/memory/used_percent").and_then(Value::as_f64) {
        Some(used) => {
            let params = [("used", format!("{used:.0}"))];
            if used >= 90.0 {
                b.push(
                    "memory_usage",
                    C,
                    title,
                    State::Warning,
                    "{used} % de la mémoire est utilisée.",
                    &params,
                )
                .advise("Identifiez les processus les plus gourmands depuis la page Performances.");
            } else {
                b.push(
                    "memory_usage",
                    C,
                    title,
                    State::Ok,
                    "{used} % de la mémoire est utilisée.",
                    &params,
                );
            }
        }
        None => b.unknown("memory_usage", C, title, "memory"),
    }
}

fn services(b: &mut Builder) {
    const C: Category = Category::Services;
    let title = "Services automatiques en échec";
    match b.list(C, "/failed_services") {
        Some(failed) if failed.is_empty() => {
            b.push(
                "failed_services",
                C,
                title,
                State::Ok,
                "Aucun service automatique en échec.",
                &[],
            );
        }
        Some(failed) => {
            let items: Vec<&Value> = failed.iter().collect();
            b.push(
                "failed_services",
                C,
                title,
                State::Warning,
                "{count} service(s) arrêté(s) sur erreur : {names}.",
                &[
                    ("count", failed.len().to_string()),
                    ("names", names(&items, "display_name")),
                ],
            )
            .advise("Consultez le journal système pour connaître la cause.");
        }
        None => b.unknown("failed_services", C, title, "services"),
    }
}

fn startup(b: &mut Builder) {
    const C: Category = Category::Startup;
    let title = "Entrées de démarrage";
    match b.list(C, "/startup_entries") {
        Some(entries) => {
            let invalid: Vec<&Value> = entries
                .iter()
                .filter(|e| {
                    e["invalid"].as_bool() == Some(true) && e["enabled"].as_bool() == Some(true)
                })
                .collect();
            if invalid.is_empty() {
                b.push(
                    "startup_entries",
                    C,
                    title,
                    State::Ok,
                    "Toutes les entrées actives ciblent un fichier existant.",
                    &[],
                );
            } else {
                b.push(
                    "startup_entries",
                    C,
                    title,
                    State::Warning,
                    "Cible introuvable pour : {names}.",
                    &[("names", names(&invalid, "name"))],
                )
                .advise("Désactivez ces entrées depuis la gestion du démarrage.");
            }
        }
        None => b.unknown("startup_entries", C, title, "startup"),
    }
}

fn events(b: &mut Builder) {
    const C: Category = Category::Events;
    let title = "Arrêts inattendus";
    match (
        b.list(C, "/events"),
        b.at(C, "/unexpected_shutdowns").and_then(Value::as_u64),
    ) {
        (Some(_), Some(0)) => {
            b.push(
                "unexpected_shutdowns",
                C,
                title,
                State::Ok,
                "Aucun arrêt brutal ni écran bleu sur 7 jours.",
                &[],
            );
        }
        (Some(_), Some(count)) => {
            b.push(
                "unexpected_shutdowns",
                C,
                title,
                State::Warning,
                "{count} arrêt(s) brutal(aux) ou écran(s) bleu(s) sur 7 jours.",
                &[("count", count.to_string())],
            )
            .advise("Examinez les événements critiques, l'alimentation et la mémoire.");
        }
        _ => b.unknown("unexpected_shutdowns", C, title, "events"),
    }
}

/// Constats pour un ensemble de catégories.
#[tauri::command]
pub async fn get_findings(
    collector: tauri::State<'_, crate::collect::Collector>,
    categories: Vec<Category>,
    refresh: Option<bool>,
) -> Result<Vec<Finding>, String> {
    let sections = collector
        .get_many(&categories, refresh.unwrap_or(false), |_| {})
        .await;
    Ok(analyze(&sections))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::{Issue, SectionStatus};
    use serde_json::json;

    fn section(category: Category, data: Value) -> Section {
        Section {
            category,
            status: SectionStatus::Ok,
            collected_at: "2026-12-24T00:00:00Z".into(),
            duration_ms: 1,
            data,
            issues: vec![],
        }
    }

    fn state(findings: &[Finding], id: &str) -> State {
        findings
            .iter()
            .find(|f| f.id == id)
            .unwrap_or_else(|| panic!("constat {id} absent"))
            .state
    }

    #[test]
    fn missing_data_is_never_reported_as_compliant() {
        let sections: Vec<Section> = Category::ALL
            .into_iter()
            .map(|category| section(category, Value::Null))
            .collect();
        let findings = analyze(&sections);
        assert!(findings.len() >= 20);
        for finding in findings {
            assert_eq!(finding.state, State::Unknown, "{}", finding.id);
        }
    }

    #[test]
    fn denied_reads_explain_how_to_get_the_data() {
        let mut denied = section(Category::Security, json!({ "smb1_server": null }));
        denied.issues.push(Issue {
            scope: "smb1_server".into(),
            code: "denied".into(),
            message: "refus".into(),
        });
        let findings = analyze(&[denied]);
        let smb = findings.iter().find(|f| f.id == "smb1").expect("smb1");
        assert_eq!(smb.detail, DENIED);
    }

    #[test]
    fn third_party_antivirus_is_accepted_when_defender_is_off() {
        let findings = analyze(&[section(
            Category::Security,
            json!({
                "defender": { "realtime_enabled": false },
                "antivirus_products": [{ "name": "Autre AV", "enabled": true, "up_to_date": true }]
            }),
        )]);
        assert_eq!(state(&findings, "antivirus"), State::Ok);
    }

    #[test]
    fn disabled_protections_are_critical() {
        let findings = analyze(&[section(
            Category::Security,
            json!({
                "defender": { "realtime_enabled": false },
                "antivirus_products": [],
                "firewall": [{ "profile_category": "public", "enabled": false }],
                "uac": { "enabled": false },
                "secure_boot": "not_applicable",
                "smb1_server": true
            }),
        )]);
        for id in ["antivirus", "firewall", "uac", "smb1"] {
            assert_eq!(state(&findings, id), State::Critical, "{id}");
        }
        assert_eq!(state(&findings, "secure_boot"), State::NotApplicable);
        assert_eq!(findings[0].state, State::Critical);
    }

    #[test]
    fn idle_update_service_is_normal_but_disabled_is_not() {
        let with = |mode: &str| {
            analyze(&[section(
                Category::Updates,
                json!({ "service": { "start_mode": mode, "state": "stopped" }, "pending": [] }),
            )])
        };
        assert_eq!(state(&with("manual"), "update_service"), State::Ok);
        assert_eq!(state(&with("disabled"), "update_service"), State::Critical);
    }

    #[test]
    fn disk_states_follow_the_worst_signal() {
        let findings = analyze(&[section(
            Category::Storage,
            json!({
                "disks": [
                    { "name": "A", "number": "0", "health": "healthy", "smart_failure_predicted": true },
                    { "name": "B", "number": "1", "health": "healthy" },
                    { "name": "C", "number": "2", "health": "unknown" }
                ],
                "volumes": [{ "drive_letter": "C:", "free_percent": 4.0 }]
            }),
        )]);
        assert_eq!(state(&findings, "disk_health_0"), State::Critical);
        assert_eq!(state(&findings, "disk_health_1"), State::Ok);
        assert_eq!(state(&findings, "disk_health_2"), State::Unknown);
        assert_eq!(state(&findings, "free_space_c"), State::Critical);
    }
}
