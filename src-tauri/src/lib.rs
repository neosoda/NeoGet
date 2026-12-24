mod cleanup;
mod cli;
mod collect;
mod exec;
mod findings;
mod i18n;
mod journal;
mod nettools;
mod operations;
mod registry;
mod repair;
mod report;
mod services;
mod storage;
mod system;
mod toolkit;
mod tweaks;
mod util;
mod winget;

/// État partagé des opérations longues (annulation du nettoyage et des analyses).
pub struct AppState {
    pub cleanup_cancel: cleanup::engine::CancelFlag,
    pub storage_cancel: cleanup::engine::CancelFlag,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            cleanup_cancel: cleanup::engine::CancelFlag::new(),
            storage_cancel: cleanup::engine::CancelFlag::new(),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Avec des arguments, NeoGet s'exécute sans interface puis se termine.
    if let Some(code) = cli::run() {
        std::process::exit(code);
    }

    // Déterminer le chemin du dossier des logs (%LOCALAPPDATA%\NeoGet\logs)
    let log_path = if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        std::path::PathBuf::from(local_app_data)
            .join("NeoGet")
            .join("logs")
    } else {
        let mut p = std::env::current_exe().unwrap_or_default();
        p.pop();
        p.join("logs")
    };

    // Rotation simple : si NeoGet.log > 5 Mo, archiver en NeoGet.log.1
    let _ = std::fs::create_dir_all(&log_path);
    let active_log = log_path.join("NeoGet.log");
    if let Ok(metadata) = std::fs::metadata(&active_log) {
        if metadata.len() > 5 * 1024 * 1024 {
            let backup_log = log_path.join("NeoGet.log.1");
            let _ = std::fs::remove_file(&backup_log);
            let _ = std::fs::rename(&active_log, &backup_log);
        }
    }

    // Capture toute panique Rust dans les logs pour diagnostic immédiat
    let hook_log_path = log_path.clone();
    std::panic::set_hook(Box::new(move |info| {
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panique inconnue".to_string()
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "emplacement inconnu".to_string());
        let msg = format!("[PANIC] {} à {}", payload, location);
        eprintln!("{}", msg);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(hook_log_path.join("NeoGet.log"))
        {
            use std::io::Write;
            let _ = writeln!(f, "[{}][neoget][ERROR] {}", crate::util::now_iso(), msg);
        }
    }));

    if let Err(err) = tauri::Builder::default()
        .manage(operations::OperationManager::new())
        .manage(AppState::new())
        .manage(collect::Collector::default())
        .manage(repair::RepairCancel::default())
        .manage(report::LastReport::default())
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Folder {
                        path: log_path.clone(),
                        file_name: None,
                    }),
                ])
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            operations::queue_install,
            operations::queue_install_batch,
            operations::queue_upgrade,
            operations::queue_upgrade_batch,
            operations::queue_uninstall,
            operations::list_operations,
            winget::check_winget,
            winget::install_winget,
            system::is_admin,
            winget::search_winget,
            system::relaunch_as_admin,
            winget::check_upgrades,
            winget::get_installed_software,
            winget::export_configuration,
            winget::import_configuration,
            winget::reset_winget_sources,
            winget::update_winget_sources,
            winget::remove_winget_source,
            winget::list_winget_sources,
            winget::run_winget_maintenance_profile,
            winget::cleanup_winget_download_cache,
            winget::open_delivery_optimization_settings,
            tweaks::get_windows_tweaks,
            tweaks::apply_windows_tweak,
            tweaks::backup_list,
            tweaks::backup_restore,
            tweaks::backup_restore_many,
            tweaks::backup_delete,
            tweaks::create_restore_point,
            cleanup::cleanup_catalog_info,
            cleanup::cleanup_scan,
            cleanup::cleanup_execute,
            cleanup::cleanup_cancel,
            cleanup::cleanup_get_exclusions,
            cleanup::cleanup_set_exclusions,
            cleanup::cleanup_history,
            storage::storage_list_volumes,
            storage::storage_analyze,
            storage::storage_largest_files,
            storage::storage_file_types,
            storage::storage_duplicates,
            storage::storage_delete_files,
            storage::storage_cancel,
            storage::storage_open_in_explorer,
            storage::storage_take_snapshot,
            storage::storage_history,
            services::list_windows_services,
            services::set_service_start_type,
            services::start_windows_service,
            services::stop_windows_service,
            collect::collect_section,
            findings::get_findings,
            report::build_report,
            report::export_report,
            report::open_report,
            repair::list_repairs,
            repair::run_repair,
            repair::cancel_repair,
            nettools::net_ping,
            nettools::net_traceroute,
            nettools::net_resolve,
            nettools::net_test_port,
            nettools::set_power_plan,
            system::list_admin_tools,
            system::open_admin_tool,
            toolkit::restart_explorer_shell,
            toolkit::list_windows_app_packages,
            toolkit::remove_windows_app_package,
            toolkit::list_startup_entries,
            toolkit::set_startup_entry_enabled,
            toolkit::list_scheduled_tasks,
            toolkit::set_scheduled_task_enabled,
        ])
        .run(tauri::generate_context!())
    {
        log::error!("Échec du démarrage de NeoGet : {}", err);
        eprintln!("Échec du démarrage de NeoGet : {}", err);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path.join("NeoGet.log"))
        {
            use std::io::Write;
            let _ = writeln!(
                f,
                "[{}][neoget][ERROR] Échec du démarrage de NeoGet : {}",
                crate::util::now_iso(),
                err
            );
        }
        std::process::exit(1);
    }
}
