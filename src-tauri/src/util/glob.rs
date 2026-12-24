//! Correspondance de motifs simple (`*` et `?`), insensible à la casse.
//!
//! Volontairement minimal : les règles de nettoyage n'ont pas besoin de la
//! sémantique complète des expressions régulières, et une implémentation
//! triviale évite toute surprise de sécurité.

/// Indique si `value` correspond au motif `pattern` (`*` = 0..n caractères,
/// `?` = exactement 1 caractère). Insensible à la casse.
pub fn matches(pattern: &str, value: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let v: Vec<char> = value.to_lowercase().chars().collect();
    matches_chars(&p, &v)
}

fn matches_chars(p: &[char], v: &[char]) -> bool {
    let (mut pi, mut vi) = (0usize, 0usize);
    let (mut star_pi, mut star_vi) = (usize::MAX, 0usize);

    while vi < v.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == v[vi]) {
            pi += 1;
            vi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = pi;
            star_vi = vi;
            pi += 1;
        } else if star_pi != usize::MAX {
            pi = star_pi + 1;
            star_vi += 1;
            vi = star_vi;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }

    pi == p.len()
}

/// Indique si au moins un motif de la liste correspond.
pub fn matches_any(patterns: &[String], value: &str) -> bool {
    patterns.iter().any(|p| matches(p, value))
}

/// Indique si un chemin complet correspond à un motif de chemin.
///
/// Les séparateurs sont normalisés (`/` et `\`), la comparaison reste
/// insensible à la casse. `*` traverse les séparateurs : un motif
/// `C:\Users\*\Documents` couvre toute l'arborescence sous `Documents`.
pub fn matches_path(pattern: &str, path: &str) -> bool {
    let normalized_pattern = pattern.replace('/', "\\");
    let normalized_path = path.replace('/', "\\");
    matches(&normalized_pattern, &normalized_path)
}

/// Indique si le chemin correspond à au moins un motif de chemin.
pub fn matches_path_any(patterns: &[String], path: &str) -> bool {
    patterns.iter().any(|p| matches_path(p, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_wildcards() {
        assert!(matches("thumbcache*.db", "thumbcache_256.db"));
        assert!(matches("thumbcache*.db", "THUMBCACHE_32.DB"));
        assert!(!matches("thumbcache*.db", "iconcache_256.db"));
        assert!(matches("*.dmp", "crash.dmp"));
        assert!(!matches("*.dmp", "crash.dmp.bak"));
        assert!(matches("?", "a"));
        assert!(!matches("?", "ab"));
        assert!(matches("*", ""));
    }

    #[test]
    fn star_backtracking() {
        assert!(matches("a*b*c", "axxbyyc"));
        assert!(!matches("a*b*c", "axxbyy"));
        assert!(matches("**", "n'importe quoi"));
    }

    #[test]
    fn path_matching_normalizes_separators() {
        assert!(matches_path(
            "C:/Users/moi/Documents/*",
            "C:\\Users\\moi\\Documents\\perso\\secret.txt"
        ));
        assert!(!matches_path("C:\\Users\\moi\\*", "D:\\Users\\moi\\x"));
    }

    #[test]
    fn matches_any_and_path_any() {
        let patterns = vec!["*.tmp".to_string(), "*.log".to_string()];
        assert!(matches_any(&patterns, "a.log"));
        assert!(!matches_any(&patterns, "a.txt"));

        let path_patterns = vec!["C:\\Users\\moi\\Documents\\*".to_string()];
        assert!(matches_path_any(
            &path_patterns,
            "C:\\Users\\moi\\Documents\\a\\b.txt"
        ));
    }
}
