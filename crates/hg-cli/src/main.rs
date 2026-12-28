mod acceptance;
mod adversarial_suite_cmd;
mod analyze_cmd;
mod bench;
mod campaign;
mod canonical_check;
mod canonical_fill;
mod canonical_window;
mod cli;
mod cycle_test;
mod docs_sync;
mod doctor;
mod e2e_harness;
mod full_fill;
mod golden;
mod inspect_cmd;
mod merkle_cmd;
mod parity_repair_cmd;
mod profile_report;
mod provenance_cmd;
mod render_ppm;
mod server;
mod soak;
mod telemetry_export;

use cli::{parse_args, print_help, Command};
use hg_cycle::CyclePattern;
use hg_replay::write_atomic_bytes;
use hg_verify::{run_all_semantic_negative_controls, verify_bundle};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let cmd = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("argument error: {}", e);
            print_help();
            return ExitCode::from(2);
        }
    };

    let repo_root = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());

    let res = match cmd {
        Command::Help => {
            print_help();
            Ok(())
        }
        Command::Doctor => doctor::run_doctor(),
        Command::CycleTest { out } => cycle_test::run_cycle_test(Path::new(&out)).map(|_| ()),
        Command::FullFill {
            width,
            height,
            seed,
            out_dir,
            pattern,
        } => {
            let pat = match CyclePattern::from_str(&pattern) {
                Some(p) => p,
                None => {
                    eprintln!("unknown pattern: {}", pattern);
                    return ExitCode::from(2);
                }
            };
            full_fill::run_full_fill_and_workloads(
                width,
                height,
                seed,
                pat,
                Path::new(&out_dir),
            )
            .map(|_| ())
        }
        Command::CanonicalCheck { width, height, seed, max_ticks, out } =>
            canonical_check::run(width, height, seed, max_ticks, Path::new(&out)),
        Command::CanonicalIndexBench { width, height, queries, seed, out } =>
            canonical_check::run_index_bench(width, height, queries, seed, Path::new(&out)),
        Command::CanonicalWindowCheck { width, height, ticks, seed, out } =>
            canonical_window::run(width, height, ticks, seed, Path::new(&out)),
        Command::CanonicalFullFill { width, height, seed, out } =>
            canonical_fill::run(width, height, seed, Path::new(&out)),
        Command::CanonicalRawCampaign { width, height, seed, ticks, out } =>
            canonical_fill::run_raw(width, height, seed, ticks, Path::new(&out)),
        Command::CanonicalGrowthWindows { width, height, seed, ticks, out } =>
            canonical_fill::run_growth_windows(width, height, seed, ticks, Path::new(&out)),
        Command::Bench { out, seed } => bench::run_bench(Path::new(&out), seed).map(|_| ()),
        Command::Soak {
            duration_secs,
            out_dir,
            seed,
        } => soak::run_soak(duration_secs, seed, Path::new(&out_dir)).map(|_| ()),
        Command::SoakAudit {dir,out} => {
            let report=hg_verify::audit_soak_directory(Path::new(&dir));
            write_atomic_bytes(Path::new(&out),report.to_json().to_pretty_string().as_bytes()).and_then(|_| {
                if !report.passed { Err(format!("soak audit rejected: {}",report.reason)) }
                else {
                    println!("soak audit: durable_heartbeats={}, observed={:.2}s, full_24h={}",
                        report.durable_heartbeats_verified,report.observed_monotonic_secs,report.full_24h_satisfied);
                    Ok(())
                }
            })
        }
        Command::Acceptance { out_dir, soak_secs } => {
            acceptance::run_acceptance(Path::new(&out_dir), soak_secs)
        }
        Command::Verify { bundle, out } => {
            let rep = verify_bundle(Path::new(&bundle));
            let write_res =
                write_atomic_bytes(Path::new(&out), rep.to_json().to_pretty_string().as_bytes());
            if let Err(e) = write_res {
                Err(e)
            } else if !rep.passed {
                for f in &rep.failures {
                    eprintln!("VERIFY REJECT [{}]: {}", f.code.as_str(), f.detail);
                }
                Err("verification failed".to_string())
            } else {
                println!(
                    "verify passed: files={}, windows={}, oracle_ticks={}, final_cells={}",
                    rep.manifest_files_verified,
                    rep.windows_replayed,
                    rep.ticks_replayed_against_oracle,
                    rep.final_board_cells_verified
                );
                Ok(())
            }
        }
        Command::NegControls { bundle, out } => {
            let scratch = Path::new(&bundle)
                .parent()
                .unwrap_or(Path::new("."))
                .join("neg_scratch_cli");
            match run_all_semantic_negative_controls(Path::new(&bundle), &scratch) {
                Ok(rep) => {
                    let _ = std::fs::remove_dir_all(&scratch);
                    if let Err(e) =
                        write_atomic_bytes(Path::new(&out), rep.to_json().to_pretty_string().as_bytes())
                    {
                        Err(e)
                    } else if !rep.all_passed {
                        Err("one or more negative controls failed to reject".to_string())
                    } else {
                        println!(
                            "neg-controls passed: {}/{} semantic mutations rejected",
                            rep.passed_controls, rep.total_controls
                        );
                        Ok(())
                    }
                }
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&scratch);
                    Err(e)
                }
            }
        }
        Command::Serve {
            host,
            port,
            web_dir,
            evidence_dir,
        } => server::run_server(&host, port, Path::new(&web_dir), Path::new(&evidence_dir)),
        Command::GoldenVectors { out } => golden::export_golden_vectors(Path::new(&out)),
        Command::Inspect { path } => inspect_cmd::run_inspect(Path::new(&path)),
        Command::Campaign { out, seeds } => {
            campaign::run_campaign(Path::new(&out), seeds).map(|_| ())
        }
        Command::DocsSync { bundle } => {
            docs_sync::sync_docs_from_evidence(&repo_root, Path::new(&bundle))
        }
        Command::ArchiveBundle { bundle, out_tar } => {
            hg_replay::create_deterministic_tar(Path::new(&bundle), Path::new(&out_tar))
                .map(|n| println!("archived {} files into {}", n, out_tar))
        }
        Command::Analyze { out_dir, seed } => analyze_cmd::run_analyze(Path::new(&out_dir), seed),
        Command::E2eHarness { out } => e2e_harness::run_e2e_harness(Path::new(&out)),
        Command::DiffCkpt { a, b } => e2e_harness::run_diff_ckpt(Path::new(&a), Path::new(&b)),
        Command::MerkleProve { bundle, out } => {
            merkle_cmd::run_merkle_prove(Path::new(&bundle), Path::new(&out))
        }
        Command::CompareBundles { a, b } => {
            merkle_cmd::run_compare_bundles(Path::new(&a), Path::new(&b))
        }
        Command::TelemetryExport { out_dir, seed } => {
            telemetry_export::run_telemetry_export(Path::new(&out_dir), seed)
        }
        Command::AdversarialSuite { out, seed } => {
            adversarial_suite_cmd::run_adversarial_suite(Path::new(&out), seed)
        }
        Command::RepairParity {
            width,
            height,
            wrap,
        } => parity_repair_cmd::run_repair_parity(width, height, wrap),
        Command::ProvenanceAudit { out, seed } => {
            provenance_cmd::run_provenance_and_audit(Path::new(&out), seed)
        }
    };

    if let Err(e) = res {
        eprintln!("error: {}", e);
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
