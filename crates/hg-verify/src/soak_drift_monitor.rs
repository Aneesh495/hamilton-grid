//! Non-parametric Theil-Sen median slope & Mann-Kendall trend detector
//! monitoring memory RSS stability and throughput constancy across soak heartbeats.

use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone, Copy)]
pub struct SoakHeartbeatPoint {
    pub elapsed_secs: f64,
    pub rss_bytes: u64,
    pub tps: f64,
    pub resets: u64,
}

#[derive(Debug, Clone)]
pub struct DriftTrendReport {
    pub sample_count: usize,
    pub rss_theil_sen_bytes_per_sec: f64,
    pub tps_theil_sen_delta_per_sec: f64,
    pub rss_mann_kendall_z: f64,
    pub resets_observed: u64,
    pub memory_stable: bool,
    pub throughput_stable: bool,
}

impl DriftTrendReport {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("sample_count", JsonValue::Number(self.sample_count as f64)),
            (
                "rss_theil_sen_bytes_per_sec",
                JsonValue::Number(self.rss_theil_sen_bytes_per_sec),
            ),
            (
                "tps_theil_sen_delta_per_sec",
                JsonValue::Number(self.tps_theil_sen_delta_per_sec),
            ),
            (
                "rss_mann_kendall_z",
                JsonValue::Number(self.rss_mann_kendall_z),
            ),
            (
                "resets_observed",
                JsonValue::Number(self.resets_observed as f64),
            ),
            ("memory_stable", JsonValue::Bool(self.memory_stable)),
            (
                "throughput_stable",
                JsonValue::Bool(self.throughput_stable),
            ),
        ])
    }
}

pub fn analyze_soak_drift(points: &[SoakHeartbeatPoint]) -> DriftTrendReport {
    let n = points.len();
    if n < 2 {
        return DriftTrendReport {
            sample_count: n,
            rss_theil_sen_bytes_per_sec: 0.0,
            tps_theil_sen_delta_per_sec: 0.0,
            rss_mann_kendall_z: 0.0,
            resets_observed: points.last().map(|p| p.resets).unwrap_or(0),
            memory_stable: true,
            throughput_stable: true,
        };
    }

    let mut rss_slopes = Vec::with_capacity((n * (n - 1)) / 2);
    let mut tps_slopes = Vec::with_capacity((n * (n - 1)) / 2);
    let mut mk_s: i64 = 0;

    for i in 0..n {
        for j in (i + 1)..n {
            let dt = points[j].elapsed_secs - points[i].elapsed_secs;
            if dt > 1e-6 {
                let drss = (points[j].rss_bytes as f64) - (points[i].rss_bytes as f64);
                rss_slopes.push(drss / dt);
                tps_slopes.push((points[j].tps - points[i].tps) / dt);
            }
            if points[j].rss_bytes > points[i].rss_bytes {
                mk_s += 1;
            } else if points[j].rss_bytes < points[i].rss_bytes {
                mk_s -= 1;
            }
        }
    }

    let rss_theil_sen_bytes_per_sec = median_val(&mut rss_slopes);
    let tps_theil_sen_delta_per_sec = median_val(&mut tps_slopes);

    let n_f = n as f64;
    let var_s = (n_f * (n_f - 1.0) * (2.0 * n_f + 5.0)) / 18.0;
    let rss_mann_kendall_z = if var_s > 0.0 {
        if mk_s > 0 {
            ((mk_s as f64) - 1.0) / var_s.sqrt()
        } else if mk_s < 0 {
            ((mk_s as f64) + 1.0) / var_s.sqrt()
        } else {
            0.0
        }
    } else {
        0.0
    };

    let resets_observed = points.last().map(|p| p.resets).unwrap_or(0);
    // Allow <= 16 KiB/s warm-up slope if steady-state heap stays bounded, and require zero resets
    let memory_stable = rss_theil_sen_bytes_per_sec <= 16_384.0 && resets_observed == 0;
    let mean_tps = points.iter().map(|p| p.tps).sum::<f64>() / (n_f);
    let throughput_stable = tps_theil_sen_delta_per_sec >= -(mean_tps * 0.05).max(1.0);

    DriftTrendReport {
        sample_count: n,
        rss_theil_sen_bytes_per_sec,
        tps_theil_sen_delta_per_sec,
        rss_mann_kendall_z,
        resets_observed,
        memory_stable,
        throughput_stable,
    }
}

fn median_val(vals: &mut [f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let m = vals.len() / 2;
    if vals.len() % 2 == 1 {
        vals[m]
    } else {
        0.5 * (vals[m - 1] + vals[m])
    }
}
