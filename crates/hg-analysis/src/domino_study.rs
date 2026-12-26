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
