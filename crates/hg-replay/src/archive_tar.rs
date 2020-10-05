//! Pure-Rust deterministic USTAR `.tar` archive builder for packaging
//! redistributable acceptance evidence bundles without platform tar variance.

use std::fs;
use std::path::Path;

pub fn create_deterministic_tar(src_dir: &Path, out_tar: &Path) -> Result<usize, String> {
    let mut files = Vec::new();
    collect_sorted(src_dir, src_dir, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut archive = Vec::new();
    for (rel_path, full_path) in &files {
        let data = fs::read(full_path)
            .map_err(|e| format!("tar read {}: {}", full_path.display(), e))?;
        write_ustar_entry(&mut archive, rel_path, &data)?;
    }
    // Two 512-byte zero blocks terminate a USTAR archive
    archive.resize(archive.len() + 1024, 0);
    crate::format::write_atomic_bytes(out_tar, &archive)?;
    Ok(files.len())
}

fn collect_sorted(
    root: &Path,
    cur: &Path,
    out: &mut Vec<(String, std::path::PathBuf)>,
) -> Result<(), String> {
    for entry in fs::read_dir(cur).map_err(|e| format!("readdir {}: {}", cur.display(), e))? {
        let entry = entry.map_err(|e| format!("entry error: {}", e))?;
        let p = entry.path();
        if p.is_dir() {
            collect_sorted(root, &p, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| format!("{}", e))?
                .to_string_lossy()
                .replace('\\', "/");
            if rel.ends_with(".tmp") {
                continue;
            }
            out.push((rel, p));
        }
    }
    Ok(())
}

fn write_ustar_entry(out: &mut Vec<u8>, rel_path: &str, data: &[u8]) -> Result<(), String> {
    if rel_path.len() > 255 {
        return Err(format!("tar path too long: {}", rel_path));
    }
    let mut hdr = [0u8; 512];
    let (prefix, name) = if rel_path.len() <= 100 {
        ("", rel_path)
    } else if let Some(pos) = rel_path.rfind('/') {
        let p = &rel_path[..pos];
        let n = &rel_path[pos + 1..];
        if p.len() > 155 || n.len() > 100 {
            return Err(format!("tar path exceeds USTAR prefix/name bounds: {}", rel_path));
        }
        (p, n)
    } else {
        return Err(format!("tar filename exceeds 100 chars: {}", rel_path));
    };

    hdr[..name.len()].copy_from_slice(name.as_bytes());
    write_octal(&mut hdr[100..108], 0o644);
    write_octal(&mut hdr[108..116], 0);
    write_octal(&mut hdr[116..124], 0);
    write_octal(&mut hdr[124..136], data.len() as u64);
    write_octal(&mut hdr[136..148], 1_700_000_000); // deterministic mtime
    hdr[148..156].fill(b' ');
    hdr[156] = b'0'; // regular file
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");
    if !prefix.is_empty() {
        hdr[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
    }

    let cksum: u32 = hdr.iter().map(|&b| b as u32).sum();
    let cksum_str = format!("{:06o}\0 ", cksum);
    hdr[148..156].copy_from_slice(cksum_str.as_bytes());

    out.extend_from_slice(&hdr);
    out.extend_from_slice(data);
    let rem = data.len() % 512;
    if rem != 0 {
        out.resize(out.len() + (512 - rem), 0);
    }
    Ok(())
}

fn write_octal(dst: &mut [u8], val: u64) {
    let width = dst.len() - 1;
    let s = format!("{:0width$o}", val, width = width);
    let bytes = s.as_bytes();
    let copy_len = bytes.len().min(width);
    dst[..copy_len].copy_from_slice(&bytes[bytes.len() - copy_len..]);
    dst[width] = 0;
}
