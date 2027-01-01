//! Integration tests for Phase 1 foundation contracts.

use std::fs;

use vorqex_core::diagnostics::detect_project_languages;
use vorqex_core::{OperatingMode, ProjectConfig, SystemProfile, VorqexConfig};

#[test]
fn system_profile_detects_valid_host_metadata() {
    let profile = SystemProfile::detect();
    assert!(!profile.os.is_empty());
    assert!(!profile.arch.is_empty());
    assert!(profile.cpu_cores >= 1);

    if cfg!(target_os = "linux") {
        assert!(profile.total_ram_mb.is_some());
        assert!(profile.process_rss_kb.is_some());
    }
}

#[test]
fn all_operating_modes_produce_valid_configs() {
    for mode in [
        OperatingMode::Nano,
        OperatingMode::Lite,
        OperatingMode::Standard,
        OperatingMode::Full,
        OperatingMode::Enterprise,
    ] {
        let cfg = VorqexConfig::for_mode(mode);
        assert!(cfg.validate().is_ok(), "mode {mode} should validate");
        assert!(cfg.rootless, "rootless must be enabled by default");
        assert!(cfg.effective_tokio_workers(8) >= 1);
    }
}

#[test]
fn project_init_detection_and_config_roundtrip() {
    let dir = std::env::temp_dir().join(format!("vorqex_int_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    fs::write(dir.join("package.json"), r#"{"name":"web"}"#).expect("write package.json");

    let detected = detect_project_languages(&dir);
    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].runtime, "nodejs");

    let cfg = ProjectConfig::new("web-app", &detected[0].runtime);
    let toml_path = dir.join("vorqex.toml");
    cfg.save_to_file(&toml_path, false).expect("save vorqex.toml");

    let loaded = ProjectConfig::load_from_file(&toml_path).expect("reload vorqex.toml");
    assert_eq!(loaded.name, "web-app");
    assert_eq!(loaded.runtime, "nodejs");

    let _ = fs::remove_dir_all(&dir);
}
