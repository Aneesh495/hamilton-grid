//! Offline abstract domino tiling study; no simulation or routing code.
#[path="../../crates/hg-analysis/src/domino_study.rs"]
mod domino_study;
use domino_study::{DominoCertificate,DominoReplay,domino_support_counts,make_domino_certificate,verify_domino_certificate};
use std::io::{self,Read};

fn bounded(reader:impl Read)->Result<String,String>{
    let mut bytes=Vec::new();
    reader.take(65537).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>65536{return Err("study input too large".into());}
    String::from_utf8(bytes).map_err(|_|"expected UTF-8".into())
}

fn board(text:&str)->Result<(usize,Vec<u16>),String>{
    let mut fields=text.split_ascii_whitespace();
    let w=fields.next().and_then(|s|s.parse::<usize>().ok()).ok_or("missing width")?;
    let h=fields.next().and_then(|s|s.parse::<usize>().ok()).ok_or("missing height")?;
    if !(1..=10).contains(&w)||h>20{return Err("invalid dimensions".into());}
    let mut blocked=Vec::with_capacity(h);
    for _ in 0..h{
        let row=fields.next().and_then(|s|s.parse::<u16>().ok()).ok_or("invalid row mask")?;
        if row>=(1u16<<w){return Err("row mask exceeds width".into());}
        blocked.push(row);
    }
    if fields.next().is_some(){return Err("extra row data".into());}
    Ok((w,blocked))
}

fn run()->Result<(),String>{
    let args:Vec<String>=std::env::args().skip(1).collect();
    let usage="usage: domino-study count | rank R | support | verify CERTIFICATE BUDGET (board via stdin)";
    match args.as_slice(){
        [mode] if mode=="count"=>{
            let (w,rows)=board(&bounded(io::stdin().lock())?)?;
            let cert=make_domino_certificate(w,&rows,None).ok_or("invalid board")?;
            print!("{}",cert.encode());Ok(())
        }
        [mode] if mode=="support"=>{
            let (w,rows)=board(&bounded(io::stdin().lock())?)?;
            let report=domino_support_counts(w,&rows).ok_or("invalid board")?;
            println!("DOMINO-SUPPORT 1");
            println!("total {}",report.total);
            for e in report.edges{println!("{} {} {} {} {}",e.first.0,e.first.1,e.second.0,e.second.1,e.count);}
            Ok(())
        }
        [mode,rank] if mode=="rank"=>{
            let rank=rank.parse::<u128>().map_err(|_|"invalid rank")?;
            let (w,rows)=board(&bounded(io::stdin().lock())?)?;
            let cert=make_domino_certificate(w,&rows,Some(rank)).ok_or("rank outside tiling count")?;
            print!("{}",cert.encode());Ok(())
        }
        [mode,path,budget] if mode=="verify"=>{
            let budget=budget.parse::<u64>().map_err(|_|"invalid budget")?;
            let (w,rows)=board(&bounded(io::stdin().lock())?)?;
            let file=std::fs::File::open(path).map_err(|e|e.to_string())?;
            let cert=DominoCertificate::decode(&bounded(file)?).ok_or("invalid canonical certificate")?;
            match verify_domino_certificate(w,&rows,&cert,budget){
                DominoReplay::Verified{states}=>{println!("VERIFIED {states}");Ok(())}
                DominoReplay::Unknown{states}=>Err(format!("UNKNOWN {states}")),
                DominoReplay::Rejected=>Err("REJECTED".into())
            }
        }
        _=>Err(usage.into())
    }
}

fn main(){if let Err(e)=run(){eprintln!("{e}");std::process::exit(1);}}
