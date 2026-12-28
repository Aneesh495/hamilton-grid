//! Exact native canonical recreational game full-fill witness.
//! Every batch food event is checked by an independently constructed cycle
//! and integer-state model. Only the bounded DenseSim probes count as physical
//! raw evaluations; a batch runner's raw counter is a modeled food-event count.

use hg_core::{CellKind, DenseSim, Dir, GridPos, SimConfig, SpawnRule, TerminalReason};
use hg_cycle::{ContiguousBatchRunner, CyclePattern, CycleTable};
use hg_replay::{json_obj, write_atomic_bytes, CheckpointData, JsonValue};
use std::path::Path;
use std::time::Instant;

#[derive(Clone)]
struct RefRng { words: [u64; 4], draws: u64 }
impl RefRng {
    fn seeded(seed: u64) -> Self {
        let mut state = seed;
        let mut words = [0; 4];
        for word in &mut words {
            state = state.wrapping_add(0x9e3779b97f4a7c15);
            let a = (state ^ (state >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            let b = (a ^ (a >> 27)).wrapping_mul(0x94d049bb133111eb);
            *word = b ^ (b >> 31);
        }
        if words == [0; 4] { words[0] = 0x9e3779b97f4a7c15; }
        Self { words, draws: 0 }
    }
    fn choose(&mut self, bound: usize) -> usize {
        if bound <= 1 { return 0; }
        let bound = bound as u64;
        let radix = 1u64 << 32;
        let reject = radix % bound;
        loop {
            let [a, b, c, d] = self.words;
            let sample = a.wrapping_add(d).rotate_left(23).wrapping_add(a) >> 32;
            let da = d ^ b;
            self.words = [a ^ da, b ^ c ^ a, c ^ a ^ (b << 17), da.rotate_left(45)];
            self.draws += 1;
            let product = sample * bound;
            if product % radix >= reject { return (product / radix) as usize; }
        }
    }
}

fn horizontal(w: u32, h: u32) -> Vec<u32> {
    let mut cells = vec![0];
    for y in 0..h {
        if y % 2 == 0 { cells.extend((1..w).map(|x| y*w+x)); }
        else { cells.extend((1..w).rev().map(|x| y*w+x)); }
    }
    cells.extend((1..h).rev().map(|y| y*w));
    cells
}

fn direction(a: u32, b: u32, w: u32) -> Result<Dir, String> {
    match (b as i64 - a as i64, a / w == b / w) {
        (1, true) => Ok(Dir::Right),
        (-1, true) => Ok(Dir::Left),
        (delta, _) if delta == w as i64 => Ok(Dir::Down),
        (delta, _) if delta == -(w as i64) => Ok(Dir::Up),
        _ => Err("literal cycle contains nonadjacent cells".into()),
    }
}
struct Literal { cells: Vec<u32>, dirs: Vec<Dir>, turns: Vec<u64> }
impl Literal {
    fn new(w: u32,h: u32) -> Result<Self,String> {
        let cells = if h % 2 == 0 { horizontal(w,h) }
            else { horizontal(h,w).into_iter().map(|c| (c%h)*w+c/h).collect() };
        let n = cells.len();
        if n != (w*h) as usize { return Err("literal size mismatch".into()); }
        let mut seen = vec![false; n];
        for &cell in &cells {
            if cell as usize >= n || std::mem::replace(&mut seen[cell as usize], true) {
                return Err("literal cycle is not a permutation".into());
            }
        }
        let dirs = (0..n).map(|i| direction(cells[i],cells[(i+1)%n],w))
            .collect::<Result<Vec<_>,_>>()?;
        let mut turns = Vec::with_capacity(2*n+1);
        turns.push(0);
        for i in 0..2*n {
            let delta = u64::from(dirs[(i+n-1)%n] != dirs[i%n]);
            turns.push(turns[i]+delta);
        }
        Ok(Self { cells, dirs, turns })
    }
    fn n(&self) -> usize { self.cells.len() }
}

#[derive(Clone)]
struct Model { head: usize, tail: usize, len: usize, food: Option<usize>, tick: u64, turns: u64, rng: RefRng }
impl Model {
    fn new(n: usize, seed: u64) -> Self {
        let mut x = Self { head: 2, tail: 0, len: 3, food: None, tick: 0, turns: 0, rng: RefRng::seeded(seed) };
        x.spawn(n);
        x
    }
    fn spawn(&mut self,n:usize) {
        self.food = if self.len == n { None } else {
            Some((self.head+1+self.rng.choose(n-self.len))%n)
        };
    }
    fn shift(&mut self, lit:&Literal, distance:usize, grow:bool) -> Result<(),String> {
        let n=lit.n();
        if distance==0 || distance>n-self.len { return Err("invalid independent headroom".into()); }
        self.turns += lit.turns[self.head+distance]-lit.turns[self.head];
        self.head = (self.head+distance)%n;
        self.tail = (self.tail+distance-usize::from(grow))%n;
        self.tick += distance as u64;
        if grow {
            self.len += 1;
            self.spawn(n);
        }
        Ok(())
    }
    fn distance(&self,n:usize) -> Result<usize,String> {
        Ok((self.food.ok_or("independent food missing")?+n-self.head)%n)
    }
}
fn check_batch(b:&ContiguousBatchRunner,m:&Model,n:usize)->Result<(),String> {
    if b.r_head!=m.head || b.r_tail!=m.tail || b.len!=m.len || b.food_rank!=m.food
        || b.tick!=m.tick || b.turns!=m.turns || b.rng.state_words()!=m.rng.words
        || b.foods_eaten!=(m.len-3) as u64 || b.score!=b.foods_eaten || b.resets!=0
        || b.raw_ticks!=b.foods_eaten || b.batched_ticks+b.raw_ticks!=b.tick
        || b.terminal!=(if m.len==n {Some(TerminalReason::VictoryFullBoard)} else {None})
        || (m.tail+m.len-1)%n!=m.head {
        return Err(format!("independent batch mismatch at length {} tick {}",m.len,m.tick));
    }
    Ok(())
}

fn check_dense(s:&DenseSim,m:&Model,l:&Literal)->Result<(),String> {
    let n=l.n();
    let head=l.cells[m.head];
    if s.body.head()!=Some(head) || s.body.tail()!=Some(l.cells[m.tail])
        || s.body.len()!=m.len || s.tick!=m.tick || s.turns!=m.turns
        || s.rng.state_words()!=m.rng.words || s.food_cell!=m.food.map(|r|l.cells[r])
        || s.foods_eaten!=(m.len-3) as u64 || s.score!=s.foods_eaten || s.resets!=0
        || s.pickups_eaten!=0 || s.pending_growth!=0 || s.raw_ticks+s.batched_ticks!=s.tick
        || s.current_dir!=l.dirs[(m.head+n-1)%n]
        || s.terminal!=(if m.len==n {Some(TerminalReason::VictoryFullBoard)} else {None})
        || s.occ.free_pool.free_count() as usize!=n-m.len-usize::from(m.food.is_some()) {
        return Err(format!("independent raw state mismatch at length {} tick {}",m.len,m.tick));
    }
    Ok(())
}
fn check_board(s:&DenseSim,m:&Model,l:&Literal)->Result<(),String> {
    check_dense(s,m,l)?;
    let n=l.n();
    for i in 0..m.len {
        if s.body.get_from_tail(i)!=Some(l.cells[(m.tail+i)%n]) {
            return Err(format!("body sequence mismatch at index {i}"));
        }
    }
    for (rank,&cell) in l.cells.iter().enumerate() {
        let offset=(rank+n-m.tail)%n;
        let snake=offset<m.len;
        let kind=if rank==m.head {CellKind::Head} else if rank==m.tail {CellKind::Tail}
            else if snake {CellKind::Body} else if m.food==Some(rank) {CellKind::Food}
            else {CellKind::Empty};
        if s.occ.is_snake(cell)!=snake || s.occ.kind(cell)!=kind
            || s.occ.free_pool.is_free(cell)!=(kind==CellKind::Empty) {
            return Err(format!("occupancy mismatch at literal rank {rank}"));
        }
    }
    s.occ.free_pool.verify_bijection()
}

#[derive(Debug)]
struct Probe { len: usize, start_tick: u64, raw: u64, ate: bool }
fn probe(b:&ContiguousBatchRunner,m:&Model,cycle:&CycleTable,lit:&Literal,cfg:&SimConfig)->Result<Probe,String> {
    let mut raw=b.materialize_dense_sim(cfg.clone(),cycle,false)?;
    check_board(&raw,m,lit)?;
    let cp=CheckpointData::from_dense(&raw);
    let restored=CheckpointData::decode_bytes(&cp.encode_bytes())?.restore_dense(false)?;
    if restored.snapshot()!=raw.snapshot() {return Err("bounded checkpoint roundtrip mismatch".into());}
    // Exercise continuation from the decoded checkpoint, not only the source.
    raw=restored;
    drop(cp);
    let mut expected=m.clone();
    let ticks=expected.distance(lit.n())?.min(64);
    let mut ate=false;
    for i in 0..ticks {
        let from=expected.head;
        let old_tail=expected.tail;
        let dir=lit.dirs[from];
        let grow=expected.food==Some((from+1)%lit.n());
        expected.shift(lit,1,grow)?;
        let out=raw.step(dir);
        if out.ate_food!=grow || out.ate_pickup || out.dir!=dir || out.batch_steps!=1
            || out.next_head!=GridPos::from_index(lit.cells[expected.head],cfg.width).to_world()
            || out.vacated_tail!=(if grow {None}else{Some(GridPos::from_index(lit.cells[old_tail],cfg.width).to_world())})
            || raw.raw_ticks!=b.raw_ticks+i as u64+1 || raw.batched_ticks!=b.batched_ticks {
            return Err(format!("physical raw step mismatch at tick {}",expected.tick));
        }
        check_dense(&raw,&expected,lit)?;
        ate=grow;
    }
    check_board(&raw,&expected,lit)?;
    if ate {
        let mut endpoint=b.clone();
        endpoint.advance_to_next_food(cycle)?;
        check_batch(&endpoint,&expected,lit.n())?;
    }
    Ok(Probe {len:m.len,start_tick:m.tick,raw:ticks as u64,ate})
}

#[derive(Debug)]
struct Witness { events:u64, ticks:u64, skipped:u64, turns:u64, head:usize, tail:usize,
    rng:[u64;4],draws:u64,first_food:usize,probes:Vec<Probe>,final_cells:usize,elapsed:u128 }
fn verify(w:u32,h:u32,seed:u64)->Result<Witness,String>{
    if !(4..=1000).contains(&w)||!(4..=1000).contains(&h)||(w%2==1&&h%2==1){
        return Err("canonical-full-fill requires dimensions 4..1000 and one even dimension".into());
    }
    let started=Instant::now();
    let lit=Literal::new(w,h)?;
    let n=lit.n();
    let cycle=CycleTable::build(w,h,false,CyclePattern::CombHorizontal).map_err(|e|e.to_string())?;
    if cycle.cycle!=lit.cells || lit.cells.iter().enumerate().any(|(i,&v)|cycle.rank[v as usize] as usize!=i){
        return Err("native cycle differs from literal independent traversal".into());
    }
    let mut cfg=SimConfig::standard_board(w,h,seed);
    cfg.spawn_rule=SpawnRule::CanonicalCombV1;
    let initial=DenseSim::with_initial_body(cfg.clone(),&lit.cells[..3],lit.dirs[1],false).map_err(|e|e.to_string())?;
    let mut b=ContiguousBatchRunner::from_contiguous_sim(&initial,&cycle)?;
    let mut m=Model::new(n,seed);
    check_dense(&initial,&m,&lit)?;
    check_batch(&b,&m,n)?;
    drop(initial);
    let first_food=m.food.ok_or("missing first food")?;
    let mut probes=Vec::new();
    // Preregistered lengths, not selected based on observed success.
    let probe_lengths=[3,n/2,n.saturating_sub(64).max(3),n-1];
    while m.len<n {
        if probe_lengths.contains(&m.len) {
            probes.push(probe(&b,&m,&cycle,&lit,&cfg)?);
        }
        let distance=m.distance(n)?;
        m.shift(&lit,distance,true)?;
        let (skip,ate)=b.advance_to_next_food(&cycle)?;
        if !ate||skip+1!=distance as u64 {
            return Err(format!("native batch event mismatch at length {}",m.len));
        }
        check_batch(&b,&m,n)?;
    }
    let final_sim=b.materialize_dense_sim(cfg,&cycle,false)?;
    check_board(&final_sim,&m,&lit)?;
    let checkpoint=CheckpointData::from_dense(&final_sim);
    let restored=CheckpointData::decode_bytes(&checkpoint.encode_bytes())?.restore_dense(false)?;
    if restored.snapshot()!=final_sim.snapshot() {return Err("terminal checkpoint mismatch".into());}
    check_board(&restored,&m,&lit)?;
    Ok(Witness {events:b.foods_eaten,ticks:b.tick,skipped:b.batched_ticks,turns:b.turns,head:b.r_head,
        tail:b.r_tail,rng:m.rng.words,draws:m.rng.draws,first_food,probes,final_cells:n,elapsed:started.elapsed().as_nanos()})
}
fn dec(v:impl ToString)->JsonValue{JsonValue::String(v.to_string())}
pub fn run(w:u32,h:u32,seed:u64,out:&Path)->Result<(),String>{
    let z=verify(w,h,seed)?;
    let probes=z.probes.iter().map(|p|json_obj(vec![
        ("initial_length",dec(p.len)),("start_modeled_tick",dec(p.start_tick)),
        ("physical_raw_ticks",dec(p.raw)),("consumed_food",JsonValue::Bool(p.ate)),
    ])).collect();
    let report=json_obj(vec![
        ("format",JsonValue::String("canonical_full_fill_v1".into())),
        ("scope",JsonValue::String("actual native batch events; physical raw probes counted separately; not 100M raw ticks or a 24-hour soak".into())),
        ("width",dec(w)),("height",dec(h)),("seed_decimal",dec(seed)),
        ("independently_checked_batch_food_events",dec(z.events)),
        ("modeled_total_ticks",dec(z.ticks)),("modeled_skipped_steps",dec(z.skipped)),
        ("modeled_turns",dec(z.turns)),("first_food_rank",dec(z.first_food)),
        ("final_head_rank",dec(z.head)),("final_tail_rank",dec(z.tail)),
        ("final_rng_words_hex",JsonValue::Array(z.rng.iter().map(|x|JsonValue::String(format!("{x:016x}"))).collect())),
        ("independent_rng_draws",dec(z.draws)),
        ("physical_raw_probe_ticks",dec(z.probes.iter().map(|p|p.raw).sum::<u64>())),
        ("checkpoint_roundtrips",dec(z.probes.len()+1)),("raw_probes",JsonValue::Array(probes)),
        ("final_cells_independently_checked",dec(z.final_cells)),
        ("wall_elapsed_ns",dec(z.elapsed)),("terminal",JsonValue::String("victory_full_board".into())),
    ]);
    write_atomic_bytes(out,report.to_pretty_string().as_bytes())
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::io::Write;
    #[test]
    fn actual_million_cell_canonical_full_fill_matches_predeclared_model(){
        let z=verify(1000,1000,71).unwrap();
        assert_eq!((z.events,z.ticks,z.skipped,z.turns),(999997,250047706668,250046706671,500095414));
        assert_eq!((z.first_food,z.head,z.tail,z.draws),(596370,706670,706671,1000054));
        assert_eq!(z.rng,[0x05f5fba27dd12d26,0x1ec86ef8a32269eb,0x09d426ef48f42a70,0x63d83d28ae33147d]);
        assert_eq!(z.final_cells,1_000_000);
        assert_eq!(z.probes.iter().map(|p|(p.len,p.start_tick,p.raw,p.ate)).collect::<Vec<_>>(),
            vec![(3,0,64,false),(500000,187565162273,64,false),(999936,250047705655,4,true),(999999,250047706667,1,true)]);
        writeln!(std::io::stdout(),"canonical-full-fill 1000x1000 seed=71 events={} modeled_ticks={} modeled_skipped={} physical_raw_probes={} checkpoint_roundtrips={} final_cells={} elapsed_ns={}",
            z.events,z.ticks,z.skipped,z.probes.iter().map(|p|p.raw).sum::<u64>(),z.probes.len()+1,z.final_cells,z.elapsed).unwrap();
    }
    #[test]
    fn independent_full_fill_checks_transposed_and_small_boards(){
        for (w,h) in [(4,4),(4,5),(6,4)] {
            for seed in [0,71,99] {
                let z=verify(w,h,seed).unwrap();assert_eq!(z.events,(w*h-3) as u64);
                assert_eq!(z.final_cells,(w*h) as usize);
                assert_eq!(z.ticks,z.skipped+z.events);
            }
        }
        assert!(verify(5,5,71).is_err());
    }
}

#[derive(Debug)]
struct RawCheckpoint {
    tick: u64, len: usize, head: usize, tail: usize, food: Option<usize>,
    turns: u64, draws: u64, rng: [u64; 4],
}
#[derive(Debug)]
struct RawCampaign { checkpoints: Vec<RawCheckpoint>, raw: u64, events: u64, terminal: bool, elapsed: u128 }

fn raw_campaign(w:u32,h:u32,seed:u64,requested:u64)->Result<RawCampaign,String>{
    if !(4..=1000).contains(&w)||!(4..=1000).contains(&h)||(w%2==1&&h%2==1)
        || !(1..=100_000_000).contains(&requested) {
        return Err("canonical-raw-campaign requires dimensions 4..1000, one even, and 1..100000000 requested ticks".into());
    }
    let started=Instant::now();
    let lit=Literal::new(w,h)?;
    let n=lit.n();
    let mut cfg=SimConfig::standard_board(w,h,seed);
    cfg.spawn_rule=SpawnRule::CanonicalCombV1;
    let mut raw=DenseSim::with_initial_body(cfg,&lit.cells[..3],lit.dirs[1],false).map_err(|e|e.to_string())?;
    let mut m=Model::new(n,seed);
    check_board(&raw,&m,&lit)?;
    let mut checkpoints=Vec::new();
    let milestones=[1_000_000,10_000_000,25_000_000,50_000_000,75_000_000,100_000_000];
    while m.tick<requested && m.len<n {
        let old_head=m.head;
        let old_tail=m.tail;
        let dir=lit.dirs[old_head];
        let grow=m.food==Some((old_head+1)%n);
        m.shift(&lit,1,grow)?;
        let out=raw.step(dir);
        let world=|rank:usize|GridPos::from_index(lit.cells[rank],w).to_world();
        let expected_spawn=if grow {m.food.map(world)} else {None};
        if out.tick!=m.tick || out.ate_food!=grow || out.ate_pickup
            || out.dir!=dir || out.batch_steps!=1
            || out.prev_head!=world(old_head) || out.next_head!=world(m.head)
            || out.spawned_food!=expected_spawn || out.terminal!=raw.terminal
            || out.vacated_tail!=(if grow {None}else{Some(world(old_tail))})
            || raw.occ.kind(lit.cells[m.head])!=CellKind::Head
            || raw.occ.kind(lit.cells[m.tail])!=CellKind::Tail
            || (!grow && raw.occ.kind(lit.cells[old_tail])!=CellKind::Empty)
            || raw.raw_ticks!=m.tick || raw.batched_ticks!=0 {
            return Err(format!("physical trajectory mismatch at tick {}",m.tick));
        }
        check_dense(&raw,&m,&lit)?;
        if milestones.contains(&m.tick)||m.tick==requested||m.len==n{
            check_board(&raw,&m,&lit)?;
            let cp=CheckpointData::from_dense(&raw);
            let decoded=CheckpointData::decode_bytes(&cp.encode_bytes())?;
            let restored=decoded.restore_dense(false)?;
            if restored.snapshot()!=raw.snapshot(){return Err("raw trajectory checkpoint mismatch".into());}
            raw=restored;
            check_board(&raw,&m,&lit)?;
            checkpoints.push(RawCheckpoint{tick:m.tick,len:m.len,head:m.head,tail:m.tail,
                food:m.food,turns:m.turns,draws:m.rng.draws,rng:m.rng.words});
        }
    }
    if raw.raw_ticks!=m.tick || raw.batched_ticks!=0 || checkpoints.is_empty(){
        return Err("raw campaign denominator mismatch".into());
    }
    Ok(RawCampaign{checkpoints,raw:raw.raw_ticks,events:raw.foods_eaten,
        terminal:raw.terminal==Some(TerminalReason::VictoryFullBoard),elapsed:started.elapsed().as_nanos()})
}

pub fn run_raw(w:u32,h:u32,seed:u64,ticks:u64,out:&Path)->Result<(),String>{
    let c=raw_campaign(w,h,seed,ticks)?;
    let checkpoints=c.checkpoints.iter().map(|p|json_obj(vec![
        ("physical_tick",dec(p.tick)),("length",dec(p.len)),("head_rank",dec(p.head)),("tail_rank",dec(p.tail)),
        ("food_rank",p.food.map(dec).unwrap_or(JsonValue::Null)),("turns",dec(p.turns)),
        ("independent_rng_draws",dec(p.draws)),("rng_words_hex",JsonValue::Array(p.rng.iter().map(|x|JsonValue::String(format!("{x:016x}"))).collect())),
    ])).collect();
    let report=json_obj(vec![
        ("format",JsonValue::String("canonical_raw_campaign_v1".into())),
        ("scope",JsonValue::String("actual native physical steps from seed; all step outputs and model state independently checked; no batch ticks".into())),
        ("width",dec(w)),("height",dec(h)),("seed_decimal",dec(seed)),("requested_raw_ticks",dec(ticks)),
        ("independently_simulated_raw_ticks",dec(c.raw)),("batched_ticks",dec(0)),
        ("food_events",dec(c.events)),("full_board_victory",JsonValue::Bool(c.terminal)),
        ("wall_elapsed_ns",dec(c.elapsed)),("checkpoint_roundtrips",dec(c.checkpoints.len())),
        ("checkpoints",JsonValue::Array(checkpoints)),
    ]);
    write_atomic_bytes(out,report.to_pretty_string().as_bytes())
}

#[cfg(test)]
mod raw_campaign_tests{
    use super::*;
    use std::io::Write;
    #[test]
    #[cfg_attr(debug_assertions, ignore = "100M raw steps are exercised by release-mode CI")]
    fn actual_100_million_raw_steps_match_predeclared_seed71_trajectory(){
        let c=raw_campaign(1000,1000,71,100_000_000).unwrap();
        assert_eq!((c.raw,c.events,c.terminal),(100_000_000,204,false));
        assert_eq!(c.checkpoints.iter().map(|p|(p.tick,p.len,p.head,p.tail,p.food,p.turns,p.draws)).collect::<Vec<_>>(),
            vec![(1_000_000,5,2,999998,Some(151853),2000,3),
                (10_000_000,21,2,999982,Some(11696),20000,19),
                (25_000_000,52,2,999951,Some(465703),50000,50),
                (50_000_000,97,2,999906,Some(560973),100000,95),
                (75_000_000,152,2,999851,Some(126079),150000,150),
                (100_000_000,207,2,999796,Some(263018),200000,205)]);
        assert_eq!(c.checkpoints.last().unwrap().rng,[0xcc5dd8459bae8400,0xb651bb60aaf76110,0x8d12a35a5308ff38,0x32e8dc61c5b6bb0f]);
        writeln!(std::io::stdout(),"canonical-raw-campaign 1000x1000 seed=71 actual_raw_ticks={} batch_ticks=0 food_events={} checkpoint_roundtrips={} elapsed_ns={}",
            c.raw,c.events,c.checkpoints.len(),c.elapsed).unwrap();
    }
    #[test]
    fn raw_campaign_stops_at_real_victory_without_overclaiming_requested_ticks(){
        let c=raw_campaign(4,4,71,10000).unwrap();
        assert!(c.terminal);assert_eq!(c.events,13);assert!(c.raw<10000);
        assert_eq!(c.checkpoints.last().unwrap().len,16);
        assert!(raw_campaign(4,4,71,0).is_err());
    }
}
