//! Mise en forme des rapports. Le rendu est générique : il parcourt les
//! sections et s'appuie sur les libellés communs à l'interface.

use super::Report;
use crate::collect::{Issue, SectionStatus};
use crate::findings::State;
use crate::i18n::{field_label, format_value, tr, Lang};
use serde_json::Value;

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn state_label(lang: Lang, state: State) -> String {
    tr(
        lang,
        match state {
            State::Critical => "Critique",
            State::Warning => "À corriger",
            State::Unknown => "Inconnu",
            State::NotApplicable => "Non applicable",
            State::Ok => "Conforme",
        },
    )
}

fn state_class(state: State) -> &'static str {
    match state {
        State::Critical => "critical",
        State::Warning => "warning",
        State::Unknown => "unknown",
        State::NotApplicable => "na",
        State::Ok => "ok",
    }
}

pub fn category_label(lang: Lang, id: &str) -> String {
    field_label(lang, &format!("category_{id}"))
}

fn issue_text(lang: Lang, issue: &Issue) -> String {
    let reason = tr(
        lang,
        match issue.code.as_str() {
            "denied" => "droits administrateur requis",
            "unsupported" => "non pris en charge sur ce poste",
            _ => "lecture impossible",
        },
    );
    format!("{} : {}", field_label(lang, &issue.scope), reason)
}

/// Tableau d'objets : colonnes dans l'ordre de première apparition.
fn columns(items: &[Value]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for item in items.iter().filter_map(Value::as_object) {
        for key in item.keys() {
            if !keys.contains(key) {
                keys.push(key.clone());
            }
        }
    }
    // Une colonne sans aucune valeur n'apporte rien à la lecture.
    keys.retain(|key| items.iter().any(|item| !item[key].is_null()));
    keys
}

fn is_table(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|items| items.first().is_some_and(Value::is_object))
}

fn html_value(lang: Lang, key: &str, value: &Value, out: &mut String) {
    if let Value::Object(map) = value {
        let (nested, simple): (Vec<_>, Vec<_>) =
            map.iter().partition(|(_, v)| v.is_object() || is_table(v));
        if !simple.is_empty() {
            out.push_str("<dl>");
            for (name, item) in simple {
                out.push_str(&format!(
                    "<div><dt>{}</dt><dd{}>{}</dd></div>",
                    escape(&field_label(lang, name)),
                    if item.is_null() {
                        " class=\"none\""
                    } else {
                        ""
                    },
                    escape(&format_value(lang, name, item))
                ));
            }
            out.push_str("</dl>");
        }
        for (name, item) in nested {
            let count = item
                .as_array()
                .map(|items| format!(" <small>{}</small>", items.len()))
                .unwrap_or_default();
            out.push_str(&format!(
                "<h3>{}{}</h3>",
                escape(&field_label(lang, name)),
                count
            ));
            html_value(lang, name, item, out);
        }
    } else if is_table(value) {
        let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
        let keys = columns(items);
        out.push_str("<div class=\"scroll\"><table><thead><tr>");
        for name in &keys {
            out.push_str(&format!("<th>{}</th>", escape(&field_label(lang, name))));
        }
        out.push_str("</tr></thead><tbody>");
        for item in items {
            out.push_str("<tr>");
            for name in &keys {
                let cell = &item[name];
                let text = if cell.is_null() {
                    "—".to_string()
                } else {
                    format_value(lang, name, cell)
                };
                let numeric = if cell.is_number() { " class=\"n\"" } else { "" };
                out.push_str(&format!("<td{numeric}>{}</td>", escape(&text)));
            }
            out.push_str("</tr>");
        }
        out.push_str("</tbody></table></div>");
    } else {
        out.push_str(&format!(
            "<p>{}</p>",
            escape(&format_value(lang, key, value))
        ));
    }
}

const STYLE: &str = r#"
:root{color-scheme:light dark;--bg:#f5f6f7;--card:#fff;--ink:#12181d;--mute:#5b6770;--line:#dde2e6;--crit:#b4232c;--warn:#8a5a00;--ok:#1b6e4b;--unk:#4a5a78;--accent:#0b7d6d}
@media(prefers-color-scheme:dark){:root{--bg:#0d1317;--card:#141c22;--ink:#e8edf0;--mute:#94a2ad;--line:#27323a;--crit:#ff8a8f;--warn:#f0b84a;--ok:#63d2a0;--unk:#a3b4d6;--accent:#35cdb5}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--ink);font:14px/1.5 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
main{max-width:1180px;margin:0 auto;padding:32px 24px 64px}h1{font-size:26px;line-height:1.2;margin:0 0 4px}h2{font-size:18px;margin:0}h3{font-size:14px;margin:20px 0 8px}small{color:var(--mute);font-weight:400}
.meta{color:var(--mute);margin:0 0 24px}.totals{display:flex;flex-wrap:wrap;gap:8px 28px;padding:16px 0;border-top:1px solid var(--line);border-bottom:1px solid var(--line);margin-bottom:28px}.totals b{font-size:22px;margin-right:6px;font-variant-numeric:tabular-nums}
.critical{color:var(--crit)}.warning{color:var(--warn)}.ok{color:var(--ok)}.unknown{color:var(--unk)}.na,.none{color:var(--mute)}
.findings td:first-child{white-space:nowrap;font-weight:600}.findings p{margin:2px 0 0;color:var(--mute)}
details{background:var(--card);border:1px solid var(--line);border-radius:6px;margin:12px 0}summary{cursor:pointer;padding:14px 18px;display:flex;align-items:baseline;gap:12px}summary small{margin-left:auto}.body{padding:0 18px 18px}
dl{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:10px 24px;margin:8px 0}dt{color:var(--mute);font-size:12px}dd{margin:0;overflow-wrap:anywhere}
.scroll{overflow-x:auto}table{border-collapse:collapse;width:100%;font-size:13px}th{text-align:left;color:var(--mute);font-weight:600;white-space:nowrap}th,td{padding:7px 12px 7px 0;border-bottom:1px solid var(--line);vertical-align:top}td{overflow-wrap:anywhere;max-width:420px}.n{white-space:nowrap;font-variant-numeric:tabular-nums}
.issues{color:var(--unk);margin:8px 0;padding-left:18px}footer{color:var(--mute);margin-top:32px;font-size:12px}
@media print{body{background:#fff}main{max-width:none;padding:0}details{break-inside:auto;border:0}.scroll{overflow:visible}tr{break-inside:avoid}}
"#;

pub fn html(report: &Report) -> String {
    let lang = report.language;
    let t = |text: &str| escape(&tr(lang, text));
    let title = format!(
        "{} {}",
        tr(lang, "Rapport d'audit"),
        report.host_name.as_deref().unwrap_or("")
    );
    let title = escape(title.trim());
    let mut out = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>{STYLE}</style></head><body><main><h1>{title}</h1><p class=\"meta\">{} · {}{}{}</p>",
        lang.code(),
        escape(&format_value(lang, "generated_at", &Value::String(report.generated_at.clone()))),
        escape(&report.generator),
        if report.elevated { String::new() } else { format!(" · {}", t("audit sans droits administrateur")) },
        if report.anonymized { format!(" · {}", t("rapport anonymisé")) } else { String::new() },
    );

    let s = &report.summary;
    out.push_str("<div class=\"totals\">");
    for (count, state) in [
        (s.critical, State::Critical),
        (s.warning, State::Warning),
        (s.unknown, State::Unknown),
        (s.ok, State::Ok),
        (s.not_applicable, State::NotApplicable),
    ] {
        out.push_str(&format!(
            "<span class=\"{}\"><b>{count}</b>{}</span>",
            state_class(state),
            escape(&state_label(lang, state))
        ));
    }
    out.push_str("</div>");

    if !report.findings.is_empty() {
        out.push_str(&format!(
            "<h2>{}</h2><div class=\"scroll\"><table class=\"findings\"><tbody>",
            t("Constats et recommandations")
        ));
        for finding in &report.findings {
            out.push_str(&format!(
                "<tr><td class=\"{}\">{}</td><td><b>{}</b><p>{}</p></td><td>{}</td></tr>",
                state_class(finding.state),
                escape(&state_label(lang, finding.state)),
                escape(&finding.title),
                escape(&finding.detail),
                escape(finding.advice.as_deref().unwrap_or(""))
            ));
        }
        out.push_str("</tbody></table></div>");
    }

    out.push_str(&format!(
        "<h2 style=\"margin-top:32px\">{}</h2>",
        t("Données collectées")
    ));
    for section in &report.sections {
        out.push_str(&format!(
            "<details><summary><h2>{}</h2><small>{}</small></summary><div class=\"body\">",
            escape(&category_label(lang, section.category.id())),
            t(match section.status {
                SectionStatus::Ok => "Collecte complète",
                SectionStatus::Partial => "Collecte partielle",
                SectionStatus::Failed => "Collecte impossible",
            })
        ));
        if !section.issues.is_empty() {
            out.push_str("<ul class=\"issues\">");
            for issue in &section.issues {
                out.push_str(&format!("<li>{}</li>", escape(&issue_text(lang, issue))));
            }
            out.push_str("</ul>");
        }
        if !section.data.is_null() {
            html_value(lang, "", &section.data, &mut out);
        }
        out.push_str("</div></details>");
    }
    out.push_str(&format!(
        "<footer>{}</footer></main></body></html>\n",
        t("Une donnée « indisponible » ou « inconnue » ne vaut jamais conformité.")
    ));
    out
}

fn text_value(lang: Lang, value: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    let Some(map) = value.as_object() else { return };
    for (name, item) in map {
        let label = field_label(lang, name);
        if item.is_object() {
            out.push_str(&format!("{pad}{label}\n"));
            text_value(lang, item, indent + 2, out);
        } else if is_table(item) {
            let items = item.as_array().map(Vec::as_slice).unwrap_or_default();
            out.push_str(&format!("{pad}{label} ({})\n", items.len()));
            let keys = columns(items);
            for row in items {
                let cells: Vec<String> = keys
                    .iter()
                    .filter(|key| !row[*key].is_null())
                    .map(|key| {
                        format!(
                            "{}: {}",
                            field_label(lang, key),
                            format_value(lang, key, &row[key])
                        )
                    })
                    .collect();
                out.push_str(&format!("{pad}  - {}\n", cells.join(" | ")));
            }
        } else {
            out.push_str(&format!(
                "{pad}{label} : {}\n",
                format_value(lang, name, item)
            ));
        }
    }
}

pub fn text(report: &Report) -> String {
    let lang = report.language;
    let rule = "=".repeat(72);
    let mut out = format!(
        "{rule}\n{} {}\n{} | {}\n",
        tr(lang, "Rapport d'audit").to_uppercase(),
        report.host_name.as_deref().unwrap_or(""),
        format_value(
            lang,
            "generated_at",
            &Value::String(report.generated_at.clone())
        ),
        report.generator
    );
    if !report.elevated {
        out.push_str(&format!(
            "{}\n",
            tr(lang, "audit sans droits administrateur")
        ));
    }
    if report.anonymized {
        out.push_str(&format!("{}\n", tr(lang, "rapport anonymisé")));
    }
    out.push_str(&format!(
        "{rule}\n\n{}\n{}\n",
        tr(lang, "Constats et recommandations"),
        "-".repeat(72)
    ));
    for finding in &report.findings {
        out.push_str(&format!(
            "[{}] {} : {}\n",
            state_label(lang, finding.state),
            finding.title,
            finding.detail
        ));
        if let Some(advice) = &finding.advice {
            out.push_str(&format!("    -> {advice}\n"));
        }
    }
    for section in &report.sections {
        out.push_str(&format!(
            "\n{}\n{}\n",
            category_label(lang, section.category.id()),
            "-".repeat(72)
        ));
        for issue in &section.issues {
            out.push_str(&format!("! {}\n", issue_text(lang, issue)));
        }
        text_value(lang, &section.data, 0, &mut out);
    }
    out.replace('\n', "\r\n")
}
