//! Anonymisation des rapports destinés au partage.
//!
//! Les identifiants sont remplacés par des pseudonymes stables : la même
//! adresse garde le même alias dans tout le rapport, qui reste exploitable.

use serde_json::Value;
use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};

#[derive(Default)]
pub struct Anonymizer {
    aliases: HashMap<(&'static str, String), String>,
    counters: HashMap<&'static str, usize>,
}

/// Nature d'un champ sensible, d'après sa clé.
fn kind_of(key: &str) -> Option<&'static str> {
    match key {
        "host_name" => Some("host"),
        "user_name" | "account_name" => Some("account"),
        "domain" => Some("domain"),
        "serial_number" => Some("serial"),
        "mac_address" => Some("mac"),
        "ssid" | "profile_name" => Some("network"),
        "policy_name" => Some("policy"),
        "group_name" => Some("group"),
        "label" => Some("label"),
        _ if key.ends_with("_address") || key.ends_with("_addresses") => Some("ip"),
        _ => None,
    }
}

/// Champs du contrat JSON : leur valeur est un code, jamais une donnée du poste.
fn is_structural(key: &str) -> bool {
    matches!(
        key,
        "category"
            | "id"
            | "state"
            | "status"
            | "scope"
            | "code"
            | "action"
            | "language"
            | "generator"
            | "generated_at"
            | "collected_at"
            | "built_in"
            | "kind"
            | "log"
            | "level"
            | "start_mode"
            | "protection"
            | "profile_category"
    )
}

/// Adresses sans valeur identifiante, conservées pour rester lisibles.
fn is_generic_address(text: &str) -> bool {
    let address = text.split('/').next().unwrap_or(text);
    matches!(
        address,
        "" | "*" | "::" | "::1" | "0.0.0.0" | "255.255.255.255"
    ) || address.starts_with("127.")
        || address.starts_with("ff0")
        || address
            .parse::<Ipv4Addr>()
            .is_ok_and(|ip| ip.is_multicast())
}

impl Anonymizer {
    fn alias(&mut self, kind: &'static str, value: &str) -> String {
        let key = (kind, value.to_lowercase());
        if let Some(alias) = self.aliases.get(&key) {
            return alias.clone();
        }
        let counter = self.counters.entry(kind).or_default();
        *counter += 1;
        let alias = format!("[{kind}-{counter}]");
        self.aliases.insert(key, alias.clone());
        alias
    }

    /// Mot trop courant pour être recherché dans du texte libre.
    fn is_common(kind: &str, original: &str) -> bool {
        match kind {
            "label" | "group" | "policy" => true,
            "network" => ["network", "réseau", "unidentified", "non identifié"]
                .iter()
                .any(|word| original.contains(word)),
            "serial" => original.chars().count() < 6 || original.contains(' '),
            "domain" => original == "workgroup",
            _ => original.chars().count() < 3,
        }
    }

    /// Première passe : champs désignés comme sensibles.
    fn mask_fields(&mut self, key: &str, value: &mut Value) {
        match value {
            Value::Object(map) => {
                // Les comptes intégrés à Windows n'identifient personne.
                let built_in = map.get("built_in").is_some_and(|v| v.is_string());
                for (name, item) in map.iter_mut() {
                    if name == "message" && !item.is_null() {
                        // Texte libre d'un journal : contenu imprévisible.
                        *item = Value::String("[masked]".to_string());
                    } else if !(built_in && name == "account_name") {
                        self.mask_fields(name, item);
                    }
                }
            }
            Value::Array(items) => items
                .iter_mut()
                .for_each(|item| self.mask_fields(key, item)),
            Value::String(text) => {
                let Some(kind) = kind_of(key) else { return };
                let placeholder = matches!(
                    text.trim().to_lowercase().as_str(),
                    "" | "none" | "0" | "default string" | "to be filled by o.e.m."
                );
                if placeholder || (kind == "ip" && is_generic_address(text)) {
                    return;
                }
                *text = match (kind, text.split_once('/')) {
                    // Le préfixe réseau reste utile au diagnostic.
                    ("ip", Some((address, prefix))) => {
                        let prefix = prefix.to_string();
                        format!("{}/{}", self.alias(kind, address), prefix)
                    }
                    ("account", _) if text.contains('\\') => {
                        let short = text.rsplit('\\').next().unwrap_or_default().to_string();
                        self.alias(kind, &short)
                    }
                    _ => self.alias(kind, text),
                };
            }
            _ => {}
        }
    }

    /// Seconde passe : mêmes identifiants repris dans du texte libre.
    fn mask_text(&self, key: &str, value: &mut Value, known: &[(&str, &str)]) {
        match value {
            Value::Object(map) => {
                for (name, item) in map.iter_mut() {
                    self.mask_text(name, item, known);
                }
            }
            Value::Array(items) => items
                .iter_mut()
                .for_each(|item| self.mask_text(key, item, known)),
            Value::String(text) if !is_structural(key) => {
                let mut out = mask_profile_path(text);
                for (original, alias) in known {
                    out = replace_word(&out, original, alias);
                }
                // Un numéro de version à quatre parties ressemble à une IPv4.
                if !key.contains("version") {
                    out = mask_tokens(&out);
                }
                *text = out;
            }
            _ => {}
        }
    }

    pub fn apply(&mut self, report: &mut Value) {
        self.mask_fields("", report);
        let mut known: Vec<(&str, &str)> = self
            .aliases
            .iter()
            .filter(|((kind, original), _)| !Self::is_common(kind, original))
            .map(|((_, original), alias)| (original.as_str(), alias.as_str()))
            .collect();
        known.sort_by_key(|(original, _)| std::cmp::Reverse(original.len()));
        self.mask_text("", report, &known);
    }
}

/// Remplace `C:\Users\<nom>` sans connaître le nom.
fn mask_profile_path(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let marker = "\\users\\";
    let mut out = String::with_capacity(text.len());
    let mut position = 0;
    while let Some(found) = lower[position..].find(marker) {
        let start = position + found + marker.len();
        out.push_str(&text[position..start]);
        let rest = &text[start..];
        let end = rest.find(['\\', '"', '/']).unwrap_or(rest.len());
        let name = &rest[..end];
        if name.eq_ignore_ascii_case("public") {
            out.push_str(name);
        } else {
            out.push_str("[user]");
        }
        position = start + end;
    }
    out.push_str(&text[position..]);
    out
}

/// Remplacement insensible à la casse, limité aux mots entiers.
fn replace_word(text: &str, word: &str, alias: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let target: Vec<char> = word.chars().collect();
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let end = i + target.len();
        let matches = end <= chars.len()
            && chars[i..end].iter().zip(&target).all(|(a, b)| same(*a, *b))
            // Le crochet ouvre un alias déjà posé.
            && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '['))
            && (end == chars.len() || !chars[end].is_alphanumeric());
        if matches {
            out.push_str(alias);
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Masque adresses IP, adresses MAC et SID de compte dans un texte libre.
fn mask_tokens(text: &str) -> String {
    let is_token = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-');
    let mut out = String::with_capacity(text.len());
    let mut token = String::new();
    for c in text.chars().chain(std::iter::once('\0')) {
        if is_token(c) {
            token.push(c);
            continue;
        }
        out.push_str(&mask_token(&token));
        token.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

fn mask_token(token: &str) -> String {
    let core = token.trim_matches(|c| matches!(c, '.' | '-' | ':'));
    if core.is_empty() || is_generic_address(core) {
        return token.to_string();
    }
    let mac = |separator: char| {
        core.len() == 17
            && core.split(separator).count() == 6
            && core
                .split(separator)
                .all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_hexdigit()))
    };
    let without_port = core.split(':').next().unwrap_or(core);
    let masked = if core.starts_with("S-1-5-21-") {
        "[sid]"
    } else if mac(':') || mac('-') {
        "[mac]"
    } else if without_port.parse::<Ipv4Addr>().is_ok()
        || (core.matches(':').count() >= 2 && core.parse::<Ipv6Addr>().is_ok())
    {
        "[ip]"
    } else {
        return token.to_string();
    };
    token.replacen(core, masked, 1)
}

/// Masque les secrets passés en argument d'une commande. Appliqué à tous les
/// rapports, anonymisés ou non.
pub fn redact_secrets(value: &mut Value) {
    match value {
        Value::Object(map) => map.values_mut().for_each(redact_secrets),
        Value::Array(items) => items.iter_mut().for_each(redact_secrets),
        Value::String(text) => {
            if let Some(clean) = redact_command(text) {
                *text = clean;
            }
        }
        _ => {}
    }
}

fn redact_command(text: &str) -> Option<String> {
    const NAMES: &[&str] = &[
        "password",
        "passwd",
        "pwd",
        "token",
        "secret",
        "apikey",
        "api-key",
        "api_key",
        "credential",
    ];
    let mut changed = false;
    let mut hide_next = false;
    let words: Vec<String> = text
        .split(' ')
        .map(|word| {
            if hide_next && !word.is_empty() {
                hide_next = false;
                changed = true;
                return "***".to_string();
            }
            let lower = word.to_ascii_lowercase();
            let flag = lower.starts_with(['-', '/']);
            let assigned = lower.find(['=', ':']).filter(|index| {
                NAMES.iter().any(|name| lower[..*index].ends_with(name)) && word.len() > index + 1
            });
            if let Some(index) = assigned {
                changed = true;
                return format!("{}***", &word[..=index]);
            }
            if flag && NAMES.iter().any(|name| lower.ends_with(name)) {
                hide_next = true;
            }
            word.to_string()
        })
        .collect();
    changed.then(|| words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn identifiers_are_replaced_everywhere() {
        let mut report = json!({
            "machine": { "host_name": "LYC-PC-042" },
            "accounts": [
                { "account_name": "jdupont", "built_in": null },
                { "account_name": "Administrateur", "built_in": "administrator" }
            ],
            "adapters": [{
                "mac_address": "00-11-22-33-44-55",
                "ipv4_addresses": ["10.57.3.12/24"],
                "gateway_addresses": ["10.57.3.254"]
            }],
            "startup": { "command": "C:\\Users\\jdupont\\app.exe --srv 10.57.3.12:8080" },
            "finding": { "names": "Compte jdupont sur lyc-pc-042" },
            "events": [{ "message": "échec pour jdupont" }],
            "disk": { "serial_number": "S5GX123456" }
        });
        Anonymizer::default().apply(&mut report);
        let text = report.to_string().to_lowercase();
        for secret in ["lyc-pc-042", "jdupont", "10.57.3", "00-11-22", "s5gx123456"] {
            assert!(!text.contains(secret), "{secret} encore présent : {text}");
        }
        assert!(text.contains("administrateur"));
        assert!(text.contains("/24"));
    }

    #[test]
    fn aliases_are_stable_and_generic_addresses_kept() {
        let mut report = json!({ "rows": [
            { "local_address": "192.168.1.5" }, { "local_address": "192.168.1.5" },
            { "local_address": "127.0.0.1" }, { "local_address": "::" }
        ]});
        Anonymizer::default().apply(&mut report);
        assert_eq!(report["rows"][0], report["rows"][1]);
        assert_eq!(report["rows"][2]["local_address"], "127.0.0.1");
        assert_eq!(report["rows"][3]["local_address"], "::");
    }

    /// Un compte ou un volume nommé comme un code ne doit pas casser le contrat.
    #[test]
    fn structural_fields_survive_common_names() {
        let mut report = json!({
            "sections": [{ "category": "system", "status": "ok" }],
            "volumes": [{ "label": "System" }],
            "accounts": [{ "account_name": "system" }],
            "groups": [{ "group_name": "Storage" }],
            "finding": { "category": "storage", "detail": "Storage saturé pour system" }
        });
        Anonymizer::default().apply(&mut report);
        assert_eq!(report["sections"][0]["category"], "system");
        assert_eq!(report["finding"]["category"], "storage");
        assert_eq!(
            report["finding"]["detail"],
            "Storage saturé pour [account-1]"
        );
        assert_ne!(report["volumes"][0]["label"], "System");
    }

    #[test]
    fn common_words_are_not_replaced_in_sentences() {
        let mut report = json!({
            "adapters": [{ "profile_name": "Network 2", "description": "Hyper-V Network Adapter" }],
            "memory": [{ "serial_number": "None", "part_number": "None" }],
            "accounts": [{ "account_name": "host" }],
            "machine": { "host_name": "PC-1", "note": "PC-1 utilisé par host" }
        });
        Anonymizer::default().apply(&mut report);
        assert_eq!(report["adapters"][0]["profile_name"], "[network-1]");
        assert_eq!(
            report["adapters"][0]["description"],
            "Hyper-V Network Adapter"
        );
        assert_eq!(report["memory"][0]["part_number"], "None");
        assert_eq!(
            report["machine"]["note"],
            "[host-1] utilisé par [account-1]"
        );
    }

    #[test]
    fn version_numbers_are_not_mistaken_for_addresses() {
        let mut report = json!({ "driver_version": "10.1.1.45", "note": "vu depuis 10.1.1.45" });
        Anonymizer::default().apply(&mut report);
        assert_eq!(report["driver_version"], "10.1.1.45");
        assert_eq!(report["note"], "vu depuis [ip]");
    }

    #[test]
    fn command_line_secrets_are_always_redacted() {
        let mut value =
            json!({ "command": "agent.exe --token abc123 /password:hunter2 --port 80" });
        redact_secrets(&mut value);
        assert_eq!(
            value["command"],
            "agent.exe --token *** /password:*** --port 80"
        );
    }

    #[test]
    fn plain_text_is_left_untouched() {
        let mut value = json!({ "a": "Password policy: enabled", "b": "Token ring" });
        let before = value.clone();
        redact_secrets(&mut value);
        assert_eq!(value, before);
    }
}
