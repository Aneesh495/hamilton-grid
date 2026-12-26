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
