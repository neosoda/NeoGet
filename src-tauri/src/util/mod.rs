//! Utilitaires internes sans dépendance externe.

pub mod glob;
pub mod sha256;

use std::path::PathBuf;

/// Dossier de données applicatif : `%LOCALAPPDATA%\NeoGet`.
pub fn data_dir() -> PathBuf {
    match std::env::var("LOCALAPPDATA") {
        Ok(local) if !local.trim().is_empty() => PathBuf::from(local).join("NeoGet"),
        _ => {
            let mut fallback = std::env::current_exe().unwrap_or_default();
            fallback.pop();
            fallback.join("NeoGet")
        }
    }
}

/// Dossier de données + sous-dossier, créé à la demande.
pub fn data_subdir(name: &str) -> Result<PathBuf, String> {
    let dir = data_dir().join(name);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Impossible de créer {} : {}", dir.display(), e))?;
    Ok(dir)
}

/// Écriture atomique : fichier temporaire puis renommage.
pub fn write_atomic(path: &std::path::Path, contents: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Chemin de destination invalide.".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("Impossible de créer {} : {}", parent.display(), e))?;

    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)
        .map_err(|e| format!("Impossible d'écrire {} : {}", tmp.display(), e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Impossible de finaliser {} : {}", path.display(), e)
    })
}

/// Horodatage UNIX en secondes.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Convertit un nombre de jours depuis l'époque Unix en date civile UTC.
///
/// Algorithme de Howard Hinnant (`civil_from_days`), domaine proleptique
/// grégorien, sans dépendance externe.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // [0, 399]
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_prime = (5 * day_of_year + 2) / 153; // [0, 11]
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32; // [1, 31]
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32; // [1, 12]
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// Horodatage ISO 8601 en UTC (format `YYYY-MM-DDTHH:MM:SSZ`).
///
/// Le format UTC est préféré à l'heure locale : il est sans ambiguïté, triable
/// et ne dépend d'aucune configuration régionale.
pub fn now_iso() -> String {
    iso_from_secs(now_secs())
}

/// Horodatage ISO 8601 en UTC pour une date donnée (secondes depuis l'époque).
pub fn iso_from_secs(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year,
        month,
        day,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_maps_to_1970() {
        assert_eq!(iso_from_secs(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn known_dates_are_converted_correctly() {
        // 2000-02-29T12:00:00Z (année bissextile)
        assert_eq!(iso_from_secs(951_825_600), "2000-02-29T12:00:00Z");
        // 2026-12-24T13:14:05Z
        assert_eq!(iso_from_secs(1_798_118_045), "2026-12-24T13:14:05Z");
        // 1970-01-01T23:59:59Z (bord de journée)
        assert_eq!(iso_from_secs(86_399), "1970-01-01T23:59:59Z");
        // 1970-01-02T00:00:00Z (bascule de jour)
        assert_eq!(iso_from_secs(86_400), "1970-01-02T00:00:00Z");
        // 2000-01-01T00:00:00Z (bascule de millénaire)
        assert_eq!(iso_from_secs(946_684_800), "2000-01-01T00:00:00Z");
    }

    #[test]
    fn now_iso_has_the_expected_shape() {
        let value = now_iso();
        assert_eq!(value.len(), 20);
        assert!(value.ends_with('Z'));
        assert_eq!(&value[4..5], "-");
        assert_eq!(&value[10..11], "T");
    }
}
