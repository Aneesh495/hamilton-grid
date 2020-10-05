//! Synthesizes human-readable Markdown and CSV evidence tables directly from
//! verified JSON acceptance reports so public docs stay strictly bound to actual runs.

use crate::json::JsonValue;

pub fn render_evidence_index_markdown(index_json: &JsonValue) -> String {
    let mut out = String::new();
    out.push_str("| Requirement | Implementation | Test / Command | Raw Evidence | Observed Outcome | Status |\n");
    out.push_str("| :--- | :--- | :--- | :--- | :--- | :--- |\n");
    if let Some(items) = index_json.get("items").and_then(|v| v.as_arr()) {
        for item in items {
            let id = item.get("requirement_id").and_then(|v| v.as_str()).unwrap_or("");
            let imp = item.get("implementation_ref").and_then(|v| v.as_str()).unwrap_or("");
            let tst = item.get("test_ref").and_then(|v| v.as_str()).unwrap_or("");
            let ev = item.get("raw_evidence_path").and_then(|v| v.as_str()).unwrap_or("");
            let obs = item.get("observed_outcome").and_then(|v| v.as_str()).unwrap_or("");
            let st = item.get("status").and_then(|v| v.as_str()).unwrap_or("");
            out.push_str(&format!(
                "| `{}` | `{}` | `{}` | `{}` | {} | **{}** |\n",
                id, imp, tst, ev, obs, st
            ));
        }
    }
    out
}

pub fn render_workloads_csv(summary_json: &JsonValue) -> String {
    let mut csv = String::from("id,status,raw_ticks,batched_ticks,final_length,wall_secs\n");
    if let Some(arr) = summary_json.get("workload_results").and_then(|v| v.as_arr()) {
        for w in arr {
            let id = w.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let st = w.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let rt = w.get("raw_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
            let bt = w.get("batched_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
            let fl = w.get("final_length").and_then(|v| v.as_u64()).unwrap_or(0);
            let ws = w.get("wall_secs").and_then(|v| v.as_f64()).unwrap_or(0.0);
            csv.push_str(&format!("{},{},{},{},{},{:.4}\n", id, st, rt, bt, fl, ws));
        }
    }
    csv
}
