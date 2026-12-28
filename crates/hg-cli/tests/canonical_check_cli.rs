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
