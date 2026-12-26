use crate::{gerber, kicad, model::*};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};
fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
fn fabrication(p: &Path) -> bool {
    let ext = extension(p);
    matches!(
        ext.as_str(),
        "gtl" | "gbl" | "gm1" | "gko" | "ger" | "gbr" | "drl" | "xln" | "gbrjob" | "pho"
    ) || ext
        .strip_prefix('g')
        .is_some_and(|x| x.parse::<u8>().is_ok())
}
const MAX: u64 = 96 * 1024 * 1024;
fn read(r: impl Read, budget: &mut u64) -> Result<String> {
    let mut s = String::new();
    r.take(*budget + 1).read_to_string(&mut s)?;
    ensure!(s.len() as u64 <= *budget, "Dữ liệu vượt 96 MiB");
    *budget -= s.len() as u64;
    Ok(s)
}
pub fn load(p: &Path) -> Result<Board> {
    let p = p.canonicalize().context("Không tìm thấy file")?;
    let mut hash = Sha256::new();
    let mut budget = MAX;
    let mut b = if matches!(
        extension(&p).as_str(),
        "kicad_pcb" | "kicad_sch" | "kicad_pro"
    ) {
        let path = p.with_extension("kicad_pcb");
        let text = read(
            fs::File::open(&path).context("Cần .kicad_pcb cùng tên để định vị trên bo")?,
            &mut budget,
        )?;
        hash.update(text.as_bytes());
        let mut b = kicad::pcb(&text)?;
        let sch = path.with_extension("kicad_sch");
        if sch.exists() {
            if let Err(e) = kicad::supplement(&mut b, &sch) {
                b.warn(&format!("Không bổ sung được tên chân schematic ({e})"))
            }
        }
        b
    } else {
        let mut files = vec![];
        if extension(&p) == "zip" {
            let mut z = zip::ZipArchive::new(fs::File::open(&p)?)?;
            ensure!(z.len() <= 2048, "ZIP quá nhiều file");
            for i in 0..z.len() {
                let f = z.by_index(i)?;
                let Some(name) = f.enclosed_name() else {
                    continue;
                };
                if !f.is_file() || !fabrication(&name) {
                    continue;
                }
                files.push((name.to_string_lossy().to_lowercase(), read(f, &mut budget)?))
            }
        } else {
            let dir = if p.is_dir() {
                p.as_path()
            } else {
                p.parent().context("Thiếu thư mục Gerber")?
            };
            for path in fs::read_dir(dir)? {
                let f = path?;
                let file = f.path();
                if f.file_type()?.is_file() && fabrication(&file) {
                    files.push((
                        f.file_name().to_string_lossy().to_lowercase(),
                        read(fs::File::open(file)?, &mut budget)?,
                    ))
                }
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (k, v) in &files {
            hash.update(k);
            hash.update([0]);
            hash.update(v)
        }
        gerber::parse(&files)?
    };
    b.name = p
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    b.digest = format!("{:x}", hash.finalize());
    b.finish()?;
    Ok(b)
}
