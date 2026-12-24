//! Mode ligne de commande : audits et réparations sans interface (RMM, scripts).
//!
//! Même exécutable, mêmes collecteurs et mêmes rapports que l'interface.

use crate::cleanup::engine::CancelFlag;
use crate::collect::{Category, Collector};
use crate::i18n::Lang;
use crate::report::{self, Format, Options};
use std::path::PathBuf;

const HELP: &str = "NeoGet - Windows management and diagnostic suite

USAGE
  neoget                          Open the graphical interface
  neoget audit [options]          Audit this computer and write a report
  neoget repair <id> --yes        Run one repair (see: neoget repairs)
  neoget repairs                  List repairs as JSON
  neoget --version | --help

AUDIT OPTIONS
  --categories <a,b,...>   Default: all. Values: system, hardware, storage,
                           drivers, network, connections, security, updates,
                           performance, power, services, startup, tasks,
                           events, software
  --format <html|json|txt> Several allowed, comma separated. Default: json
  --output <path|->        File, existing folder, or - for standard output.
                           Default: - for one format, current folder otherwise
  --anonymize              Replace names, addresses and serial numbers
  --lang <fr|en>           Default: Windows display language
  --fail-on <warning|critical>  Exit with code 10 when reached
  --quiet                  No progress on standard error

EXIT CODES
  0 success   1 failure   2 invalid usage   10 --fail-on threshold reached
";

const EXIT_FAILURE: i32 = 1;
const EXIT_USAGE: i32 = 2;
const EXIT_THRESHOLD: i32 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Threshold {
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Audit {
    categories: Vec<Category>,
    formats: Vec<Format>,
    output: Option<String>,
    anonymize: bool,
    lang: Option<Lang>,
    fail_on: Option<Threshold>,
    quiet: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Audit(Audit),
    Repairs,
    Repair { id: String, yes: bool },
}

fn parse(args: &[String]) -> Result<Command, String> {
    let mut args = args.iter().map(String::as_str);
    match args.next().unwrap_or_default() {
        "--help" | "-h" | "/?" | "help" => Ok(Command::Help),
        "--version" | "-V" => Ok(Command::Version),
        "repairs" => Ok(Command::Repairs),
        "repair" => {
            let (mut id, mut yes) = (None, false);
            for arg in args {
                match arg {
                    "--yes" => yes = true,
                    _ if id.is_none() && !arg.starts_with('-') => id = Some(arg.to_string()),
                    other => return Err(format!("unexpected argument: {other}")),
                }
            }
            let id = id.ok_or("missing repair id")?;
            Ok(Command::Repair { id, yes })
        }
        "audit" => {
            let mut audit = Audit {
                categories: Category::ALL.to_vec(),
                formats: vec![Format::Json],
                output: None,
                anonymize: false,
                lang: None,
                fail_on: None,
                quiet: false,
            };
            while let Some(arg) = args.next() {
                let mut value = || args.next().ok_or(format!("missing value for {arg}"));
                match arg {
                    "--anonymize" => audit.anonymize = true,
                    "--quiet" => audit.quiet = true,
                    "--output" => audit.output = Some(value()?.to_string()),
                    "--lang" => {
                        audit.lang = Some(match value()? {
                            "fr" => Lang::Fr,
                            "en" => Lang::En,
                            other => return Err(format!("unknown language: {other}")),
                        })
                    }
                    "--fail-on" => {
                        audit.fail_on = Some(match value()? {
                            "warning" => Threshold::Warning,
                            "critical" => Threshold::Critical,
                            other => return Err(format!("unknown threshold: {other}")),
                        })
                    }
                    "--categories" => {
                        audit.categories.clear();
                        for id in value()?.split(',') {
                            let category = Category::from_id(id)
                                .ok_or_else(|| format!("unknown category: {id}"))?;
                            if !audit.categories.contains(&category) {
                                audit.categories.push(category);
                            }
                        }
                    }
                    "--format" => {
                        audit.formats.clear();
                        for id in value()?.split(',') {
                            let format = Format::from_id(id)
                                .ok_or_else(|| format!("unknown format: {id}"))?;
                            if !audit.formats.contains(&format) {
                                audit.formats.push(format);
                            }
                        }
                    }
                    other => return Err(format!("unknown option: {other}")),
                }
            }
            if audit.output.as_deref() == Some("-") && audit.formats.len() > 1 {
                return Err("--output - accepts a single format".to_string());
            }
            Ok(Command::Audit(audit))
        }
        other => Err(format!("unknown command: {other}")),
    }
}

/// Rattache la console de l'appelant : l'exécutable est une application
/// graphique et n'en possède pas.
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn SetConsoleOutputCP(code_page: u32) -> i32;
        fn GetStdHandle(kind: u32) -> *mut core::ffi::c_void;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    // SAFETY: appels sans pointeur transmis ; un échec signifie seulement
    // qu'aucune console parente n'existe. Une sortie redirigée est conservée.
    unsafe {
        let redirected = !GetStdHandle(STD_OUTPUT_HANDLE).is_null();
        if !redirected && AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
            SetConsoleOutputCP(65001);
        }
    }
}

#[cfg(not(windows))]
fn attach_console() {}

fn print(text: &str) {
    use std::io::Write;
    // Un tube fermé par l'appelant ne doit pas provoquer de panique.
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn note(quiet: bool, text: &str) {
    use std::io::Write;
    if !quiet {
        let _ = writeln!(std::io::stderr(), "{text}");
    }
}

async fn run_audit(audit: Audit) -> Result<i32, String> {
    let total = audit.categories.len();
    let mut done = 0;
    let sections = Collector::default()
        .get_many(&audit.categories, true, |section| {
            done += 1;
            note(
                audit.quiet,
                &format!(
                    "[{done}/{total}] {} {:?} ({} ms)",
                    section.category.id(),
                    section.status,
                    section.duration_ms
                ),
            );
        })
        .await;
    let report = report::assemble(
        sections,
        Options {
            language: audit.lang.unwrap_or_else(Lang::system),
            anonymize: audit.anonymize,
        },
    )?;

    let to_stdout = match audit.output.as_deref() {
        Some(path) => path == "-",
        None => audit.formats.len() == 1,
    };
    if to_stdout {
        print(&report::render(&report, audit.formats[0])?);
        print("\n");
    } else {
        let target = PathBuf::from(audit.output.as_deref().unwrap_or("."));
        for format in &audit.formats {
            let path = if target.is_dir() {
                target.join(report::file_name(&report, *format))
            } else if audit.formats.len() == 1 {
                target.clone()
            } else {
                target.with_extension(format.extension())
            };
            report::write(&report, *format, &path)?;
            note(audit.quiet, &path.display().to_string());
        }
    }

    let reached = match audit.fail_on {
        Some(Threshold::Critical) => report.summary.critical > 0,
        Some(Threshold::Warning) => report.summary.critical + report.summary.warning > 0,
        None => false,
    };
    Ok(if reached { EXIT_THRESHOLD } else { 0 })
}

async fn run_repair(id: String, yes: bool) -> Result<i32, String> {
    if !yes {
        return Err("this command changes the system: add --yes to confirm".to_string());
    }
    let mut last = String::new();
    let result = crate::repair::run(&id, &CancelFlag::new(), |progress| {
        if progress.line != last {
            note(false, &progress.line);
            last = progress.line;
        }
    })
    .await?;
    let json = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
    print(&json);
    print("\n");
    Ok(if result.status == crate::repair::RepairStatus::Success {
        0
    } else {
        EXIT_FAILURE
    })
}

/// Traite les arguments. `None` : aucun argument, ouvrir l'interface.
pub fn run() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return None;
    }
    attach_console();
    let command = match parse(&args) {
        Ok(command) => command,
        Err(message) => {
            note(false, &format!("neoget: {message}\n\n{HELP}"));
            return Some(EXIT_USAGE);
        }
    };
    let outcome = tauri::async_runtime::block_on(async {
        match command {
            Command::Help => {
                print(HELP);
                Ok(0)
            }
            Command::Version => {
                print(&format!("NeoGet {}\n", env!("CARGO_PKG_VERSION")));
                Ok(0)
            }
            Command::Repairs => {
                let json = serde_json::to_string_pretty(&crate::repair::catalog())
                    .map_err(|e| e.to_string())?;
                print(&json);
                print("\n");
                Ok(0)
            }
            Command::Audit(audit) => run_audit(audit).await,
            Command::Repair { id, yes } => run_repair(id, yes).await,
        }
    });
    Some(outcome.unwrap_or_else(|message| {
        note(false, &format!("neoget: {message}"));
        EXIT_FAILURE
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(line: &str) -> Result<Command, String> {
        parse(&line.split(' ').map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn audit_defaults_to_every_category_as_json() {
        let Ok(Command::Audit(audit)) = cmd("audit") else {
            panic!("audit attendu");
        };
        assert_eq!(audit.categories.len(), Category::ALL.len());
        assert_eq!(audit.formats, [Format::Json]);
    }

    #[test]
    fn audit_options_are_parsed() {
        let Ok(Command::Audit(audit)) = cmd(
            "audit --categories security,storage,security --format html,txt --output out --anonymize --lang en --fail-on critical",
        ) else {
            panic!("audit attendu");
        };
        assert_eq!(audit.categories, [Category::Security, Category::Storage]);
        assert_eq!(audit.formats, [Format::Html, Format::Txt]);
        assert!(audit.anonymize);
        assert_eq!(audit.fail_on, Some(Threshold::Critical));
    }

    #[test]
    fn invalid_usage_is_refused() {
        for line in [
            "nope",
            "audit --categories security;calc",
            "audit --format pdf",
            "audit --output",
            "audit --output - --format html,json",
            "repair",
            "repair sfc_scan --force",
        ] {
            assert!(cmd(line).is_err(), "{line}");
        }
    }

    #[test]
    fn help_lists_every_category() {
        for category in Category::ALL {
            assert!(HELP.contains(category.id()), "{}", category.id());
        }
    }
}
