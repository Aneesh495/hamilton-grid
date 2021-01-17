//! Lossless compressed checkpointing, delta streams, branchable audit logs,
//! cryptographic digests, JSON codec, and evidence bundle persistence.

pub mod archive_tar;
pub mod audit_index_db;
pub mod audit_query;
pub mod branch_audit;
pub mod bundle_compare;
pub mod codec;
pub mod crypto;
pub mod csv_json_bridge;
pub mod evidence;
pub mod format;
pub mod json;
pub mod ledger_export;
pub mod merkle_audit;
pub mod migration;
pub mod provenance;
pub mod snapshot_compress;
pub mod snapshot_diff_bin;
pub mod stream_protocol;
pub mod stream_recorder;

pub use archive_tar::create_deterministic_tar;
pub use audit_index_db::{AuditWindowIndex, AuditWindowIndexEntry};
pub use audit_query::{run_counterfactual_branch, BranchReplayComparison};
pub use branch_audit::{AuditWindowNode, BranchableAuditLog};
pub use bundle_compare::{compare_evidence_bundles, BundleComparisonReport};
pub use codec::{compress_lossless, decompress_lossless, PackedActions};
pub use crypto::{base64_encode, crc32c, from_hex, sha256_bytes, sha256_hex, to_hex, Sha256};
pub use csv_json_bridge::CsvTable;
pub use evidence::{
    verify_bundle_manifest, write_bundle_manifest, EvidenceItem, GateStatus, HardwareProfile,
    ManifestEntry,
};
pub use format::{write_atomic_bytes, CheckpointData, DeltaTraceSegment};
pub use json::{json_obj, JsonParseError, JsonValue};
pub use ledger_export::{render_evidence_index_markdown, render_workloads_csv};
pub use merkle_audit::{BundleMerkleTree, MerkleInclusionProof, MerkleProofStep};
pub use migration::{migrate_json_checkpoint_v0_to_v1, migration_report_to_json, MigrationReport};
pub use provenance::ProvenanceRecord;
pub use snapshot_compress::{apply_occupancy_diff, encode_occupancy_diff, DiffSnapshotPatch};
pub use snapshot_diff_bin::{diff_binary_checkpoints, diff_checkpoint_bytes, BinaryCheckpointDiff};
pub use stream_protocol::{TilePatch, TileStreamFrame};
pub use stream_recorder::{IndexedTileRecording, StreamIndexEntry};

pub const REPLAY_FORMAT_VERSION: &str = "HGDELT01";

#[cfg(test)]
mod tests {
    use super::*;
    use hg_core::{DenseSim, Dir, SimConfig};

    #[test]
    fn test_sha256_fips_vector_and_crc32c() {
        // FIPS 180-4 test vector for "abc"
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // CRC32C standard test vector "123456789" -> 0xe3069283
        assert_eq!(crc32c(b"123456789"), 0xe306_9283);
    }

    #[test]
    fn test_lossless_codec_and_packed_actions() {
        let mut actions = PackedActions::new();
        for i in 0..5000 {
            let d = match (i / 17) % 4 {
                0 => Dir::Right,
                1 => Dir::Down,
                2 => Dir::Left,
                _ => Dir::Up,
            };
            actions.push(d);
        }
        let comp = compress_lossless(&actions.bytes);
        assert!(comp.len() < actions.bytes.len(), "expected compression ratio < 1");
        let decomp = decompress_lossless(&comp).unwrap();
        assert_eq!(decomp, actions.bytes);
    }

    #[test]
    fn test_checkpoint_and_branch_audit_roundtrip() {
        let cfg = SimConfig::standard_board(20, 20, 4242);
        let mut sim = DenseSim::new(cfg).unwrap();
        let start_ckpt = CheckpointData::from_dense(&sim);
        let mut actions = PackedActions::new();
        for i in 0..200 {
            let d = if i % 15 == 14 { Dir::Down } else { Dir::Right };
            actions.push(d);
            sim.step(d);
        }

        // Encode/decode checkpoint and verify corruption fails CRC
        let mut ckpt_bytes = start_ckpt.encode_bytes();
        let decoded = CheckpointData::decode_bytes(&ckpt_bytes).unwrap();
        assert_eq!(decoded.digest_u64, start_ckpt.digest_u64);
        ckpt_bytes[15] ^= 0xff;
        assert!(CheckpointData::decode_bytes(&ckpt_bytes).is_err());

        // Branchable audit window log
        let tmp = std::env::temp_dir().join("hg_replay_test_branch");
        let _ = std::fs::remove_dir_all(&tmp);
        let mut log = BranchableAuditLog::new("test_run", 200);
        let nid = log.record_window(&tmp, None, &start_ckpt, &actions, &sim).unwrap();
        let branched = log.branch_from_node(&tmp, &nid, None, true).unwrap();
        assert_eq!(branched.tick, sim.tick);
        assert_eq!(branched.fast_digest(), sim.fast_digest());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_binary_checkpoint_diff_and_indexed_stream_recorder() {
        let cfg = SimConfig::standard_board(16, 16, 5150);
        let mut s1 = DenseSim::new(cfg).unwrap();
        let ckpt_a = CheckpointData::from_dense(&s1);
        s1.step(Dir::Right);
        let ckpt_b = CheckpointData::from_dense(&s1);

        let same = diff_binary_checkpoints(&ckpt_a, &ckpt_a);
        assert!(same.identical);
        let diff = diff_binary_checkpoints(&ckpt_a, &ckpt_b);
        assert!(!diff.identical);
        assert_eq!(diff.tick_a, 0);
        assert_eq!(diff.tick_b, 1);

        let mut rec = IndexedTileRecording::new();
        for t in 0..5u64 {
            let patch = TilePatch {
                x0: 0,
                y0: 0,
                w: 2,
                h: 2,
                kinds: vec![0, 1, 2, (t as u8) % 3],
            };
            rec.push_frame(&TileStreamFrame {
                tick: t * 10,
                length: 3 + (t as u32),
                patches: vec![patch],
                l2_kinds: None,
            });
        }
        let encoded = rec.encode_container();
        let decoded = IndexedTileRecording::decode_container(&encoded).unwrap();
        assert_eq!(decoded.frame_count(), 5);
        let f25 = decoded.seek_at_or_before_tick(25).unwrap().unwrap();
        assert_eq!(f25.tick, 20);
        assert_eq!(f25.length, 5);
    }

    #[test]
    fn test_json_roundtrip() {
        let obj = json_obj(vec![
            ("name", JsonValue::String("hamilton-grid".to_string())),
            ("count", JsonValue::Number(1_000_000.0)),
            ("ok", JsonValue::Bool(true)),
            ("items", JsonValue::Array(vec![JsonValue::Number(1.0), JsonValue::Null])),
        ]);
        let s = obj.to_pretty_string();
        let parsed = JsonValue::parse(&s).unwrap();
        assert_eq!(parsed, obj);
    }

    #[test]
    fn test_tile_stream_and_schema_migration() {
        let sim = DenseSim::new(SimConfig::standard_board(32, 32, 7)).unwrap();
        let mut pyr = hg_core::SpatialMipmapPyramid::new(32, 32);
        let frame = TileStreamFrame::from_dirty(sim.tick, sim.body.len() as u32, &sim.occ, &mut pyr, 4, true);
        let enc = frame.encode_bytes();
        let dec = TileStreamFrame::decode_bytes(&enc).unwrap();
        assert_eq!(dec.tick, sim.tick);
        assert!(dec.l2_kinds.is_some());

        let legacy = json_obj(vec![
            ("width", JsonValue::Number(10.0)),
            ("height", JsonValue::Number(10.0)),
            (
                "body_tail_to_head",
                JsonValue::Array(vec![
                    JsonValue::Array(vec![JsonValue::Number(0.0), JsonValue::Number(0.0)]),
                    JsonValue::Array(vec![JsonValue::Number(1.0), JsonValue::Number(0.0)]),
                ]),
            ),
        ]);
        let (ckpt, mrep) = migrate_json_checkpoint_v0_to_v1(&legacy).unwrap();
        assert!(mrep.valid_after_migration);
        assert!(!mrep.migrated_fields.is_empty());
        assert_eq!(ckpt.config.width, 10);

        let tree = BundleMerkleTree::from_entries(vec![
            ("win_0".to_string(), b"digest0".to_vec()),
            ("win_1".to_string(), b"digest1".to_vec()),
            ("win_2".to_string(), b"digest2".to_vec()),
        ]);
        let proof = tree.prove(1).unwrap();
        assert!(BundleMerkleTree::verify_inclusion(&proof).unwrap());

        let csv_tbl = CsvTable::parse("id,score,ok\na,12,true\n\"b,2\",9.5,false\n").unwrap();
        assert_eq!(csv_tbl.rows.len(), 2);
        assert!(csv_tbl.to_json_array().as_arr().unwrap().len() == 2);
        assert!(csv_tbl.to_csv_string().contains("\"b,2\""));

        let mut idx_db = AuditWindowIndex::new();
        idx_db
            .append(AuditWindowIndexEntry::from_u64_digests(0, 0, 100, 0x11, 0x22, true))
            .unwrap();
        idx_db
            .append(AuditWindowIndexEntry::from_u64_digests(1, 100, 250, 0x22, 0x33, true))
            .unwrap();
        let bytes = idx_db.encode_bytes();
        let dec = AuditWindowIndex::decode_bytes(&bytes).unwrap();
        assert_eq!(dec.find_window_for_tick(175).unwrap().window_id, 1);

        let prov = ProvenanceRecord::capture(None);
        assert!(prov.cpu_threads >= 1);
        assert!(prov.to_json().get("spec_version").is_some());

        let base = vec![0u8; 256];
        let mut nxt = base.clone();
        nxt[10] = 2;
        nxt[11] = 1;
        let diff = encode_occupancy_diff(&base, &nxt).unwrap();
        assert_eq!(diff.changed_cells, 2);
        let applied = apply_occupancy_diff(&base, &diff.bytes).unwrap();
        assert_eq!(applied, nxt);
    }
}
