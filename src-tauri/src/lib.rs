mod cleanup;
mod commands;
mod health;
mod journal;
mod operations;
mod registry;
mod services;
mod storage;
mod tweaks;
mod util;

pub use commands::*;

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
            let _ = writeln!(
                f,
                "[{}][neoget][ERROR] {}",
                chrono::Local::now().format("%Y-%m-%d][%H:%M:%S"),
                msg
            );
        }
    }));

    if let Err(err) = tauri::Builder::default()
        .manage(operations::OperationManager::new())
        .manage(AppState::new())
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
            commands::get_software_list,
            operations::queue_install,
            operations::queue_install_batch,
            operations::queue_upgrade,
            operations::queue_upgrade_batch,
            operations::queue_uninstall,
            operations::list_operations,
            commands::check_winget,
            commands::install_winget,
            commands::get_installation_status,
            commands::is_admin,
            commands::search_winget,
            commands::relaunch_as_admin,
            commands::check_upgrades,
            commands::get_installed_software,
            commands::export_configuration,
            commands::import_configuration,
            commands::get_system_diagnostic,
            commands::reset_winget_sources,
            commands::update_winget_sources,
            commands::remove_winget_source,
            commands::list_winget_sources,
            commands::run_winget_maintenance_profile,
            commands::cleanup_winget_download_cache,
            commands::open_delivery_optimization_settings,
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
            health::get_system_health,
            health::run_health_action,
            commands::restart_explorer_shell,
            commands::list_windows_app_packages,
            commands::remove_windows_app_package,
            commands::list_startup_entries,
            commands::set_startup_entry_enabled,
            commands::list_scheduled_tasks,
            commands::set_scheduled_task_enabled,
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
                chrono::Local::now().format("%Y-%m-%d][%H:%M:%S"),
                err
            );
        }
        std::process::exit(1);
    }
}
