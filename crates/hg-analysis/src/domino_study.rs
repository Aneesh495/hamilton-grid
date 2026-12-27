//! Standalone exact enumeration of domino tilings of abstract rectangles.
//! No simulation, navigation, arena data, or runtime dependencies.
use std::collections::BTreeMap;

const MAX_WIDTH: usize = 10;
const MAX_HEIGHT: usize = 20;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Domino {
    pub first:(usize,usize),
    pub second:(usize,usize),
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct DominoCount {
    pub count:u128,
    pub profiles_per_row:Vec<usize>,
    pub row_choices:u64,
}

fn board_mask(width:usize, blocked:&[u16])->Option<u16>{
    if !(1..=MAX_WIDTH).contains(&width)||blocked.len()>MAX_HEIGHT {return None;}
    let full=(1u16<<width)-1;
    if blocked.iter().any(|m|m & !full != 0){return None;}
    Some(full)
}

// A choice fills exactly the current row. Vertical placements project
// into the next row; a mask is never propagated through a blocked cell.
fn choices(width:usize,blocked:&[u16],row:usize,incoming:u16)->Vec<(u16,Vec<Domino>)>{
    let full=(1u16<<width)-1;
    if incoming & blocked[row] != 0 {return Vec::new();}
    fn fill(width:usize,blocked:&[u16],row:usize,full:u16,used:u16,out:u16,
            tiles:&mut Vec<Domino>,choices:&mut Vec<(u16,Vec<Domino>)>){
        if used==full{choices.push((out,tiles.clone()));return;}
        let col=(!used & full).trailing_zeros() as usize;
        let bit=1u16<<col;
        if col+1<width && used & (bit<<1)==0 {
            tiles.push(Domino{first:(row,col),second:(row,col+1)});
            fill(width,blocked,row,full,used|bit|(bit<<1),out,tiles,choices);
            tiles.pop();
        }
        if row+1<blocked.len() && blocked[row+1]&bit==0 {
            tiles.push(Domino{first:(row,col),second:(row+1,col)});
            fill(width,blocked,row,full,used|bit,out|bit,tiles,choices);
            tiles.pop();
        }
    }
    let mut result=Vec::new();
    fill(width,blocked,row,full,incoming|blocked[row],0,&mut Vec::new(),&mut result);
    result
}

/// Exact row-mask frontier dynamic program. Bit i in a blocked mask is
/// column i. Each row transition is a distinct local domino placement.
/// Invalid dimensions/masks or arithmetic overflow return None.
pub fn count_domino_tilings(width:usize,blocked:&[u16])->Option<DominoCount>{
    board_mask(width,blocked)?;
    let mut states=BTreeMap::from([(0u16,1u128)]);
    let mut profiles=vec![1];
    let mut row_choices=0u64;
    for row in 0..blocked.len(){
        let mut next=BTreeMap::new();
        for (incoming,count) in states{
            for (out,_) in choices(width,blocked,row,incoming){
                row_choices=row_choices.checked_add(1)?;
                let value=next.entry(out).or_insert(0u128);
                *value=value.checked_add(count)?;
            }
        }
        states=next;
        profiles.push(states.len());
    }
    Some(DominoCount{count:states.get(&0).copied().unwrap_or(0),profiles_per_row:profiles,row_choices})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    fn literal_count(w:usize,h:usize,mask:u64,memo:&mut HashMap<u64,u128>)->u128{
        if mask==0{return 1;}
        if let Some(x)=memo.get(&mask){return *x;}
        let i=mask.trailing_zeros() as usize;
        let mut total=0;
        for j in [if i%w+1<w{Some(i+1)}else{None},if i/w+1<h{Some(i+w)}else{None}].into_iter().flatten(){
            if mask&(1u64<<j)!=0{total+=literal_count(w,h,mask&!(1u64<<i)&!(1u64<<j),memo);}
        }
        memo.insert(mask,total);total
    }
    #[test]
    fn domino_counts_match_every_4_by_3_mask_with_literal_cover_oracle(){
        let mut memo=HashMap::new();
        for blocked in 0u64..4096{
            let rows:Vec<_>=(0..3).map(|r|((blocked>>(r*4))&15) as u16).collect();
            let actual=count_domino_tilings(4,&rows).unwrap();
            assert_eq!(actual.count,literal_count(4,3,4095^blocked,&mut memo));
        }
    }
    #[test]
    fn domino_count_handles_boundaries_and_large_exact_rectangle(){
        assert_eq!(count_domino_tilings(4,&[]).unwrap().count,1);
        assert_eq!(count_domino_tilings(2,&[0,0]).unwrap().count,2);
        assert_eq!(count_domino_tilings(3,&[0,0,0]).unwrap().count,0);
        assert_eq!(count_domino_tilings(3,&[7,7]).unwrap().count,1);
        assert_eq!(count_domino_tilings(8,&[0;8]).unwrap().count,12_988_816);
        assert_eq!(count_domino_tilings(10,&[0;20]).unwrap().count,289415868852204573601981u128);
        assert!(count_domino_tilings(0,&[0]).is_none());
        assert!(count_domino_tilings(3,&[8]).is_none());
        assert!(count_domino_tilings(11,&[0]).is_none());
        assert!(count_domino_tilings(10,&[0;21]).is_none());
    }
}

/// Independently verify exact coverage by unit horizontal or vertical
/// dominoes without invoking the frontier DP or rank enumeration.
pub fn verify_domino_tiling(width:usize,blocked:&[u16],tiles:&[Domino])->bool{
    if board_mask(width,blocked).is_none(){return false;}
    let mut covered:Vec<bool>=(0..blocked.len()).flat_map(|r|
        (0..width).map(move |c|blocked[r]&(1u16<<c)!=0)).collect();
    for tile in tiles {
        let (a,b)= (tile.first,tile.second);
        if a.0>=blocked.len()||a.1>=width||b.0>=blocked.len()||b.1>=width||
           a.0.abs_diff(b.0)+a.1.abs_diff(b.1)!=1 {return false;}
        let i=a.0*width+a.1;let j=b.0*width+b.1;
        if covered[i]||covered[j]{return false;}
        covered[i]=true;covered[j]=true;
    }
    covered.into_iter().all(|x|x)
}

fn suffix_count(width:usize,blocked:&[u16],row:usize,incoming:u16,
                memo:&mut BTreeMap<(usize,u16),u128>)->Option<u128>{
    if row==blocked.len(){return Some(u128::from(incoming==0));}
    if let Some(&n)=memo.get(&(row,incoming)){return Some(n);}
    let mut count=0u128;
    for (out,_) in choices(width,blocked,row,incoming){
        count=count.checked_add(suffix_count(width,blocked,row+1,out,memo)?)?;
    }
    memo.insert((row,incoming),count);
    Some(count)
}

/// Canonical zero-based rank traversal: lowest free cell first, horizontal
/// branch before vertical, row by row. Skip exact suffix counts, without
/// enumerating preceding tilings.
pub fn unrank_domino_tiling(width:usize,blocked:&[u16],mut rank:u128)->Option<Vec<Domino>>{
    board_mask(width,blocked)?;
    let mut memo=BTreeMap::new();
    if rank>=suffix_count(width,blocked,0,0,&mut memo)?{return None;}
    let mut incoming=0u16;
    let mut tiles=Vec::new();
    for row in 0..blocked.len(){
        let mut chosen=None;
        for (out,local) in choices(width,blocked,row,incoming){
            let n=suffix_count(width,blocked,row+1,out,&mut memo)?;
            if rank>=n{rank-=n;}else{chosen=Some((out,local));break;}
        }
        let (out,mut local)=chosen?;
        tiles.append(&mut local);
        incoming=out;
    }
    if incoming!=0||rank!=0||!verify_domino_tiling(width,blocked,&tiles){return None;}
    Some(tiles)
}

/// Calculate the canonical rank, independent of the supplied tile order
/// or endpoint orientation. Invalid coverage is rejected before counting.
pub fn rank_domino_tiling(width:usize,blocked:&[u16],tiles:&[Domino])->Option<u128>{
    if !verify_domino_tiling(width,blocked,tiles){return None;}
    let mut by_row=vec![Vec::new();blocked.len()];
    for tile in tiles{
        let (first,second)=if tile.first<=tile.second{(tile.first,tile.second)}
                           else{(tile.second,tile.first)};
        by_row[first.0].push(Domino{first,second});
    }
    for row in &mut by_row{row.sort_by_key(|t|(t.first,t.second));}
    let mut memo=BTreeMap::new();
    let (mut incoming,mut rank)=(0u16,0u128);
    for row in 0..blocked.len(){
        let mut chosen=None;
        for (out,local) in choices(width,blocked,row,incoming){
            let n=suffix_count(width,blocked,row+1,out,&mut memo)?;
            if local==by_row[row]{if n==0{return None;}chosen=Some(out);break;}
            rank=rank.checked_add(n)?;
        }
        incoming=chosen?;
    }
    if incoming!=0{return None;}
    Some(rank)
}

#[cfg(test)]
mod rank_tests{
    use super::*;
    fn literal(w:usize,h:usize,mask:u64,tiles:&mut Vec<Domino>,all:&mut Vec<Vec<Domino>>){
        if mask==0{all.push(tiles.clone());return;}
        let i=mask.trailing_zeros() as usize;
        for j in [if i%w+1<w{Some(i+1)}else{None},if i/w+1<h{Some(i+w)}else{None}].into_iter().flatten(){
            if mask&(1u64<<j)!=0{
                tiles.push(Domino{first:(i/w,i%w),second:(j/w,j%w)});
                literal(w,h,mask&!(1u64<<i)&!(1u64<<j),tiles,all);
                tiles.pop();
            }
        }
    }
    #[test]
    fn domino_rank_unrank_matches_every_literal_4_by_3_cover(){
        let mut total=0usize;
        for blocked in 0u64..4096{
            let rows:Vec<_>=(0..3).map(|r|((blocked>>(r*4))&15) as u16).collect();
            let mut all=Vec::new();
            literal(4,3,4095^blocked,&mut Vec::new(),&mut all);
            total+=all.len();
            for (rank,tiles) in all.iter().enumerate(){
                let actual=unrank_domino_tiling(4,&rows,rank as u128).unwrap();
                assert_eq!(&actual,tiles);
                assert_eq!(rank_domino_tiling(4,&rows,&actual),Some(rank as u128));
                assert!(verify_domino_tiling(4,&rows,&actual));
            }
            assert!(unrank_domino_tiling(4,&rows,all.len() as u128).is_none());
        }
        assert_eq!(total,823);
    }
    #[test]
    fn domino_rank_large_last_and_permutation_replay(){
        let rows=[0;20];
        let count=count_domino_tilings(10,&rows).unwrap().count;
        for rank in [0,1,count/2,count-1]{
            let mut tiles=unrank_domino_tiling(10,&rows,rank).unwrap();
            assert!(verify_domino_tiling(10,&rows,&tiles));
            tiles.reverse();
            for tile in &mut tiles{std::mem::swap(&mut tile.first,&mut tile.second);}
            assert_eq!(rank_domino_tiling(10,&rows,&tiles),Some(rank));
            tiles.pop();
            assert_eq!(rank_domino_tiling(10,&rows,&tiles),None);
        }
        assert!(unrank_domino_tiling(10,&rows,count).is_none());
        assert_eq!(rank_domino_tiling(3,&[7,7],&[]),Some(0));
    }
}

/// Detached count and optional canonical rank witness for an abstract board.
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct DominoCertificate {
    pub width:usize,
    pub blocked:Vec<u16>,
    pub count:u128,
    pub rank:Option<u128>,
    pub tiles:Vec<Domino>,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum DominoReplay {
    Verified{states:u64},
    Unknown{states:u64},
    Rejected,
}

pub fn make_domino_certificate(width:usize,blocked:&[u16],rank:Option<u128>)->Option<DominoCertificate>{
    let count=count_domino_tilings(width,blocked)?.count;
    let tiles=match rank{None=>Vec::new(),Some(r)=>unrank_domino_tiling(width,blocked,r)?};
    Some(DominoCertificate{width,blocked:blocked.to_vec(),count,rank,tiles})
}

// Independent cell-by-cell frontier oracle. Mask bit k represents occupancy
// at current cell + k. Unlike the producer, this never enumerates whole-row
// placement combinations, and does not call choices or suffix_count.
struct CellReplay<'a>{
    width:usize,
    blocked:&'a [u16],
    memo:BTreeMap<(usize,u16),u128>,
    budget:u64,
    states:u64,
}

impl CellReplay<'_>{
    fn blocked_at(&self,i:usize)->bool{
        self.blocked[i/self.width]&(1u16<<(i%self.width))!=0
    }
    fn length(&self)->usize{self.width*self.blocked.len()}
    fn horizontal(&self,i:usize,mask:u16)->bool{
        i%self.width+1<self.width && mask&2==0 && !self.blocked_at(i+1)
    }
    fn vertical(&self,i:usize)->bool{
        i+self.width<self.length() && !self.blocked_at(i+self.width)
    }
    fn count(&mut self,i:usize,mask:u16)->Result<u128,DominoReplay>{
        if i==self.length(){return Ok(if mask==0{1}else{0});}
        if let Some(&v)=self.memo.get(&(i,mask)){return Ok(v);}
        if self.states==self.budget{return Err(DominoReplay::Unknown{states:self.states});}
        self.states+=1;
        let blocked=self.blocked_at(i);
        let occupied=mask&1!=0;
        let value=if blocked&&occupied{0}
            else if blocked||occupied{self.count(i+1,mask>>1)?}
            else {
                let horizontal=if self.horizontal(i,mask){
                    self.count(i+1,(mask|2)>>1)?
                }else{0};
                let vertical=if self.vertical(i){
                    self.count(i+1,(mask|(1u16<<self.width))>>1)?
                }else{0};
                horizontal.checked_add(vertical).ok_or(DominoReplay::Rejected)?
            };
        self.memo.insert((i,mask),value);
        Ok(value)
    }
    fn rank(&mut self,tiles:&[Domino])->Result<u128,DominoReplay>{
        let mut start=vec![None;self.length()];
        for tile in tiles{
            let i=tile.first.0*self.width+tile.first.1;
            start[i]=Some(tile.first.0==tile.second.0);
        }
        let mut mask=0u16;
        let mut rank=0u128;
        for i in 0..self.length(){
            if self.blocked_at(i)||mask&1!=0{mask>>=1;continue;}
            let horizontal=start[i].ok_or(DominoReplay::Rejected)?;
            if horizontal{
                if !self.horizontal(i,mask){return Err(DominoReplay::Rejected);}
                mask=(mask|2)>>1;
            }else{
                if !self.vertical(i){return Err(DominoReplay::Rejected);}
                if self.horizontal(i,mask){
                    let earlier=self.count(i+1,(mask|2)>>1)?;
                    rank=rank.checked_add(earlier).ok_or(DominoReplay::Rejected)?;
                }
                mask=(mask|(1u16<<self.width))>>1;
            }
        }
        if mask!=0{return Err(DominoReplay::Rejected);}
        Ok(rank)
    }
}

fn canonical_tiles(tiles:&[Domino])->bool{
    tiles.iter().all(|t|t.first<t.second)&&
        tiles.windows(2).all(|w| (w[0].first,w[0].second)<(w[1].first,w[1].second))
}

/// Independent replay, with budget measured in new cell frontier states.
/// An unknown status is never accepted as a proof.
pub fn verify_domino_certificate(width:usize,blocked:&[u16],claim:&DominoCertificate,budget:u64)
    ->DominoReplay{
    if board_mask(width,blocked).is_none()||claim.width!=width||claim.blocked.as_slice()!=blocked{
        return DominoReplay::Rejected;
    }
    if claim.rank.is_none()&&!claim.tiles.is_empty(){return DominoReplay::Rejected;}
    if claim.rank.is_some()&&(!canonical_tiles(&claim.tiles)||
       !verify_domino_tiling(width,blocked,&claim.tiles)){return DominoReplay::Rejected;}
    let mut replay=CellReplay{width,blocked,memo:BTreeMap::new(),budget,states:0};
    let exact=match replay.count(0,0){Ok(n)=>n,Err(out)=>return out};
    if exact!=claim.count{return DominoReplay::Rejected;}
    if let Some(rank)=claim.rank{
        if rank>=exact{return DominoReplay::Rejected;}
        match replay.rank(&claim.tiles){
            Ok(value) if value==rank=>{},
            Ok(_)=>return DominoReplay::Rejected,
            Err(out)=>return out,
        }
    }
    DominoReplay::Verified{states:replay.states}
}

/// Canonical bounded text encoding. This is only a mathematical claim
/// until independent replay verifies source and contents.
impl DominoCertificate {
    pub fn encode(&self)->String{
        use std::fmt::Write;
        let mut out=String::from("DOMINO-STUDY 1\n");
        writeln!(&mut out,"board {} {}",self.width,self.blocked.len()).unwrap();
        for row in &self.blocked{writeln!(&mut out,"{row}").unwrap();}
        writeln!(&mut out,"count {}",self.count).unwrap();
        let rank=self.rank.map(|r|r.to_string()).unwrap_or_else(||"-".into());
        writeln!(&mut out,"rank {rank}").unwrap();
        writeln!(&mut out,"tiles {}",self.tiles.len()).unwrap();
        for t in &self.tiles{writeln!(&mut out,"{} {} {} {}",t.first.0,t.first.1,t.second.0,t.second.1).unwrap();}
        out.push_str("end\n");out
    }

    pub fn decode(text:&str)->Option<Self>{
        if text.len()>65536{return None;}
        let mut it=text.split_ascii_whitespace();
        fn value<T:std::str::FromStr>(it:&mut std::str::SplitAsciiWhitespace<'_>)->Option<T>{
            it.next()?.parse().ok()
        }
        if it.next()? !="DOMINO-STUDY"||it.next()? !="1"||it.next()? !="board"{return None;}
        let width:usize=value(&mut it)?;
        let height:usize=value(&mut it)?;
        if !(1..=MAX_WIDTH).contains(&width)||height>MAX_HEIGHT{return None;}
        let mut blocked=Vec::with_capacity(height);
        for _ in 0..height{blocked.push(value(&mut it)?);}
        board_mask(width,&blocked)?;
        if it.next()? !="count"{return None;}
        let count=value(&mut it)?;
        if it.next()? !="rank"{return None;}
        let rank_text=it.next()?;
        let rank=if rank_text=="-"{None}else{Some(rank_text.parse().ok()?)};
        if it.next()? !="tiles"{return None;}
        let n:usize=value(&mut it)?;
        if n>width*height/2{return None;}
        let mut tiles=Vec::with_capacity(n);
        for _ in 0..n{tiles.push(Domino{first:(value(&mut it)?,value(&mut it)?),
            second:(value(&mut it)?,value(&mut it)?)});}
        if it.next()? !="end"||it.next().is_some()||!canonical_tiles(&tiles){return None;}
        let result=Self{width,blocked,count,rank,tiles};
        if result.encode()==text{Some(result)}else{None}
    }
}

#[cfg(test)]
mod detached_tests{
    use super::*;
    #[test]
    fn domino_detached_count_and_rank_replay_all_small_masks(){
        for blocked in 0u16..4096{
            let rows:Vec<_>=(0..3).map(|r|(blocked>>(4*r))&15).collect();
            let c=make_domino_certificate(4,&rows,None).unwrap();
            let parsed=DominoCertificate::decode(&c.encode()).unwrap();
            let DominoReplay::Verified{states}=verify_domino_certificate(4,&rows,&parsed,100000) else{panic!()};
            assert_eq!(verify_domino_certificate(4,&rows,&parsed,states-1),DominoReplay::Unknown{states:states-1});
            if c.count>0{
                for rank in [0,c.count-1]{
                    let c=make_domino_certificate(4,&rows,Some(rank)).unwrap();
                    let decoded=DominoCertificate::decode(&c.encode()).unwrap();
                    assert!(matches!(verify_domino_certificate(4,&rows,&decoded,100000),DominoReplay::Verified{..}));
                }
            }
        }
    }
    #[test]
    fn domino_detached_hard_rank_and_tampering(){
        let rows=[0;20];
        let rank=289415868852204573601981u128-1;
        let c=make_domino_certificate(10,&rows,Some(rank)).unwrap();
        let decoded=DominoCertificate::decode(&c.encode()).unwrap();
        let DominoReplay::Verified{states}=verify_domino_certificate(10,&rows,&decoded,1_000_000) else{panic!()};
        assert_eq!(states,44559);
        assert_eq!(verify_domino_certificate(10,&rows,&decoded,states-1),DominoReplay::Unknown{states:states-1});
        for mode in 0..4{
            let mut bad=c.clone();
            match mode{0=>bad.count+=1,1=>bad.rank=Some(rank-1),2=>bad.blocked[0]=1,_=>{bad.tiles.pop();}}
            assert_eq!(verify_domino_certificate(10,&rows,&bad,1_000_000),DominoReplay::Rejected);
        }
        assert!(DominoCertificate::decode(&c.encode().trim_end()).is_none());
        assert!(DominoCertificate::decode(&c.encode().replace("board 10","board 010")).is_none());
    }
}

/// Exact support count for a particular adjacent-cell domino in the full
/// tiling family. Zero means impossible; total (when nonzero) means forced.
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct DominoEdgeSupport {
    pub first:(usize,usize),
    pub second:(usize,usize),
    pub count:u128,
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct DominoSupport {
    pub total:u128,
    pub edges:Vec<DominoEdgeSupport>,
}

/// Compute every edge's exact inclusion count in one forward/backward
/// profile traversal, rather than enumerating complete tilings or solving
/// a new full counting problem for every candidate edge.
pub fn domino_support_counts(width:usize,blocked:&[u16])->Option<DominoSupport>{
    board_mask(width,blocked)?;
    let mut memo=BTreeMap::new();
    let total=suffix_count(width,blocked,0,0,&mut memo)?;
    let mut support=BTreeMap::new();
    for r in 0..blocked.len(){
        for c in 0..width{
            if blocked[r]&(1u16<<c)!=0{continue;}
            if c+1<width&&blocked[r]&(1u16<<(c+1))==0{
                support.insert(((r,c),(r,c+1)),0u128);
            }
            if r+1<blocked.len()&&blocked[r+1]&(1u16<<c)==0{
                support.insert(((r,c),(r+1,c)),0u128);
            }
        }
    }
    let mut front=BTreeMap::from([(0u16,1u128)]);
    for row in 0..blocked.len(){
        let mut next=BTreeMap::new();
        for (incoming,prefix_count) in front{
            for(out,tiles) in choices(width,blocked,row,incoming){
                let suffix=suffix_count(width,blocked,row+1,out,&mut memo)?;
                if suffix==0{continue;}
                let through=prefix_count.checked_mul(suffix)?;
                for t in tiles{
                    let existing=support.get_mut(&(t.first,t.second))?;
                    *existing=existing.checked_add(through)?;
                }
                let n=next.entry(out).or_insert(0u128);
                *n=n.checked_add(prefix_count)?;
            }
        }
        front=next;
    }
    let edges=support.into_iter().map(|((first,second),count)|DominoEdgeSupport{first,second,count}).collect();
    Some(DominoSupport{total,edges})
}

#[cfg(test)]
mod support_tests{
    use super::*;
    type Key=((usize,usize),(usize,usize));
    fn literal(w:usize,h:usize,mask:u64,tiles:&mut Vec<Key>,counts:&mut BTreeMap<Key,u128>)->u128{
        if mask==0{
            for &tile in tiles.iter(){*counts.entry(tile).or_default()+=1;}
            return 1;
        }
        let i=mask.trailing_zeros()as usize;
        let mut total=0;
        for j in [if i%w+1<w{Some(i+1)}else{None},if i/w+1<h{Some(i+w)}else{None}].into_iter().flatten(){
            if mask&(1u64<<j)!=0{
                tiles.push(((i/w,i%w),(j/w,j%w)));
                total+=literal(w,h,mask&!(1u64<<i)&!(1u64<<j),tiles,counts);
                tiles.pop();
            }
        }
        total
    }
    #[test]
    fn domino_support_counts_match_literal_cover_incidence_all_4096_masks(){
        let mut incidences=0u128;
        for mask in 0u64..4096{
            let rows:Vec<_>=(0..3).map(|r|((mask>>(4*r))&15)as u16).collect();
            let report=domino_support_counts(4,&rows).unwrap();
            let mut oracle=BTreeMap::new();
            let total=literal(4,3,4095^mask,&mut Vec::new(),&mut oracle);
            assert_eq!(report.total,total);
            let positive:BTreeMap<_,_>=report.edges.iter().filter(|e|e.count!=0)
                .map(|e|((e.first,e.second),e.count)).collect();
            assert_eq!(positive,oracle);
            incidences+=positive.values().sum::<u128>();
            // Include each feasible zero-support local edge, not just observed ones.
            let available=4095^mask;
            let expected=(0..12).filter(|&i|available&(1<<i)!=0).map(|i|
                usize::from(i%4<3&&available&(1<<(i+1))!=0)+
                usize::from(i/4<2&&available&(1<<(i+4))!=0)).sum::<usize>();
            assert_eq!(report.edges.len(),expected);
        }
        assert_eq!(incidences,2911);
    }
    #[test]
    fn domino_support_conserves_hard_board_incidence_and_forced_edges(){
        let forced=domino_support_counts(4,&[0]).unwrap();
        assert_eq!(forced.total,1);
        assert_eq!(forced.edges.iter().map(|e|e.count).collect::<Vec<_>>(),vec![1,0,1]);
        let report=domino_support_counts(10,&[0;20]).unwrap();
        assert_eq!(report.total,289415868852204573601981);
        assert_eq!(report.edges.len(),370);
        let counts:BTreeMap<_,_>=report.edges.iter().map(|e|((e.first,e.second),e.count)).collect();
        let mut incident=vec![0u128;200];
        for e in &report.edges{
            incident[e.first.0*10+e.first.1]+=e.count;
            incident[e.second.0*10+e.second.1]+=e.count;
            let a=(e.first.0,9-e.first.1);let b=(e.second.0,9-e.second.1);
            assert_eq!(counts[&if a<=b{(a,b)}else{(b,a)}],e.count);
        }
        assert!(incident.iter().all(|&n|n==report.total));
        assert_eq!(report.edges.iter().map(|e|e.count).sum::<u128>(),report.total*100);
        for key in [((0,0),(0,1)),((9,4),(10,4))]{
            let mut blocked=[0u16;20];
            blocked[key.0.0]|=1<<key.0.1;blocked[key.1.0]|=1<<key.1.1;
            assert_eq!(counts[&key],count_domino_tilings(10,&blocked).unwrap().count);
        }
    }
}
