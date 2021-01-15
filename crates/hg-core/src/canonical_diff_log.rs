//! Sequential cryptographic hash-chained state digest log (`HGCHAIN01`) guaranteeing
//! append-only causality across checkpoint intervals without modifying existing snapshots.

use crate::engine::DenseSim;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainedStateLink {
    pub seq_index: u64,
    pub tick: u64,
    pub body_len: usize,
    pub sim_digest_u64: u64,
    pub chain_hash_u64: u64,
}

#[derive(Debug, Clone)]
pub struct HashChainedAuditTrail {
    links: Vec<ChainedStateLink>,
    running_chain: u64,
}

impl HashChainedAuditTrail {
    pub fn new(seed_anchor: u64) -> Self {
        Self {
            links: Vec::new(),
            running_chain: seed_anchor ^ 0xa076_1d64_78bd_642f,
        }
    }

    /// Mixes previous `running_chain`, `tick`, `body_len`, and `sim.fast_digest()` into a new link.
    pub fn record(&mut self, sim: &DenseSim) -> ChainedStateLink {
        let seq = self.links.len() as u64;
        let sim_digest_u64 = sim.fast_digest();
        let next_chain = mix_chain_word(
            self.running_chain,
            seq,
            sim.tick,
            sim.body.len() as u64,
            sim_digest_u64,
        );
        self.running_chain = next_chain;
        let link = ChainedStateLink {
            seq_index: seq,
            tick: sim.tick,
            body_len: sim.body.len(),
            sim_digest_u64,
            chain_hash_u64: next_chain,
        };
        self.links.push(link.clone());
        link
    }

    pub fn verify_chain(&self, seed_anchor: u64) -> Result<usize, String> {
        let mut expected = seed_anchor ^ 0xa076_1d64_78bd_642f;
        let mut prev_tick = 0u64;
        for (i, link) in self.links.iter().enumerate() {
            if link.seq_index != i as u64 {
                return Err(format!("chain seq_index mismatch at {}: {}", i, link.seq_index));
            }
            if link.tick < prev_tick {
                return Err(format!(
                    "chain tick went backwards at {}: {} < {}",
                    i, link.tick, prev_tick
                ));
            }
            prev_tick = link.tick;
            expected = mix_chain_word(
                expected,
                link.seq_index,
                link.tick,
                link.body_len as u64,
                link.sim_digest_u64,
            );
            if expected != link.chain_hash_u64 {
                return Err(format!(
                    "chain hash mismatch at seq {}: {:016x} != {:016x}",
                    i, link.chain_hash_u64, expected
                ));
            }
        }
        Ok(self.links.len())
    }

    pub fn tail_hash(&self) -> u64 {
        self.running_chain
    }

    pub fn len(&self) -> usize {
        self.links.len()
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }
}

#[inline]
fn mix_chain_word(prev: u64, seq: u64, tick: u64, len: u64, digest: u64) -> u64 {
    let mut z = prev
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(seq.wrapping_mul(0xbf58_476d_1ce4_e5b9))
        .wrapping_add(tick)
        ^ digest.rotate_left(19)
        ^ len.wrapping_mul(0x94d0_49bb_1331_11eb);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
