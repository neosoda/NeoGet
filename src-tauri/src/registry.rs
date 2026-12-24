//! Registre Windows : lecture et écriture natives via `reg.exe`.
//!
//! Aucun shell n'est utilisé : les arguments sont passés directement au
//! processus, ce qui élimine toute surface d'injection. Les noms de clés et de
//! valeurs sont malgré tout validés, et les opérations sont journalisées par le
//! module de sauvegarde avant toute écriture.

use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Valeur de registre typée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum RegValue {
    Dword(u32),
    Qword(u64),
    String(String),
    ExpandString(String),
    Binary(Vec<u8>),
    MultiString(Vec<String>),
}

impl RegValue {
    /// Nom de type attendu par `reg.exe`.
    pub fn type_name(&self) -> &'static str {
        match self {
            RegValue::Dword(_) => "REG_DWORD",
            RegValue::Qword(_) => "REG_QWORD",
            RegValue::String(_) => "REG_SZ",
            RegValue::ExpandString(_) => "REG_EXPAND_SZ",
            RegValue::Binary(_) => "REG_BINARY",
            RegValue::MultiString(_) => "REG_MULTI_SZ",
        }
    }

    /// Représentation attendue par `reg add /d`.
    pub fn to_reg_data(&self) -> String {
        match self {
            RegValue::Dword(value) => format!("0x{:x}", value),
            RegValue::Qword(value) => format!("0x{:x}", value),
            RegValue::String(text) | RegValue::ExpandString(text) => text.clone(),
            RegValue::Binary(bytes) => bytes.iter().map(|b| format!("{:02X}", b)).collect(),
            RegValue::MultiString(values) => values.join("\\0"),
        }
    }
}

/// Ruches autorisées.
pub fn normalize_hive(hive: &str) -> Result<&'static str, String> {
    match hive.trim().to_uppercase().as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => Ok("HKEY_CURRENT_USER"),
        "HKLM" | "HKEY_LOCAL_MACHINE" => Ok("HKEY_LOCAL_MACHINE"),
        "HKU" | "HKEY_USERS" => Ok("HKEY_USERS"),
        "HKCR" | "HKEY_CLASSES_ROOT" => Ok("HKEY_CLASSES_ROOT"),
        other => Err(format!("Ruche de registre non autorisée : {}", other)),
    }
}

fn validate_key(key: &str) -> Result<(), String> {
    if key.trim().is_empty() {
        return Err("Clé de registre vide.".to_string());
    }
    if key.contains('\0') || key.contains('\n') || key.contains('\r') {
        return Err("Clé de registre invalide.".to_string());
    }
    if key.contains("..") {
        return Err("Clé de registre invalide (traversal).".to_string());
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.contains('\0') || name.contains('\n') || name.contains('\r') {
        return Err("Nom de valeur de registre invalide.".to_string());
    }
    Ok(())
}

fn run_reg(args: &[String]) -> Result<std::process::Output, String> {
    Command::new("reg.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Impossible d'exécuter reg.exe : {}", e))
}

fn full_key(hive: &str, key: &str) -> Result<String, String> {
    let hive = normalize_hive(hive)?;
    validate_key(key)?;
    Ok(format!("{}\\{}", hive, key.trim_start_matches('\\')))
}

/// Extrait une valeur typée d'une sortie de `reg query`.
///
/// Fonction pure, testée indépendamment de Windows.
pub fn parse_query_output(output: &str) -> Option<(String, RegValue)> {
    const TYPES: &[&str] = &[
        "REG_EXPAND_SZ",
        "REG_MULTI_SZ",
        "REG_DWORD_BIG_ENDIAN",
        "REG_DWORD",
        "REG_QWORD",
        "REG_BINARY",
        "REG_LINK",
        "REG_NONE",
        "REG_SZ",
    ];

    for line in output.lines() {
        let trimmed = line.trim();
        if !trimmed.contains("REG_") {
            continue;
        }
        let type_index = TYPES
            .iter()
            .filter_map(|candidate| trimmed.find(candidate).map(|idx| (idx, *candidate)))
            .min_by_key(|(idx, _)| *idx)?;
        let (index, type_name) = type_index;

        let name = trimmed[..index].trim().to_string();
        let after_type = trimmed[index + type_name.len()..].trim();

        let value = match type_name {
            "REG_DWORD" => RegValue::Dword(parse_hex_u32(after_type)?),
            "REG_QWORD" => RegValue::Qword(parse_hex_u64(after_type)?),
            "REG_SZ" => RegValue::String(after_type.to_string()),
            "REG_EXPAND_SZ" => RegValue::ExpandString(after_type.to_string()),
            "REG_BINARY" => RegValue::Binary(parse_hex_bytes(after_type)),
            "REG_MULTI_SZ" => RegValue::MultiString(
                after_type
                    .split("\\0")
                    .map(|part| part.trim().to_string())
                    .filter(|part| !part.is_empty())
                    .collect(),
            ),
            _ => continue,
        };

        return Some((name, value));
    }

    None
}

fn parse_hex_u32(raw: &str) -> Option<u32> {
    let cleaned = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    u32::from_str_radix(cleaned, 16).ok()
}

fn parse_hex_u64(raw: &str) -> Option<u64> {
    let cleaned = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    u64::from_str_radix(cleaned, 16).ok()
}

fn parse_hex_bytes(raw: &str) -> Vec<u8> {
    let cleaned: String = raw.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    cleaned
        .as_bytes()
        .chunks(2)
        .filter_map(|pair| {
            let text = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(text, 16).ok()
        })
        .collect()
}

/// Lit une valeur. `None` si la clé ou la valeur n'existe pas.
pub fn query_value(hive: &str, key: &str, name: &str) -> Result<Option<RegValue>, String> {
    let full = full_key(hive, key)?;
    validate_name(name)?;

    let mut args = vec!["query".to_string(), full.clone()];
    if name.is_empty() {
        args.push("/ve".to_string());
    } else {
        args.push("/v".to_string());
        args.push(name.to_string());
    }

    let output = run_reg(&args)?;
    if !output.status.success() {
        return Ok(None);
    }

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    Ok(parse_query_output(&stdout).map(|(_, value)| value))
}

/// Indique si une clé existe.
pub fn key_exists(hive: &str, key: &str) -> Result<bool, String> {
    let full = full_key(hive, key)?;
    let output = run_reg(&["query".to_string(), full.clone()])?;
    Ok(output.status.success())
}

/// Écrit une valeur (création ou remplacement).
pub fn set_value(hive: &str, key: &str, name: &str, value: &RegValue) -> Result<(), String> {
    let full = full_key(hive, key)?;
    validate_name(name)?;

    let mut args = vec!["add".to_string(), full.clone()];
    if name.is_empty() {
        args.push("/ve".to_string());
    } else {
        args.push("/v".to_string());
        args.push(name.to_string());
    }
    args.push("/t".to_string());
    args.push(value.type_name().to_string());
    args.push("/d".to_string());
    args.push(value.to_reg_data());
    args.push("/f".to_string());

    let output = run_reg(&args)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Échec d'écriture dans le registre ({}) : {}",
            full,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Supprime une valeur.
pub fn delete_value(hive: &str, key: &str, name: &str) -> Result<(), String> {
    let full = full_key(hive, key)?;
    validate_name(name)?;

    let mut args = vec!["delete".to_string(), full.clone()];
    if name.is_empty() {
        args.push("/ve".to_string());
    } else {
        args.push("/v".to_string());
        args.push(name.to_string());
    }
    args.push("/f".to_string());

    let output = run_reg(&args)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Échec de suppression de valeur dans le registre ({}) : {}",
            full,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Crée une clé (et ses parents).
pub fn create_key(hive: &str, key: &str) -> Result<(), String> {
    let full = full_key(hive, key)?;
    let output = run_reg(&["add".to_string(), full.clone(), "/f".to_string()])?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Échec de création de clé ({}) : {}",
            full,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Supprime une clé et son contenu.
pub fn delete_key(hive: &str, key: &str) -> Result<(), String> {
    let full = full_key(hive, key)?;
    let output = run_reg(&["delete".to_string(), full.clone(), "/f".to_string()])?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Échec de suppression de clé ({}) : {}",
            full,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dword_value() {
        let output =
            "\r\nHKEY_CURRENT_USER\\Software\\Test\r\n\r\n    HideFileExt    REG_DWORD    0x0\r\n";
        let (name, value) = parse_query_output(output).unwrap();
        assert_eq!(name, "HideFileExt");
        assert_eq!(value, RegValue::Dword(0));
    }

    #[test]
    fn parses_string_value_with_spaces() {
        let output = "    MenuShowDelay    REG_SZ    400 ms\r\n";
        let (_, value) = parse_query_output(output).unwrap();
        assert_eq!(value, RegValue::String("400 ms".to_string()));
    }

    #[test]
    fn parses_expand_string_and_qword() {
        let output = "    Path    REG_EXPAND_SZ    %SystemRoot%\\system32\r\n";
        let (_, value) = parse_query_output(output).unwrap();
        assert_eq!(
            value,
            RegValue::ExpandString("%SystemRoot%\\system32".to_string())
        );

        let output = "    Big    REG_QWORD    0x100000000\r\n";
        let (_, value) = parse_query_output(output).unwrap();
        assert_eq!(value, RegValue::Qword(0x100000000));
    }

    #[test]
    fn parses_binary_and_multi_string() {
        let output = "    Data    REG_BINARY    0102ABFF\r\n";
        let (_, value) = parse_query_output(output).unwrap();
        assert_eq!(value, RegValue::Binary(vec![0x01, 0x02, 0xAB, 0xFF]));

        let output = "    List    REG_MULTI_SZ    un\\0deux\\0trois\r\n";
        let (_, value) = parse_query_output(output).unwrap();
        assert_eq!(
            value,
            RegValue::MultiString(vec![
                "un".to_string(),
                "deux".to_string(),
                "trois".to_string()
            ])
        );
    }

    #[test]
    fn ignores_lines_without_values() {
        assert!(parse_query_output("HKEY_CURRENT_USER\\Software").is_none());
        assert!(parse_query_output("").is_none());
    }

    #[test]
    fn reg_data_round_trip() {
        assert_eq!(RegValue::Dword(1).to_reg_data(), "0x1");
        assert_eq!(RegValue::Qword(255).to_reg_data(), "0xff");
        assert_eq!(
            RegValue::Binary(vec![1, 171]).to_reg_data(),
            "01AB".to_string()
        );
        assert_eq!(
            RegValue::MultiString(vec!["a".into(), "b".into()]).to_reg_data(),
            "a\\0b"
        );
        assert_eq!(RegValue::String("x".into()).type_name(), "REG_SZ");
    }

    #[test]
    fn hive_normalization_rejects_unknown_roots() {
        assert_eq!(normalize_hive("hkcu").unwrap(), "HKEY_CURRENT_USER");
        assert_eq!(
            normalize_hive("HKEY_LOCAL_MACHINE").unwrap(),
            "HKEY_LOCAL_MACHINE"
        );
        assert!(normalize_hive("HKXX").is_err());
    }

    #[test]
    fn key_and_name_validation() {
        assert!(validate_key("").is_err());
        assert!(validate_key("Software\\..\\..").is_err());
        assert!(validate_key("Software\\Test").is_ok());
        assert!(validate_name("bad\nname").is_err());
        assert!(validate_name("Good").is_ok());
    }

    #[test]
    fn full_key_is_built_safely() {
        assert_eq!(
            full_key("HKCU", "Software\\Test").unwrap(),
            "HKEY_CURRENT_USER\\Software\\Test"
        );
        assert_eq!(
            full_key("HKCU", "\\Software\\Test").unwrap(),
            "HKEY_CURRENT_USER\\Software\\Test"
        );
    }
}
