//! Zero-dependency CLI argument parser and command dispatcher for Hamilton Grid.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub enum Command {
    Doctor,
    CycleTest {
        out: String,
    },
    FullFill {
        width: u32,
        height: u32,
        seed: u64,
        out_dir: String,
        pattern: String,
    },
    CanonicalCheck {
        width: u32,
        height: u32,
        seed: u64,
        max_ticks: u64,
        out: String,
    },
    CanonicalIndexBench {
        width: u32,
        height: u32,
        queries: u32,
        seed: u64,
        out: String,
    },
    CanonicalWindowCheck {
        width: u32,
        height: u32,
        ticks: u64,
        seed: u64,
        out: String,
    },
    CanonicalFullFill {
        width: u32,
        height: u32,
        seed: u64,
        out: String,
    },
    CanonicalRawCampaign {
        width: u32,
        height: u32,
        seed: u64,
        ticks: u64,
        out: String,
    },
    CanonicalGrowthWindows {
        width: u32,
        height: u32,
        seed: u64,
        ticks: u64,
        out: String,
    },
    Bench {
        out: String,
        seed: u64,
    },
    Soak {
        duration_secs: u64,
        out_dir: String,
        seed: u64,
    },
    SoakAudit { dir:String, out:String },
    Acceptance {
        out_dir: String,
        soak_secs: u64,
    },
    Verify {
        bundle: String,
        out: String,
    },
    NegControls {
        bundle: String,
        out: String,
    },
    Serve {
        host: String,
        port: u16,
        web_dir: String,
        evidence_dir: String,
    },
    GoldenVectors {
        out: String,
    },
    Inspect {
        path: String,
    },
    Campaign {
        out: String,
        seeds: usize,
    },
    DocsSync {
        bundle: String,
    },
    ArchiveBundle {
        bundle: String,
        out_tar: String,
    },
    Analyze {
        out_dir: String,
        seed: u64,
    },
    E2eHarness {
        out: String,
    },
    DiffCkpt {
        a: String,
        b: String,
    },
    MerkleProve {
        bundle: String,
        out: String,
    },
    CompareBundles {
        a: String,
        b: String,
    },
    TelemetryExport {
        out_dir: String,
        seed: u64,
    },
    AdversarialSuite {
        out: String,
        seed: u64,
    },
    RepairParity {
        width: u32,
        height: u32,
        wrap: bool,
    },
    ProvenanceAudit {
        out: String,
        seed: u64,
    },
    Help,
}

pub fn parse_args(args: &[String]) -> Result<Command, String> {
    if args.len() <= 1 {
        return Ok(Command::Help);
    }
    let sub = args[1].as_str();
    if sub == "--help" || sub == "-h" || sub == "help" {
        return Ok(Command::Help);
    }

    let mut kv: BTreeMap<String, String> = BTreeMap::new();
    let mut i = 2usize;
    while i < args.len() {
        let arg = &args[i];
        if !arg.starts_with("--") {
            return Err(format!("unexpected positional argument: {}", arg));
        }
        let key = arg.trim_start_matches("--").to_string();
        if i + 1 >= args.len() {
            return Err(format!("missing value for flag --{}", key));
        }
        kv.insert(key, args[i + 1].clone());
        i += 2;
    }

    match sub {
        "doctor" => Ok(Command::Doctor),
        "cycle-test" => Ok(Command::CycleTest {
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/cycle_test_report.json".to_string()),
        }),
        "full-fill" => Ok(Command::FullFill {
            width: parse_u32(&kv, "width", 1000)?,
            height: parse_u32(&kv, "height", 1000)?,
            seed: parse_u64(&kv, "seed", 20261213)?,
            out_dir: kv
                .get("out-dir")
                .cloned()
                .unwrap_or_else(|| "evidence/full_fill".to_string()),
            pattern: kv
                .get("pattern")
                .cloned()
                .unwrap_or_else(|| "comb_horizontal".to_string()),
        }),
        "canonical-check" => Ok(Command::CanonicalCheck {
            width: parse_u32(&kv, "width", 8)?,
            height: parse_u32(&kv, "height", 8)?,
            seed: parse_u64(&kv, "seed", 20261213)?,
            max_ticks: parse_u64(&kv, "max-ticks", 2_000_000)?,
            out: kv.get("out").cloned().unwrap_or_else(|| "evidence/canonical_check.json".to_string()),
        }),
        "canonical-index-bench" => Ok(Command::CanonicalIndexBench {
            width: parse_u32(&kv, "width", 1000)?,
            height: parse_u32(&kv, "height", 1000)?,
            queries: parse_u32(&kv, "queries", 32)?,
            seed: parse_u64(&kv, "seed", 20261213)?,
            out: kv.get("out").cloned().unwrap_or_else(|| "evidence/canonical_index_bench.json".to_string()),
        }),
        "canonical-window-check" => Ok(Command::CanonicalWindowCheck {
            width: parse_u32(&kv, "width", 1000)?,
            height: parse_u32(&kv, "height", 1000)?,
            ticks: parse_u64(&kv, "ticks", 50_000)?,
            seed: parse_u64(&kv, "seed", 20261213)?,
            out: kv.get("out").cloned().unwrap_or_else(|| "evidence/canonical_window_check.json".to_string()),
        }),
        "canonical-full-fill" => Ok(Command::CanonicalFullFill {
            width: parse_u32(&kv, "width", 1000)?,
            height: parse_u32(&kv, "height", 1000)?,
            seed: parse_u64(&kv, "seed", 71)?,
            out: kv.get("out").cloned().unwrap_or_else(|| "evidence/canonical_full_fill.json".to_string()),
        }),
        "canonical-raw-campaign" => Ok(Command::CanonicalRawCampaign {
            width: parse_u32(&kv, "width", 1000)?,
            height: parse_u32(&kv, "height", 1000)?,
            seed: parse_u64(&kv, "seed", 71)?,
            ticks: parse_u64(&kv, "ticks", 100_000_000)?,
            out: kv.get("out").cloned().unwrap_or_else(|| "evidence/canonical_raw_campaign.json".to_string()),
        }),
        "canonical-growth-windows" => Ok(Command::CanonicalGrowthWindows {
            width: parse_u32(&kv, "width", 1000)?,
            height: parse_u32(&kv, "height", 1000)?,
            seed: parse_u64(&kv, "seed", 71)?,
            ticks: parse_u64(&kv, "ticks", 10_000_000)?,
            out: kv.get("out").cloned().unwrap_or_else(|| "evidence/canonical_growth_windows.json".to_string()),
        }),
        "bench" => Ok(Command::Bench {
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/bench_report.json".to_string()),
            seed: parse_u64(&kv, "seed", 20261213)?,
        }),
        "soak" => Ok(Command::Soak {
            duration_secs: parse_u64(&kv, "duration-secs", 120)?,
            out_dir: kv
                .get("out-dir")
                .cloned()
                .unwrap_or_else(|| "evidence/soak_pilot".to_string()),
            seed: parse_u64(&kv, "seed", 20261213)?,
        }),
        "soak-audit" => {
            let dir=kv.get("dir").cloned().unwrap_or_else(||"evidence/soak_pilot".to_string());
            let out=kv.get("out").cloned().unwrap_or_else(||format!("{dir}/soak_audit.json"));
            Ok(Command::SoakAudit{dir,out})
        }
        "acceptance" => Ok(Command::Acceptance {
            out_dir: kv
                .get("out-dir")
                .cloned()
                .unwrap_or_else(|| "evidence/acceptance_bundle".to_string()),
            soak_secs: parse_u64(&kv, "soak-secs", 60)?,
        }),
        "verify" => Ok(Command::Verify {
            bundle: kv
                .get("bundle")
                .cloned()
                .unwrap_or_else(|| "evidence/acceptance_bundle".to_string()),
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/verification_report.json".to_string()),
        }),
        "neg-controls" => Ok(Command::NegControls {
            bundle: kv
                .get("bundle")
                .cloned()
                .unwrap_or_else(|| "evidence/acceptance_bundle".to_string()),
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/neg_controls_report.json".to_string()),
        }),
        "serve" => Ok(Command::Serve {
            host: kv
                .get("host")
                .cloned()
                .unwrap_or_else(|| "127.0.0.1".to_string()),
            port: parse_port(&kv)?,
            web_dir: kv
                .get("web-dir")
                .cloned()
                .unwrap_or_else(|| "web".to_string()),
            evidence_dir: kv
                .get("evidence-dir")
                .cloned()
                .unwrap_or_else(|| "evidence".to_string()),
        }),
        "golden-vectors" => Ok(Command::GoldenVectors {
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/golden_vectors.json".to_string()),
        }),
        "inspect" => Ok(Command::Inspect {
            path: kv
                .get("file")
                .cloned()
                .ok_or_else(|| "inspect requires --file PATH".to_string())?,
        }),
        "campaign" => Ok(Command::Campaign {
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/campaign_report.json".to_string()),
            seeds: parse_u32(&kv, "seeds", 6)? as usize,
        }),
        "docs-sync" => Ok(Command::DocsSync {
            bundle: kv
                .get("bundle")
                .cloned()
                .unwrap_or_else(|| "evidence/acceptance_bundle".to_string()),
        }),
        "archive-bundle" => Ok(Command::ArchiveBundle {
            bundle: kv
                .get("bundle")
                .cloned()
                .unwrap_or_else(|| "evidence/acceptance_bundle".to_string()),
            out_tar: kv
                .get("out-tar")
                .cloned()
                .unwrap_or_else(|| "evidence/acceptance_bundle.tar".to_string()),
        }),
        "analyze" => Ok(Command::Analyze {
            out_dir: kv
                .get("out-dir")
                .cloned()
                .unwrap_or_else(|| "evidence/analysis".to_string()),
            seed: parse_u64(&kv, "seed", 20261213)?,
        }),
        "e2e-harness" => Ok(Command::E2eHarness {
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/e2e_harness.json".to_string()),
        }),
        "diff-ckpt" => Ok(Command::DiffCkpt {
            a: kv
                .get("a")
                .cloned()
                .ok_or_else(|| "diff-ckpt requires --a PATH".to_string())?,
            b: kv
                .get("b")
                .cloned()
                .ok_or_else(|| "diff-ckpt requires --b PATH".to_string())?,
        }),
        "merkle-prove" => Ok(Command::MerkleProve {
            bundle: kv
                .get("bundle")
                .cloned()
                .unwrap_or_else(|| "evidence/acceptance_bundle".to_string()),
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/merkle_proofs.json".to_string()),
        }),
        "compare-bundles" => Ok(Command::CompareBundles {
            a: kv
                .get("a")
                .cloned()
                .ok_or_else(|| "compare-bundles requires --a DIR".to_string())?,
            b: kv
                .get("b")
                .cloned()
                .ok_or_else(|| "compare-bundles requires --b DIR".to_string())?,
        }),
        "telemetry-export" => Ok(Command::TelemetryExport {
            out_dir: kv
                .get("out-dir")
                .cloned()
                .unwrap_or_else(|| "evidence/telemetry".to_string()),
            seed: parse_u64(&kv, "seed", 20261213)?,
        }),
        "adversarial-suite" => Ok(Command::AdversarialSuite {
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/adversarial_suite.json".to_string()),
            seed: parse_u64(&kv, "seed", 20261213)?,
        }),
        "repair-parity" => Ok(Command::RepairParity {
            width: parse_u32(&kv, "width", 15)?,
            height: parse_u32(&kv, "height", 15)?,
            wrap: kv.get("wrap").map(|v| v == "true" || v == "1").unwrap_or(false),
        }),
        "provenance-audit" => Ok(Command::ProvenanceAudit {
            out: kv
                .get("out")
                .cloned()
                .unwrap_or_else(|| "evidence/provenance_audit.json".to_string()),
            seed: parse_u64(&kv, "seed", 20261213)?,
        }),
        other => Err(format!("unknown subcommand: {}", other)),
    }
}

fn parse_port(kv: &BTreeMap<String, String>) -> Result<u16, String> {
    let port = parse_u32(kv, "port", 8787)?;
    u16::try_from(port).map_err(|_| format!("invalid --port {port}: port must be between 0 and 65535"))
}

fn parse_u32(kv: &BTreeMap<String, String>, key: &str, default: u32) -> Result<u32, String> {
    match kv.get(key) {
        Some(v) => v
            .parse::<u32>()
            .map_err(|e| format!("invalid --{} {}: {}", key, v, e)),
        None => Ok(default),
    }
}

fn parse_u64(kv: &BTreeMap<String, String>, key: &str, default: u64) -> Result<u64, String> {
    match kv.get(key) {
        Some(v) => v
            .parse::<u64>()
            .map_err(|e| format!("invalid --{} {}: {}", key, v, e)),
        None => Ok(default),
    }
}

pub fn print_help() {
    println!(
        "hamilton-grid {} ({})
Usage:
  hamilton-grid doctor
  hamilton-grid cycle-test [--out PATH]
  hamilton-grid full-fill [--width N] [--height N] [--seed S] [--pattern P] [--out-dir DIR]
  hamilton-grid canonical-check [--width N] [--height N] [--seed S] [--max-ticks N] [--out FILE]
  hamilton-grid canonical-index-bench [--width N] [--height N] [--queries N] [--seed S] [--out FILE]
  hamilton-grid canonical-window-check [--width N] [--height N] [--ticks N] [--seed S] [--out FILE]
  hamilton-grid canonical-full-fill [--width N] [--height N] [--seed S] [--out FILE]
  hamilton-grid canonical-raw-campaign [--width N] [--height N] [--seed S] [--ticks N] [--out FILE]
  hamilton-grid canonical-growth-windows [--width N] [--height N] [--seed S] [--ticks N] [--out FILE]
  hamilton-grid bench [--out PATH] [--seed S]
  hamilton-grid soak [--duration-secs N] [--seed S] [--out-dir DIR]
  hamilton-grid soak-audit [--dir DIR] [--out FILE]
  hamilton-grid acceptance [--out-dir DIR] [--soak-secs N]
  hamilton-grid verify [--bundle DIR] [--out PATH]
  hamilton-grid neg-controls [--bundle DIR] [--out PATH]
  hamilton-grid serve [--host ADDR] [--port P] [--web-dir DIR] [--evidence-dir DIR]
  hamilton-grid golden-vectors [--out PATH]
  hamilton-grid inspect --file PATH
  hamilton-grid campaign [--out PATH] [--seeds N]
  hamilton-grid docs-sync [--bundle DIR]
  hamilton-grid archive-bundle [--bundle DIR] [--out-tar PATH]
  hamilton-grid analyze [--out-dir DIR] [--seed S]
  hamilton-grid e2e-harness [--out PATH]
  hamilton-grid diff-ckpt --a PATH --b PATH
  hamilton-grid merkle-prove [--bundle DIR] [--out PATH]
  hamilton-grid compare-bundles --a DIR --b DIR
  hamilton-grid telemetry-export [--out-dir DIR] [--seed S]
  hamilton-grid adversarial-suite [--out PATH] [--seed S]
  hamilton-grid repair-parity [--width N] [--height M] [--wrap]
  hamilton-grid provenance-audit [--out PATH] [--seed S]",
        env!("CARGO_PKG_VERSION"),
        hg_core::SIM_SPEC_TAG
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        parse_args(&owned)
    }

    #[test]
    fn serve_rejects_ports_above_65535_instead_of_wrapping() {
        for bad in ["65536", "70000", "4294967295"] {
            let err = parse(&["hamilton-grid", "serve", "--port", bad]).unwrap_err();
            assert!(err.contains("port must be between 0 and 65535"), "{bad}: {err}");
        }
    }

    #[test]
    fn serve_keeps_valid_ports() {
        for (text, want) in [("0", 0u16), ("8787", 8787), ("65535", 65535)] {
            match parse(&["hamilton-grid", "serve", "--port", text]).unwrap() {
                Command::Serve { port, .. } => assert_eq!(port, want),
                other => panic!("unexpected command {other:?}"),
            }
        }
        match parse(&["hamilton-grid", "serve"]).unwrap() {
            Command::Serve { port, .. } => assert_eq!(port, 8787),
            other => panic!("unexpected command {other:?}"),
        }
    }
}
