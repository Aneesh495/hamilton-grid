use std::process::Command;

#[test]
fn canonical_check_cli_reports_actual_evidence_and_rejects_invalid_grid() {
    let path = std::env::temp_dir().join(format!("hg-canonical-check-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let run = Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-check", "--width", "6", "--height", "4", "--seed", "71", "--out"])
        .arg(&path)
        .output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let report = std::fs::read_to_string(&path).unwrap();
    assert!(report.contains("\"canonical_comb_check_v1\""));
    assert!(report.contains("\"independently_audited_raw_ticks\""));
    assert!(report.contains("\"checkpoint_roundtrips\""));
    assert!(report.contains("\"victory_full_board\""));
    let denied = Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-check", "--width", "5", "--height", "5", "--out"])
        .arg(&path)
        .output().unwrap();
    assert!(!denied.status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), report);
    let _ = std::fs::remove_file(path);
}


#[test]
fn canonical_index_bench_cli_emits_exact_selection_evidence() {
    let path = std::env::temp_dir().join(format!("hg-index-bench-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let run = Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-index-bench", "--width", "20", "--height", "14", "--queries", "8", "--seed", "71", "--out"])
        .arg(&path).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let report = std::fs::read_to_string(&path).unwrap();
    assert!(report.contains("canonical_index_bench_v1"));
    assert_eq!(report.matches("\"exact_matches\": 8").count(), 3);
    assert_eq!(report.matches("\"indexed_ns_decimal\"").count(), 3);
    assert_eq!(report.matches("\"literal_scan_ns_decimal\"").count(), 3);
    let invalid = Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-index-bench", "--width", "999", "--height", "999", "--out"])
        .arg(&path).output().unwrap();
    assert!(!invalid.status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), report);
    let _ = std::fs::remove_file(&path);
}


#[test]
fn canonical_window_check_cli_reports_actual_raw_ticks_and_bounds() {
    let path = std::env::temp_dir().join(format!("hg-window-check-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let run = Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-window-check", "--width", "20", "--height", "14", "--ticks", "10", "--seed", "71", "--out"])
        .arg(&path).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let report = std::fs::read_to_string(&path).unwrap();
    assert!(report.contains("canonical_raw_window_v1"));
    assert_eq!(report.matches("\"audited_raw_ticks\": 10").count(), 6);
    assert_eq!(report.matches("\"elapsed_ns_decimal\"").count(), 6);
    assert_eq!(report.matches("\"uniform_free_cell\"").count(), 3);
    assert_eq!(report.matches("\"canonical_comb_v1\"").count(), 3);
    let invalid = Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-window-check", "--width", "5", "--height", "5", "--out"])
        .arg(&path).output().unwrap();
    assert!(!invalid.status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), report);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn canonical_full_fill_cli_preserves_actual_vs_modeled_accounting() {
    let path = std::env::temp_dir().join(format!("hg-canonical-fill-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let run = Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-full-fill", "--width", "6", "--height", "4", "--seed", "71", "--out"])
        .arg(&path).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let report=std::fs::read_to_string(&path).unwrap();
    assert!(report.contains("canonical_full_fill_v1"));
    assert!(report.contains("\"independently_checked_batch_food_events\": \"21\""));
    assert!(report.contains("\"final_cells_independently_checked\": \"24\""));
    assert!(report.contains("physical_raw_probe_ticks"));
    assert!(report.contains("modeled_total_ticks"));
    let invalid=Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-full-fill", "--width", "5", "--height", "5", "--out"])
        .arg(&path).output().unwrap();
    assert!(!invalid.status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(),report);
    let _=std::fs::remove_file(path);
}

#[test]
fn canonical_raw_campaign_cli_distinguishes_requested_from_achieved() {
    let path=std::env::temp_dir().join(format!("hg-raw-campaign-{}.json",std::process::id()));
    let _=std::fs::remove_file(&path);
    let run=Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-raw-campaign","--width","6","--height","4","--ticks","8","--seed","71","--out"])
        .arg(&path).output().unwrap();
    assert!(run.status.success(),"{}",String::from_utf8_lossy(&run.stderr));
    let report=std::fs::read_to_string(&path).unwrap();
    assert!(report.contains("\"independently_simulated_raw_ticks\": \"8\""));
    assert!(report.contains("\"batched_ticks\": \"0\""));
    let invalid=Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-raw-campaign","--ticks","100000001","--out"])
        .arg(&path).output().unwrap();
    assert!(!invalid.status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(),report);
    let _=std::fs::remove_file(path);
}

#[test]
fn canonical_growth_windows_cli_reports_only_physical_continuation_ticks() {
    let path=std::env::temp_dir().join(format!("hg-growth-windows-{}.json",std::process::id()));
    let _=std::fs::remove_file(&path);
    let run=Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-growth-windows","--width","6","--height","4","--ticks","8","--seed","71","--out"])
        .arg(&path).output().unwrap();
    assert!(run.status.success(),"{}",String::from_utf8_lossy(&run.stderr));
    let report=std::fs::read_to_string(&path).unwrap();
    assert!(report.contains("canonical_growth_windows_v1"));
    assert!(report.contains("total_physical_raw_ticks"));
    assert!(report.contains("actual_growth_events"));
    assert!(report.contains("modeled_tick"));
    assert!(report.contains("\"physical_batch_ticks\": \"0\""));
    let invalid=Command::new(env!("CARGO_BIN_EXE_hamilton-grid"))
        .args(["canonical-growth-windows","--ticks","10000001","--out"])
        .arg(&path).output().unwrap();
    assert!(!invalid.status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(),report);
    let _=std::fs::remove_file(path);
}
