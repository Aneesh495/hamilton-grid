//! Pure-Rust HTTP/1.1 + RFC 6455 WebSocket server bridging the native 1000x1000
//! Rust simulation engine, full-fill dense tail replay, and certificate inspector
//! to the browser WebGL2 UI.

use hg_analysis::{build_default_topology_catalog, catalog_to_json, profile_simulation_heatmap};
use hg_core::{DenseSim, Dir, GridPos, SimConfig};
use hg_cycle::{
    analyze_graph_topology, choose_certified_shortcut_dir, verify_cycle_certificate, CyclePattern,
    CycleTable, ShortcutConfig,
};
use hg_replay::{base64_encode, json_obj, CheckpointData, DeltaTraceSegment, JsonValue};
use hg_web_bridge::{
    dispatch_bridge_command, evaluate_session_slo, handle_arena_probe, handle_topology_lab_query,
    render_openmetrics_text, BridgeCommand, StreamSession,
};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct LiveSession {
    pub sim: DenseSim,
    pub cycle: CycleTable,
    pub shortcut_cfg: ShortcutConfig,
    pub dense_tail_replay: Option<(CheckpointData, Vec<Dir>)>,
    pub bridge_session: StreamSession,
}

impl LiveSession {
    pub fn new(evidence_dir: &Path) -> Self {
        let cycle = CycleTable::build(1000, 1000, false, CyclePattern::CombHorizontal)
            .expect("1000x1000 cycle build");
        let (ib, id) = cycle.aligned_initial_body(3);
        let cfg = SimConfig::standard_board(1000, 1000, 20261213);
        let sim = DenseSim::with_initial_body(cfg, &ib, id, true).expect("1000x1000 sim init");
        let bridge_session = StreamSession::new("live_1000x1000", sim.clone(), cycle.clone());

        let dense_tail_replay = load_dense_tail_replay(evidence_dir);
        Self {
            sim,
            cycle,
            shortcut_cfg: ShortcutConfig::default(),
            dense_tail_replay,
            bridge_session,
        }
    }

    pub fn step_many(&mut self, steps: u64, ai_enabled: bool, manual_dir: Option<Dir>) {
        for _ in 0..steps {
            if self.sim.terminal.is_some() {
                break;
            }
            let d = if let Some(md) = manual_dir {
                md
            } else if ai_enabled {
                choose_certified_shortcut_dir(&self.sim, &self.cycle, &self.shortcut_cfg).dir
            } else {
                self.sim.current_dir
            };
            self.sim.step_with_cycle_ranks(d, Some(&self.cycle.rank));
        }
    }

    pub fn viewport_slice_json(&self, x0: u32, y0: u32, vw: u32, vh: u32) -> JsonValue {
        let w = self.sim.config.width;
        let h = self.sim.config.height;
        let x_end = (x0 + vw).min(w);
        let y_end = (y0 + vh).min(h);
        let mut cells = Vec::new();
        for y in y0..y_end {
            for x in x0..x_end {
                let idx = y * w + x;
                let k = self.sim.occ.kinds[idx as usize];
                let heat = if !self.sim.occ.heatmap.is_empty() {
                    self.sim.occ.heatmap[idx as usize]
                } else {
                    0
                };
                if k != 0 || heat > 0 {
                    cells.push(JsonValue::Array(vec![
                        JsonValue::Number(x as f64),
                        JsonValue::Number(y as f64),
                        JsonValue::Number(k as f64),
                        JsonValue::Number(heat as f64),
                    ]));
                }
            }
        }
        let head = self
            .sim
            .body
            .head()
            .map(|c| GridPos::from_index(c, w))
            .unwrap_or(GridPos::new(0, 0));
        let food = self
            .sim
            .food_cell
            .map(|c| GridPos::from_index(c, w))
            .map(|g| JsonValue::Array(vec![JsonValue::Number(g.x as f64), JsonValue::Number(g.y as f64)]))
            .unwrap_or(JsonValue::Null);

        json_obj(vec![
            ("tick", JsonValue::Number(self.sim.tick as f64)),
            ("length", JsonValue::Number(self.sim.body.len() as f64)),
            ("foods_eaten", JsonValue::Number(self.sim.foods_eaten as f64)),
            ("width", JsonValue::Number(w as f64)),
            ("height", JsonValue::Number(h as f64)),
            (
                "head",
                JsonValue::Array(vec![
                    JsonValue::Number(head.x as f64),
                    JsonValue::Number(head.y as f64),
                ]),
            ),
            ("food", food),
            (
                "terminal",
                match self.sim.terminal {
                    Some(t) => JsonValue::String(t.as_str().to_string()),
                    None => JsonValue::Null,
                },
            ),
            ("cells", JsonValue::Array(cells)),
        ])
    }
}

fn load_dense_tail_replay(evidence_dir: &Path) -> Option<(CheckpointData, Vec<Dir>)> {
    let candidates = [
        evidence_dir.join("acceptance_bundle"),
        evidence_dir.join("full_fill"),
    ];
    for base in candidates {
        let ckpt_p = base.join("dense_tail_start.hgckpt");
        let delt_p = base.join("dense_tail_actions.hgdelt");
        if ckpt_p.is_file() && delt_p.is_file() {
            if let (Ok(cb), Ok(db)) = (fs::read(ckpt_p), fs::read(delt_p)) {
                if let (Ok(ckpt), Ok(delt)) = (
                    CheckpointData::decode_bytes(&cb),
                    DeltaTraceSegment::decode_bytes(&db),
                ) {
                    let dirs: Vec<Dir> = delt.actions.iter().collect();
                    return Some((ckpt, dirs));
                }
            }
        }
    }
    None
}

pub fn run_server(
    host: &str,
    port: u16,
    web_dir: &Path,
    evidence_dir: &Path,
) -> Result<(), String> {
    let addr = format!("{}:{}", host, port);
    let listener =
        TcpListener::bind(&addr).map_err(|e| format!("failed binding {}: {}", addr, e))?;
    println!("Hamilton Grid server listening on http://{}", addr);
    let session = Arc::new(Mutex::new(LiveSession::new(evidence_dir)));
    let web_root = web_dir.to_path_buf();
    let ev_root = evidence_dir.to_path_buf();

    for stream in listener.incoming() {
        match stream {
            Ok(st) => {
                let sess = Arc::clone(&session);
                let wr = web_root.clone();
                let er = ev_root.clone();
                std::thread::spawn(move || {
                    let _ = handle_client(st, &sess, &wr, &er);
                });
            }
            Err(e) => eprintln!("accept error: {}", e),
        }
    }
    Ok(())
}

fn handle_client(
    mut stream: TcpStream,
    session: &Arc<Mutex<LiveSession>>,
    web_root: &Path,
    evidence_root: &Path,
) -> Result<(), String> {
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).map_err(|e| e.to_string())? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = request_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return Ok(());
    }
    let method = parts[0];
    let full_target = parts[1];

    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    if headers
        .get("upgrade")
        .map(|v| v.eq_ignore_ascii_case("websocket"))
        .unwrap_or(false)
    {
        if let Some(ws_key) = headers.get("sec-websocket-key") {
            let accept = compute_ws_accept(ws_key);
            let resp = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                accept
            );
            stream.write_all(resp.as_bytes()).map_err(|e| e.to_string())?;
            return handle_websocket(stream, session);
        }
    }

    let (path_only, query) = match full_target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (full_target, ""),
    };

    if method == "GET" && path_only == "/metrics" {
        let guard = session.lock().map_err(|_| "lock poisoned")?;
        let om = render_openmetrics_text(&guard.bridge_session);
        return write_http_response(&mut stream, 200, "text/plain; version=0.0.4", om.as_bytes());
    }
    if method == "GET" && path_only.starts_with("/api/") {
        return handle_api_get(&mut stream, path_only, query, session, evidence_root);
    }
    if method == "POST" && path_only.starts_with("/api/") {
        let content_len = headers
            .get("content-length")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0)
            .min(1_048_576);
        let mut body = vec![0u8; content_len];
        if content_len > 0 {
            reader.read_exact(&mut body).map_err(|e| e.to_string())?;
        }
        return handle_api_post(&mut stream, path_only, &body, session);
    }

    serve_static_file(&mut stream, path_only, web_root, evidence_root)
}

fn handle_api_get(
    stream: &mut TcpStream,
    path: &str,
    query: &str,
    session: &Arc<Mutex<LiveSession>>,
    evidence_root: &Path,
) -> Result<(), String> {
    let qmap = parse_query(query);
    match path {
        "/api/health" => {
            let body = json_obj(vec![
                ("ok", JsonValue::Bool(true)),
                ("spec", JsonValue::String(hg_core::SIM_SPEC_TAG.to_string())),
            ])
            .to_compact_string();
            write_http_response(stream, 200, "application/json", body.as_bytes())
        }
        "/api/status" => {
            let guard = session.lock().map_err(|_| "lock poisoned")?;
            let val = json_obj(vec![
                ("ok", JsonValue::Bool(true)),
                ("tick", JsonValue::Number(guard.sim.tick as f64)),
                ("length", JsonValue::Number(guard.sim.body.len() as f64)),
                ("width", JsonValue::Number(guard.sim.config.width as f64)),
                ("height", JsonValue::Number(guard.sim.config.height as f64)),
            ]);
            write_http_response(stream, 200, "application/json", val.to_compact_string().as_bytes())
        }
        "/api/state" => {
            let x0 = qmap.get("x").and_then(|v| v.parse().ok()).unwrap_or(0);
            let y0 = qmap.get("y").and_then(|v| v.parse().ok()).unwrap_or(0);
            let vw = qmap.get("w").and_then(|v| v.parse().ok()).unwrap_or(120);
            let vh = qmap.get("h").and_then(|v| v.parse().ok()).unwrap_or(80);
            let guard = session.lock().map_err(|_| "lock poisoned")?;
            let json = guard.viewport_slice_json(x0, y0, vw, vh).to_compact_string();
            write_http_response(stream, 200, "application/json", json.as_bytes())
        }
        "/api/certificate" => {
            let w = qmap.get("w").and_then(|v| v.parse().ok()).unwrap_or(1000);
            let h = qmap.get("h").and_then(|v| v.parse().ok()).unwrap_or(1000);
            let wrap = qmap.get("wrap").map(|v| v == "true" || v == "1").unwrap_or(false);
            let pat = qmap
                .get("pattern")
                .and_then(|p| CyclePattern::from_str(p))
                .unwrap_or(CyclePattern::CombHorizontal);

            let topo = analyze_graph_topology(w, h, wrap, &vec![false; (w * h) as usize], None);
            let cert_json = match CycleTable::build(w, h, wrap, pat) {
                Ok(t) => {
                    let c = verify_cycle_certificate(&t);
                    json_obj(vec![
                        ("has_cycle", JsonValue::Bool(c.valid)),
                        ("bijective", JsonValue::Bool(c.is_bijective)),
                        ("adjacent", JsonValue::Bool(c.is_adjacent)),
                        ("closure_adjacent", JsonValue::Bool(c.closure_adjacent)),
                        ("digest_hex", JsonValue::String(format!("{:016x}", c.cycle_digest_u64))),
                        ("solvability", JsonValue::String(topo.solvability.as_str().to_string())),
                    ])
                }
                Err(e) => json_obj(vec![
                    ("has_cycle", JsonValue::Bool(false)),
                    ("reason", JsonValue::String(format!("{}", e))),
                    ("solvability", JsonValue::String(topo.solvability.as_str().to_string())),
                ]),
            };
            write_http_response(
                stream,
                200,
                "application/json",
                cert_json.to_compact_string().as_bytes(),
            )
        }
        "/api/evidence" => {
            let bundle_summary = evidence_root.join("acceptance_bundle/bundle_summary.json");
            let ver_report = evidence_root.join("verification_report.json");
            let neg_report = evidence_root.join("neg_controls_report.json");
            let mut map = BTreeMap::new();
            for (k, p) in [
                ("bundle_summary", bundle_summary),
                ("verification_report", ver_report),
                ("neg_controls_report", neg_report),
            ] {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(v) = JsonValue::parse(&raw) {
                        map.insert(k.to_string(), v);
                    }
                }
            }
            let payload = JsonValue::Object(map).to_compact_string();
            write_http_response(stream, 200, "application/json", payload.as_bytes())
        }
        "/api/topology-lab" => {
            let w = qmap.get("w").and_then(|v| v.parse().ok()).unwrap_or(16);
            let h = qmap.get("h").and_then(|v| v.parse().ok()).unwrap_or(16);
            let wrap = qmap.get("wrap").map(|v| v == "true" || v == "1").unwrap_or(false);
            let bx = qmap.get("bx").and_then(|v| v.parse().ok());
            let by = qmap.get("by").and_then(|v| v.parse().ok());
            let payload = handle_topology_lab_query(w, h, wrap, bx, by).to_compact_string();
            write_http_response(stream, 200, "application/json", payload.as_bytes())
        }
        "/api/arena-probe" => {
            let seed = qmap.get("seed").and_then(|v| v.parse().ok()).unwrap_or(20261213);
            let ticks = qmap.get("ticks").and_then(|v| v.parse().ok()).unwrap_or(2000);
            let payload = handle_arena_probe(seed, ticks).to_compact_string();
            write_http_response(stream, 200, "application/json", payload.as_bytes())
        }
        "/api/bridge-summary" => {
            let mut guard = session.lock().map_err(|_| "lock poisoned")?;
            let _ = guard.bridge_session.advance_and_encode_tile_frame(16, 4, false);
            let payload = guard.bridge_session.summary_json().to_compact_string();
            write_http_response(stream, 200, "application/json", payload.as_bytes())
        }
        "/api/analysis-summary" => {
            let guard = session.lock().map_err(|_| "lock poisoned")?;
            let hm = profile_simulation_heatmap(&guard.sim, 64, 6);
            let catalog = build_default_topology_catalog();
            let payload = json_obj(vec![
                ("live_heatmap", hm.to_json()),
                ("topology_catalog", catalog_to_json(&catalog)),
            ])
            .to_compact_string();
            write_http_response(stream, 200, "application/json", payload.as_bytes())
        }
        "/api/duel" => {
            let w = qmap.get("w").and_then(|v| v.parse().ok()).unwrap_or(16);
            let h = qmap.get("h").and_then(|v| v.parse().ok()).unwrap_or(16);
            let seed = qmap.get("seed").and_then(|v| v.parse().ok()).unwrap_or(20261213);
            let ticks = qmap.get("ticks").and_then(|v| v.parse().ok()).unwrap_or(800);
            let mut guard = session.lock().map_err(|_| "lock poisoned")?;
            let val = dispatch_bridge_command(
                &mut guard.bridge_session,
                BridgeCommand::RunAgentDuel {
                    width: w,
                    height: h,
                    seed,
                    max_ticks: ticks,
                },
            )?;
            write_http_response(stream, 200, "application/json", val.to_compact_string().as_bytes())
        }
        "/api/bitplane" => {
            let mut guard = session.lock().map_err(|_| "lock poisoned")?;
            let val = dispatch_bridge_command(&mut guard.bridge_session, BridgeCommand::EncodeBitplane)?;
            write_http_response(stream, 200, "application/json", val.to_compact_string().as_bytes())
        }
        "/api/health-slo" => {
            let guard = session.lock().map_err(|_| "lock poisoned")?;
            let slo = evaluate_session_slo(&guard.bridge_session, 128 * 1024 * 1024);
            write_http_response(
                stream,
                200,
                "application/json",
                slo.to_json().to_compact_string().as_bytes(),
            )
        }
        "/api/turn-optimize" => {
            let passes = qmap.get("passes").and_then(|v| v.parse().ok()).unwrap_or(2);
            let mut guard = session.lock().map_err(|_| "lock poisoned")?;
            let val = dispatch_bridge_command(
                &mut guard.bridge_session,
                BridgeCommand::OptimizeCycleTurns { max_passes: passes },
            )?;
            write_http_response(stream, 200, "application/json", val.to_compact_string().as_bytes())
        }
        "/api/biome-census" => {
            let seed = qmap.get("seed").and_then(|v| v.parse().ok()).unwrap_or(20261213);
            let radius = qmap.get("radius").and_then(|v| v.parse().ok()).unwrap_or(2);
            let mut guard = session.lock().map_err(|_| "lock poisoned")?;
            let val = dispatch_bridge_command(
                &mut guard.bridge_session,
                BridgeCommand::BiomeCensus { seed, radius },
            )?;
            write_http_response(stream, 200, "application/json", val.to_compact_string().as_bytes())
        }
        "/api/dense-tail-replay" => {
            let guard = session.lock().map_err(|_| "lock poisoned")?;
            if let Some((ref ckpt, ref dirs)) = guard.dense_tail_replay {
                let d_str: String = dirs.iter().take(4096).map(|d| d.short_char()).collect();
                let payload = json_obj(vec![
                    ("available", JsonValue::Bool(true)),
                    ("start_tick", JsonValue::Number(ckpt.tick as f64)),
                    ("width", JsonValue::Number(ckpt.config.width as f64)),
                    ("height", JsonValue::Number(ckpt.config.height as f64)),
                    ("body_length", JsonValue::Number(ckpt.body_tail_to_head.len() as f64)),
                    ("action_count", JsonValue::Number(dirs.len() as f64)),
                    ("actions_prefix", JsonValue::String(d_str)),
                ])
                .to_compact_string();
                write_http_response(stream, 200, "application/json", payload.as_bytes())
            } else {
                let payload = json_obj(vec![("available", JsonValue::Bool(false))]).to_compact_string();
                write_http_response(stream, 200, "application/json", payload.as_bytes())
            }
        }
        _ => write_http_response(stream, 404, "application/json", b"{\"error\":\"not_found\"}"),
    }
}

fn handle_api_post(
    stream: &mut TcpStream,
    path: &str,
    body: &[u8],
    session: &Arc<Mutex<LiveSession>>,
) -> Result<(), String> {
    let text = std::str::from_utf8(body).unwrap_or("{}");
    let json = JsonValue::parse(text).unwrap_or_else(|_| json_obj(vec![]));
    match path {
        "/api/step" => {
            let steps = json.get("steps").and_then(|v| v.as_u64()).unwrap_or(1).min(500_000);
            let ai = json.get("ai").and_then(|v| v.as_bool()).unwrap_or(true);
            let dir = json
                .get("dir")
                .and_then(|v| v.as_str())
                .and_then(|s| s.chars().next())
                .and_then(Dir::from_char);
            let mut guard = session.lock().map_err(|_| "lock poisoned")?;
            guard.step_many(steps, ai, dir);
            let resp = guard.viewport_slice_json(0, 0, 120, 80).to_compact_string();
            write_http_response(stream, 200, "application/json", resp.as_bytes())
        }
        "/api/load-dense-tail" => {
            let mut guard = session.lock().map_err(|_| "lock poisoned")?;
            if let Some((ref ckpt, _)) = guard.dense_tail_replay.clone() {
                let restored = ckpt.restore_dense(true)?;
                guard.sim = restored;
                let resp = json_obj(vec![
                    ("loaded", JsonValue::Bool(true)),
                    ("tick", JsonValue::Number(guard.sim.tick as f64)),
                    ("length", JsonValue::Number(guard.sim.body.len() as f64)),
                ])
                .to_compact_string();
                write_http_response(stream, 200, "application/json", resp.as_bytes())
            } else {
                write_http_response(
                    stream,
                    404,
                    "application/json",
                    b"{\"loaded\":false,\"error\":\"no dense tail replay saved yet\"}",
                )
            }
        }
        _ => write_http_response(stream, 404, "application/json", b"{\"error\":\"not_found\"}"),
    }
}

fn handle_websocket(
    mut stream: TcpStream,
    session: &Arc<Mutex<LiveSession>>,
) -> Result<(), String> {
    loop {
        let mut hdr = [0u8; 2];
        if stream.read_exact(&mut hdr).is_err() {
            return Ok(());
        }
        let opcode = hdr[0] & 0x0f;
        if opcode == 0x8 {
            return Ok(());
        }
        let masked = (hdr[1] & 0x80) != 0;
        let mut len = (hdr[1] & 0x7f) as usize;
        if len == 126 {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).map_err(|e| e.to_string())?;
            len = u16::from_be_bytes(ext) as usize;
        } else if len == 127 {
            let mut ext = [0u8; 8];
            stream.read_exact(&mut ext).map_err(|e| e.to_string())?;
            len = u64::from_be_bytes(ext) as usize;
        }
        if len > 1_048_576 {
            return Err("websocket frame too large".to_string());
        }
        let mut mask = [0u8; 4];
        if masked {
            stream.read_exact(&mut mask).map_err(|e| e.to_string())?;
        }
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).map_err(|e| e.to_string())?;
        if masked {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        if opcode == 0x9 {
            // Ping -> Pong
            send_ws_frame(&mut stream, 0xA, &payload)?;
            continue;
        }
        if opcode == 0x1 {
            let txt = std::str::from_utf8(&payload).unwrap_or("{}");
            let req = JsonValue::parse(txt).unwrap_or_else(|_| json_obj(vec![]));
            let steps = req.get("steps").and_then(|v| v.as_u64()).unwrap_or(100).min(200_000);
            let x0 = req.get("x").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let y0 = req.get("y").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let vw = req.get("w").and_then(|v| v.as_u64()).unwrap_or(120) as u32;
            let vh = req.get("h").and_then(|v| v.as_u64()).unwrap_or(80) as u32;
            let mut guard = session.lock().map_err(|_| "lock poisoned")?;
            guard.step_many(steps, true, None);
            let msg = guard.viewport_slice_json(x0, y0, vw, vh).to_compact_string();
            send_ws_frame(&mut stream, 0x1, msg.as_bytes())?;
        }
    }
}

fn send_ws_frame(stream: &mut TcpStream, opcode: u8, data: &[u8]) -> Result<(), String> {
    let mut frame = Vec::with_capacity(10 + data.len());
    frame.push(0x80 | opcode);
    if data.len() < 126 {
        frame.push(data.len() as u8);
    } else if data.len() <= 65535 {
        frame.push(126);
        frame.extend_from_slice(&(data.len() as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(data.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(data);
    stream.write_all(&frame).map_err(|e| e.to_string())
}

fn serve_static_file(
    stream: &mut TcpStream,
    raw_path: &str,
    web_root: &Path,
    evidence_root: &Path,
) -> Result<(), String> {
    let clean = raw_path.trim_start_matches('/');
    if clean == "favicon.ico" {
        let svg = b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><rect width='16' height='16' fill='#0d9488'/></svg>";
        return write_http_response(stream, 200, "image/svg+xml", svg);
    }
    if clean.contains("..") {
        return write_http_response(stream, 403, "text/plain", b"Forbidden");
    }
    let rel = if clean.is_empty() { "index.html" } else { clean };
    let candidate: PathBuf = if rel.starts_with("evidence/") {
        evidence_root.join(rel.trim_start_matches("evidence/"))
    } else {
        web_root.join(rel)
    };
    if !candidate.is_file() {
        return write_http_response(stream, 404, "text/plain", b"Not Found");
    }
    let bytes = fs::read(&candidate).map_err(|e| e.to_string())?;
    let ctype = match candidate.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    write_http_response(stream, 200, ctype, &bytes)
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<(), String> {
    let status_text = match status {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    };
    let hdr = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        status_text,
        content_type,
        body.len()
    );
    stream.write_all(hdr.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())
}

fn parse_query(q: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

/// RFC 6455 Sec-WebSocket-Accept = Base64(SHA-1(key + GUID)).
fn compute_ws_accept(key: &str) -> String {
    const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
    let mut input = Vec::with_capacity(key.len() + GUID.len());
    input.extend_from_slice(key.as_bytes());
    input.extend_from_slice(GUID.as_bytes());
    let digest = sha1_bytes(&input);
    base64_encode(&digest)
}

fn sha1_bytes(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}
