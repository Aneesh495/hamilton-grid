use std::io::Write;
use std::path::{Path,PathBuf};
use std::process::{Command,Output,Stdio};

fn run(binary:&Path,args:&[&str],input:&str)->Output{
    let mut child=Command::new(binary).args(args).stdin(Stdio::piped())
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn domino_actual_offline_cli_entrypoint(){
    let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let temp=std::env::temp_dir().join(format!("hamilton-domino-{}",std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    struct Clean(PathBuf);
    impl Drop for Clean{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let _clean=Clean(temp.clone());
    let binary=temp.join(format!("domino-study{}",std::env::consts::EXE_SUFFIX));
    let compiled=Command::new("rustc").arg("--edition=2021").arg("-O")
        .arg(root.join("studies/domino/main.rs")).arg("-o").arg(&binary).output().unwrap();
    assert!(compiled.status.success(),"{}",String::from_utf8_lossy(&compiled.stderr));
    let board="4 3\n0\n0\n0\n";
    let count=run(&binary,&["count"],board);
    assert!(count.status.success());
    assert!(String::from_utf8_lossy(&count.stdout).contains("count 11\n"));
    let made=run(&binary,&["rank","10"],board);
    assert!(made.status.success(),"{}",String::from_utf8_lossy(&made.stderr));
    let cert=temp.join("proof.txt");std::fs::write(&cert,&made.stdout).unwrap();
    let path=cert.to_str().unwrap();
    let verified=run(&binary,&["verify",path,"100000"],board);
    assert!(verified.status.success(),"{}",String::from_utf8_lossy(&verified.stderr));
    assert!(String::from_utf8_lossy(&verified.stdout).starts_with("VERIFIED "));
    let unknown=run(&binary,&["verify",path,"0"],board);
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).starts_with("UNKNOWN "));
    assert!(!run(&binary,&["verify",path,"100000"],"4 3\n0\n1\n0\n").status.success());
    assert!(!run(&binary,&["rank","11"],board).status.success());
    let bad=String::from_utf8(made.stdout).unwrap().replace("count 11","count 12");
    std::fs::write(&cert,bad).unwrap();
    assert!(!run(&binary,&["verify",path,"100000"],board).status.success());
    assert!(!run(&binary,&["count"],"4 3 0 0 16").status.success());
    let support=run(&binary,&["support"],"4 1\n0\n");
    assert!(support.status.success());
    assert_eq!(String::from_utf8(support.stdout).unwrap(),
               "DOMINO-SUPPORT 1\ntotal 1\n0 0 0 1 1\n0 1 0 2 0\n0 2 0 3 1\n");
}

#[test]
fn domino_isolated_source_reproducible_acceptance(){
    let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output=Command::new("python3").arg(root.join("studies/domino/acceptance.py"))
        .current_dir(&root).output().unwrap();
    assert!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
    let evidence=String::from_utf8(output.stdout).unwrap();
    assert!(evidence.contains("DOMINO ISOLATED SOURCE: identical archive, relocated native suite and CLI passed"));
    println!("{evidence}");
}
