//! Exports CSV and SVG benchmark charts from measured occupancy buckets,
//! strategy comparisons, and property audit results.

use hg_cycle::{evaluate_competitive_strategies, StrategyScorecard};
use hg_replay::{json_obj, write_atomic_bytes, JsonValue};
use hg_verify::run_property_audit;
use std::path::Path;

pub fn run_profile_charts(
    bench_json: &JsonValue,
    out_dir: &Path,
    seed: u64,
) -> Result<JsonValue, String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("mkdir {}: {}", out_dir.display(), e))?;

    // 1. Export occupancy throughput CSV + SVG bar chart
    let mut csv = String::from("bucket,min_occ_pct,max_occ_pct,raw_ticks,wall_ns,raw_tps\n");
    let mut bars: Vec<(String, f64)> = Vec::new();
    if let Some(arr) = bench_json
        .get("occupancy_buckets_1000x1000")
        .and_then(|v| v.as_arr())
    {
        for row in arr {
            let label = row.get("label").and_then(|v| v.as_str()).unwrap_or("");
            let min_p = row.get("min_occ_pct").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let max_p = row.get("max_occ_pct").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let ticks = row.get("raw_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
            let ns = row.get("wall_ns").and_then(|v| v.as_u64()).unwrap_or(0);
            let tps = row.get("raw_tps").and_then(|v| v.as_f64()).unwrap_or(0.0);
            csv.push_str(&format!("{},{},{},{},{},{:.2}\n", label, min_p, max_p, ticks, ns, tps));
            bars.push((label.to_string(), tps / 1e6));
        }
    }
    write_atomic_bytes(&out_dir.join("occupancy_throughput.csv"), csv.as_bytes())?;
    let svg = render_bar_chart_svg(
        "1000x1000 Raw Throughput vs Occupancy (M ticks/sec)",
        &bars,
        "#38bdf8",
    );
    write_atomic_bytes(&out_dir.join("occupancy_throughput.svg"), svg.as_bytes())?;

    // 2. Run 16x16 competitive strategy comparison & property audit
    let cards: Vec<StrategyScorecard> = evaluate_competitive_strategies(16, 16, seed, 20_000);
    let mut sc_csv = String::from("strategy,width,height,ticks,final_len,foods_eaten,victory\n");
    let mut sc_json = Vec::new();
    for c in &cards {
        sc_csv.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            c.strategy_name, c.width, c.height, c.ticks, c.final_len, c.foods_eaten, c.victory
        ));
        sc_json.push(json_obj(vec![
            ("strategy", JsonValue::String(c.strategy_name.clone())),
            ("ticks", JsonValue::Number(c.ticks as f64)),
            ("final_len", JsonValue::Number(c.final_len as f64)),
            ("foods_eaten", JsonValue::Number(c.foods_eaten as f64)),
            ("victory", JsonValue::Bool(c.victory)),
        ]));
    }
    write_atomic_bytes(&out_dir.join("strategy_scorecard_16x16.csv"), sc_csv.as_bytes())?;

    let prop = run_property_audit(seed);
    let summary = json_obj(vec![
        ("strategy_scorecard_16x16", JsonValue::Array(sc_json)),
        ("property_audit", prop.to_json()),
    ]);
    write_atomic_bytes(
        &out_dir.join("profile_summary.json"),
        summary.to_pretty_string().as_bytes(),
    )?;
    Ok(summary)
}

fn render_bar_chart_svg(title: &str, bars: &[(String, f64)], bar_color: &str) -> String {
    let width = 680usize;
    let height = 320usize;
    let max_v = bars
        .iter()
        .map(|(_, v)| *v)
        .fold(1.0f64, |a, b| a.max(b));
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n",
        width, height, width, height
    );
    s.push_str(&format!(
        "  <rect width=\"{}\" height=\"{}\" fill=\"#0b1220\"/>\n",
        width, height
    ));
    s.push_str(&format!(
        "  <text x=\"24\" y=\"28\" fill=\"#f8fafc\" font-family=\"sans-serif\" font-size=\"15\" font-weight=\"bold\">{}</text>\n",
        title
    ));

    let count = bars.len().max(1);
    let plot_w = width - 80;
    let slot_w = plot_w / count;
    let bar_w = (slot_w * 65) / 100;
    let base_y = 265.0;
    let max_h = 200.0;

    for (i, (label, val)) in bars.iter().enumerate() {
        let bh = (val / max_v) * max_h;
        let bx = 48 + i * slot_w + (slot_w - bar_w) / 2;
        let by = base_y - bh;
        s.push_str(&format!(
            "  <rect x=\"{}\" y=\"{:.1}\" width=\"{}\" height=\"{:.1}\" rx=\"4\" fill=\"{}\"/>\n",
            bx, by, bar_w, bh, bar_color
        ));
        s.push_str(&format!(
            "  <text x=\"{}\" y=\"{:.1}\" fill=\"#e2e8f0\" font-family=\"monospace\" font-size=\"11\" text-anchor=\"middle\">{:.1}M</text>\n",
            bx + bar_w / 2,
            by - 6.0,
            val
        ));
        s.push_str(&format!(
            "  <text x=\"{}\" y=\"286\" fill=\"#94a3b8\" font-family=\"monospace\" font-size=\"10\" text-anchor=\"middle\">{}</text>\n",
            bx + bar_w / 2,
            label
        ));
    }
    s.push_str("</svg>\n");
    s
}
