use super::*;
use fs::File;
use parallel::Plan;
pub struct Stage {
    pub files: Vec<File>,
    parts: Vec<PathBuf>,
    mask: PathBuf,
    keep: bool,
}
impl Drop for Stage {
    fn drop(&mut self) {
        self.files.clear();
        if !self.keep {
            for p in &self.parts {
                let _ = fs::remove_file(p);
            }
        }
    }
}
impl Stage {
    pub fn previous(dir: &Path, o: &Offer) -> io::Result<Option<usize>> {
        let id = blake3::hash(&serde_json::to_vec(o)?).to_hex();
        let path = dir.join(format!(".{id}.zestpart"));
        if !path.try_exists()? {
            return Ok(None);
        }
        let mut f = File::open(path)?;
        use std::io::{Seek, SeekFrom};
        let mut footer = [0; 8];
        if f.metadata()?.len() >= 8 {
            f.seek(SeekFrom::End(-8))?;
            f.read_exact(&mut footer)?;
            if &footer[..4] == b"ZDC1" {
                let n = u32::from_le_bytes(footer[4..].try_into().unwrap()) as usize;
                if tuning::CHUNKS.contains(&n) {
                    return Ok(Some(n));
                }
            }
        }
        Ok(Some(frame::CHUNK))
    }
    pub fn open(dir: &Path, o: &Offer, plan: &Plan, external: Vec<File>) -> io::Result<Self> {
        let id = blake3::hash(&serde_json::to_vec(o)?).to_hex();
        let mut st = Self {
            files: external,
            parts: vec![],
            mask: dir.join(format!(".{id}.zestpart")),
            keep: false,
        };
        fs::create_dir_all(dir)?;
        let resume = if st.mask.try_exists()? {
            let mut b = vec![0; plan.mask().len()];
            if Self::previous(dir, o)? == Some(plan.chunk) {
                File::open(&st.mask)?.read_exact(&mut b)?;
            }
            plan.load(&b)?;
            fs::remove_file(&st.mask)?;
            true
        } else {
            false
        };
        if !st.files.is_empty() {
            if st.files.len() != o.files.len() {
                return Err(invalid("Invalid output descriptors"));
            }
            for (f, item) in st.files.iter().zip(&o.files) {
                io_positional::allocate(f, item.size)?;
            }
            return Ok(st);
        }
        for (i, item) in o.files.iter().enumerate() {
            let p = dir.join(format!(".{id}-{i}.part"));
            if resume {
                let m = fs::symlink_metadata(&p)?;
                if !m.is_file() || m.len() != item.size {
                    return Err(invalid("Invalid partial file"));
                }
            }
            let f = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(!resume)
                .open(&p)?;
            st.parts.push(p);
            if !resume {
                io_positional::allocate(&f, item.size)?;
            }
            st.files.push(f);
        }
        Ok(st)
    }
    pub fn save(&mut self, plan: &Plan) -> io::Result<()> {
        let bits = plan.mask();
        if bits.iter().any(|&v| v != 0) {
            let mut f = File::create_new(&self.mask)?;
            f.write_all(&bits)?;
            if plan.chunk != frame::CHUNK {
                f.write_all(b"ZDC1")?;
                f.write_all(&(plan.chunk as u32).to_le_bytes())?;
            }
            self.keep = true;
        }
        Ok(())
    }
    #[cfg(any(not(target_os = "android"), test))]
    pub fn commit(mut self, dir: &Path, o: &Offer) -> io::Result<Vec<PathBuf>> {
        self.files.clear();
        if self.parts.is_empty() {
            return Ok(o.files.iter().map(|i| dir.join(&i.name)).collect());
        }
        let mut paths = vec![];
        for (p, item) in self.parts.iter().zip(&o.files) {
            for i in 0..10000 {
                let dest = if i == 0 {
                    dir.join(&item.name)
                } else {
                    dir.join(format!("{i}-{}", item.name))
                };
                // Never replace an existing download. A hard link publishes verified
                // bytes atomically. FAT and some network shares need a reserved name.
                let result = match fs::hard_link(p, &dest) {
                    Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
                        match File::create_new(&dest) {
                            Ok(reservation) => {
                                drop(reservation);
                                let moved = fs::rename(p, &dest);
                                if moved.is_err() {
                                    let _ = fs::remove_file(&dest);
                                }
                                moved
                            }
                            Err(e) => Err(e),
                        }
                    }
                    result => result,
                };
                match result {
                    Ok(()) => {
                        paths.push(dest);
                        break;
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                }
            }
        }
        if paths.len() != o.files.len() {
            return Err(invalid("Destination names exhausted"));
        }
        Ok(paths)
    }
}
