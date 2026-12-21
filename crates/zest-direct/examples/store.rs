//! Measure a local store including the digest. Excludes network and process startup.
#![forbid(unsafe_code)]
use std::{fs, io::Write, time::Instant};
fn main() -> std::io::Result<()> {
    for seed in 0..12 {
        let size = match seed {
            0 => 0,
            11 => 16_777_216,
            _ => seed * 65537,
        };
        let data: Vec<u8> = (0..size).map(|i| (i * 31 + seed) as u8).collect();
        let dir = std::env::temp_dir();
        let file = dir.join(format!("zd-bench-{}-{seed}", std::process::id()));
        let part = file.with_extension("part");
        let start = Instant::now();
        let mut f = fs::File::create_new(&part)?;
        zest_direct::stream(&mut data.as_slice(), &mut f, data.len() as u64)?;
        f.flush()?;
        drop(f);
        fs::rename(&part, &file)?;
        let elapsed = start.elapsed();
        assert_eq!(fs::read(&file)?, data);
        fs::remove_file(&file)?;
        if seed == 11 {
            println!("{}", elapsed.as_secs_f64() * 1000.0);
        }
    }
    Ok(())
}
