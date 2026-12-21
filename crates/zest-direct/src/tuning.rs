//! Receiver-side learning. A peer's random installation tag is sent only inside an encrypted offer.
use super::*;
use std::collections::BTreeMap;
pub const STREAMS: [usize; 6] = [6, 4, 8, 3, 2, 1];
pub const CHUNKS: [usize; 5] = [
    2048 * 1024,
    1024 * 1024,
    4096 * 1024,
    512 * 1024,
    256 * 1024,
];
pub const MIN: u64 = 32 << 20;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub lanes: usize,
    pub chunk: usize,
}
impl Config {
    pub const BASE: Self = Self {
        lanes: parallel::LANES,
        chunk: frame::CHUNK,
    };
    pub fn valid(self) -> bool {
        STREAMS.contains(&self.lanes) && CHUNKS.contains(&self.chunk)
    }
}
#[derive(Default, Serialize, Deserialize)]
struct History {
    rates: Vec<(Config, f64)>,
    runs: usize,
}
impl History {
    fn best(&self) -> Config {
        self.rates
            .iter()
            .filter(|(c, _)| c.valid())
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(Config::BASE, |v| v.0)
    }
    fn pick(&self) -> Config {
        let best = self.best();
        // Compare stream counts at the same block size, then tune blocks at the winning width.
        let missing = |c: &Config| !self.rates.iter().any(|v| v.0 == *c);
        if let Some(c) = STREAMS
            .map(|lanes| Config {
                lanes,
                ..Config::BASE
            })
            .into_iter()
            .find(missing)
        {
            return c;
        }
        if let Some(chunk) = CHUNKS
            .into_iter()
            .find(|size| !self.rates.iter().any(|v| v.0.chunk == *size))
        {
            return Config { chunk, ..best };
        }
        // Occasionally try another combination, so changes in network conditions can be learned.
        if self.runs % 8 == 0 {
            let i = self.runs / 8;
            return Config {
                lanes: STREAMS[i % 6],
                chunk: CHUNKS[i / 6 % 5],
            };
        }
        best
    }
    fn record(&mut self, c: Config, rate: f64) {
        self.runs = self.runs.wrapping_add(1);
        for (_, r) in &mut self.rates {
            *r *= 0.99
        }
        if let Some(v) = self.rates.iter_mut().find(|v| v.0 == c) {
            v.1 = v.1 * 0.45 + rate * 0.55
        } else {
            self.rates.push((c, rate))
        }
    }
}
#[derive(Serialize, Deserialize)]
pub struct Tuner {
    pub id: [u8; 16],
    pairs: BTreeMap<String, History>,
    #[serde(skip)]
    path: Option<PathBuf>,
}
impl Tuner {
    pub fn open(dir: Option<PathBuf>) -> io::Result<Self> {
        let path = dir.map(|p| p.join("transfer-tuning.json"));
        if let Some(mut t) = path
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
        {
            t.path = path;
            return Ok(t);
        }
        let mut id = [0; 16];
        getrandom::getrandom(&mut id).map_err(|_| invalid("No random data"))?;
        let t = Self {
            id,
            pairs: BTreeMap::new(),
            path,
        };
        let _ = t.save();
        Ok(t)
    }
    fn save(&self) -> io::Result<()> {
        if let Some(p) = &self.path {
            if let Some(dir) = p.parent() {
                fs::create_dir_all(dir)?
            }
            let tmp = p.with_extension("tmp");
            fs::write(&tmp, serde_json::to_vec(self)?)?;
            fs::rename(tmp, p)?
        }
        Ok(())
    }
    pub fn pick(&self, key: &str, total: u64) -> Config {
        if total < MIN {
            return Config {
                lanes: if total < parallel::LARGE { 1 } else { 3 },
                chunk: 512 << 10,
            };
        }
        if total > 128 << 30 {
            return Config::BASE;
        }
        self.pairs.get(key).map_or(Config::BASE, History::pick)
    }
    pub fn learn(&mut self, key: String, c: Config, rate: f64) {
        if !rate.is_finite() || rate <= 0. || !c.valid() {
            return;
        }
        if self.pairs.len() >= 128 && !self.pairs.contains_key(&key) {
            self.pairs.pop_first();
        }
        self.pairs.entry(key).or_default().record(c, rate);
        let _ = self.save();
    }
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
pub struct Stats {
    pub disk: u64,
    pub net: u64,
    pub aes: u64,
    pub hash: u64,
    pub codec: u64,
    pub compressed: bool,
}
impl Stats {
    pub fn merge(&mut self, b: Self) {
        self.disk += b.disk;
        self.net += b.net;
        self.aes += b.aes;
        self.hash += b.hash;
        self.codec += b.codec;
        self.compressed |= b.compressed;
    }
    pub fn describe(self) -> String {
        let values = [self.disk, self.net, self.aes, self.hash, self.codec].map(|x| x as f64);
        let total = values.iter().sum::<f64>().max(1.);
        let [d, n, a, h, c] = values.map(|v| 100. * v / total);
        let limit = if n >= d.max(a + h + c) {
            "network or peer wait"
        } else if d >= a + h + c {
            "storage"
        } else if a >= h + c {
            "encryption"
        } else {
            "CPU work"
        };
        format!(
            "{limit} · I/O {d:.0}% · socket {n:.0}% · AES {a:.0}% · verify {h:.0}% · LZ4 {c:.0}%"
        )
    }
}
#[test]
fn learning_and_reload() {
    let dir = std::env::temp_dir().join(format!("zdlearn{}", std::process::id()));
    let mut t = Tuner::open(Some(dir.clone())).unwrap();
    let mut seen = vec![];
    for i in 0..10 {
        let c = t.pick("peer", MIN);
        assert!(c.valid() && !seen.contains(&c));
        seen.push(c);
        t.learn("peer".into(), c, if i == 3 { 90. } else { 40. });
    }
    assert!(STREAMS.iter().all(|n| seen.iter().any(|c| c.lanes == *n)));
    assert!(CHUNKS.iter().all(|n| seen.iter().any(|c| c.chunk == *n)));
    let reload = Tuner::open(Some(dir.clone())).unwrap();
    assert_eq!(t.id, reload.id);
    assert_eq!(reload.pick("peer", MIN), seen[3]);
    assert_eq!(reload.pick("other", MIN), Config::BASE);
    fs::remove_file(dir.join("transfer-tuning.json")).unwrap();
    fs::remove_dir(dir).unwrap();
}
