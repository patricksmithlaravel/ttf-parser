//! Exercises the whole API on randomly damaged fonts.
//!
//! The parser must neither panic nor take too long, whatever the input is. `cargo test` enables
//! overflow checks and debug assertions, so this finds arithmetic overflows as well.
//!
//! Mutations are deterministic: a font and a number define an input. By default, only a few
//! hundred of them are tested. The following environment variables change that:
//!
//! - `TTF_MUTATION_SECONDS`: run for this long.
//! - `TTF_MUTATION_THREADS`: the number of threads.
//! - `TTF_MUTATION_START`: the number of the first mutation, to continue a previous run.
//! - `TTF_MUTATION_FONTS`: a file with paths of additional fonts, one per line.
//! - `TTF_MUTATION_ONLY`: test a single input, as in `demo.ttf:123`, and save it
//!   as `mutated-font` in the temporary directory.
//!
//! A stack overflow aborts the process. In this case, the message contains the thread name.

#[path = "../fuzz/targets/src/exercise.rs"]
mod exercise;

use std::cell::RefCell;
use std::panic::catch_unwind;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use exercise::Rng;

type Target = (&'static str, fn(&[u8]));
const TARGETS: &[Target] = &[
    ("face", exercise::face),
    ("outline", exercise::outline),
    ("color", exercise::color),
    ("layout", exercise::layout),
    ("aat", exercise::aat),
    ("variations", exercise::variations),
];

/// Mutations per font in a default run.
const ITERATIONS: u64 = 100;

/// A limit for a single target. It calls thousands of functions, each of which is allowed to hit
/// its own limit in the parser, and this has to work with a debug build on a slow machine.
const TIME_LIMIT: Duration = Duration::from_secs(30);

struct Font {
    name: String,
    data: Vec<u8>,
}

impl Font {
    fn read(path: PathBuf) -> std::io::Result<Self> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let data = std::fs::read(path)?;
        Ok(Font { name, data })
    }

    /// Returns a font with damage number `n`. The original one is 0.
    fn mutate(&self, n: u64) -> Vec<u8> {
        // FNV-1a
        let seed = self.name.bytes().fold(0xcbf29ce484222325, |h: u64, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        if n == 0 {
            self.data.clone()
        } else {
            mutate(&self.data, seed, n)
        }
    }
}

fn fonts() -> Vec<Font> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fonts");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "ttf" || e == "otb"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());

    if let Some(list) = std::env::var_os("TTF_MUTATION_FONTS") {
        let list = std::fs::read_to_string(list).unwrap();
        paths.extend(list.lines().map(PathBuf::from));
    }

    paths.into_iter().map(|p| Font::read(p).unwrap()).collect()
}

fn env_number(name: &str) -> Option<u64> {
    let value = std::env::var(name).ok()?;
    Some(value.parse().unwrap_or_else(|_| panic!("invalid {name}")))
}

thread_local! {
    static PANIC: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Runs a single target. Returns an error message when it panics.
fn run(target: Target, data: &[u8]) -> Result<(), String> {
    catch_unwind(|| target.1(data)).map_err(|_| PANIC.with_borrow(|p| p.clone()))
}

/// What a thread is doing right now.
#[derive(Clone)]
struct Current {
    input: String,
    target: &'static str,
    start: Instant,
}

#[test]
fn damaged_fonts_are_handled() {
    std::panic::set_hook(Box::new(|info| {
        PANIC.with_borrow_mut(|p| *p = info.to_string());
    }));

    let fonts = fonts();

    if let Ok(only) = std::env::var("TTF_MUTATION_ONLY") {
        let (name, n) = only.rsplit_once(':').unwrap();
        let font = fonts.iter().find(|f| f.name == name).unwrap();
        let data = font.mutate(n.parse().unwrap());
        let path = std::env::temp_dir().join("mutated-font");
        std::fs::write(&path, &data).unwrap();
        println!("saved as {}", path.display());
        let mut result = Ok(());
        for target in TARGETS {
            let start = Instant::now();
            result = result.and(run(*target, &data));
            println!("{}: {:?}", target.0, start.elapsed());
        }
        let _ = std::panic::take_hook();
        result.unwrap();
        return;
    }

    let start = env_number("TTF_MUTATION_START").unwrap_or(0) * fonts.len() as u64;
    let time = env_number("TTF_MUTATION_SECONDS").map(Duration::from_secs);
    let threads = env_number("TTF_MUTATION_THREADS").unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(4) as u64)
    });

    let started = Instant::now();
    let next = AtomicU64::new(start);
    let done = AtomicBool::new(false);
    let slowest = Mutex::new((Duration::ZERO, String::new()));
    let failures = Mutex::new(Vec::<(String, String)>::new());
    let current = Mutex::new(vec![None::<Current>; threads as usize]);

    let worker = |thread: usize| {
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let is_over = match time {
                Some(time) => started.elapsed() > time,
                None => i >= start + ITERATIONS * fonts.len() as u64,
            };
            if is_over {
                next.fetch_sub(1, Ordering::Relaxed);
                break;
            }

            let font = &fonts[(i % fonts.len() as u64) as usize];
            let n = i / fonts.len() as u64;
            let data = font.mutate(n);
            for target in TARGETS {
                let input = format!("{}:{n}", font.name);
                let start = Instant::now();
                current.lock().unwrap()[thread] = Some(Current {
                    input: input.clone(),
                    target: target.0,
                    start,
                });
                let result = run(*target, &data);
                let elapsed = start.elapsed();
                current.lock().unwrap()[thread] = None;

                if let Err(message) = result {
                    let mut failures = failures.lock().unwrap();
                    // The same defect is found over and over again.
                    if !failures.iter().any(|(_, m)| *m == message) {
                        failures.push((format!("{input} ({})", target.0), message));
                    }
                }

                let mut slowest = slowest.lock().unwrap();
                if elapsed > slowest.0 {
                    *slowest = (elapsed, format!("{input} ({})", target.0));
                }
            }
        }
    };

    // A thread cannot be stopped, so an endless loop has to be reported while it's running.
    let watchdog = || {
        while !done.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
            for c in current.lock().unwrap().iter().flatten() {
                if c.start.elapsed() > TIME_LIMIT {
                    eprintln!(
                        "{} ({}) takes longer than {TIME_LIMIT:?}",
                        c.input, c.target
                    );
                    std::process::exit(1);
                }
            }
        }
    };

    std::thread::scope(|s| {
        s.spawn(watchdog);
        let workers: Vec<_> = (0..threads as usize)
            .map(|i| s.spawn(move || worker(i)))
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        done.store(true, Ordering::Relaxed);
    });

    let _ = std::panic::take_hook();
    let slowest = slowest.into_inner().unwrap();
    println!(
        "{} inputs in {:?}, the slowest one: {} {:?}",
        next.into_inner() - start,
        started.elapsed(),
        slowest.1,
        slowest.0,
    );
    let failures = failures.into_inner().unwrap();
    for (input, message) in &failures {
        println!("{input}: {message}");
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}

fn be16(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(o)?, *d.get(o + 1)?]))
}
fn be32(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *d.get(o)?,
        *d.get(o + 1)?,
        *d.get(o + 2)?,
        *d.get(o + 3)?,
    ]))
}

/// (tag, offset, len) of the tables of face 0.
fn table_dir(d: &[u8]) -> Vec<([u8; 4], usize, usize)> {
    let mut out = Vec::new();
    let mut base = 0usize;
    if d.len() >= 16 && &d[0..4] == b"ttcf" {
        base = be32(d, 12).unwrap_or(0) as usize;
    }
    let n = match be16(d, base + 4) {
        Some(n) => n as usize,
        None => return out,
    };
    for i in 0..n {
        let r = base + 12 + i * 16;
        if r + 16 > d.len() {
            break;
        }
        let tag = [d[r], d[r + 1], d[r + 2], d[r + 3]];
        let off = be32(d, r + 8).unwrap() as usize;
        let len = be32(d, r + 12).unwrap() as usize;
        if off < d.len() {
            out.push((tag, off, len.min(d.len() - off)));
        }
    }
    out
}

const I16S: &[u16] = &[
    0, 1, 2, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000, 0xFFFE, 0xFFFF, 0x4000, 0xC000, 64, 65,
];
const I32S: &[u32] = &[
    0, 1, 0xFFFF, 0x10000, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0xFFFFFFFE, 0x00FFFFFF, 12, 16,
];

fn mutate(seed: &[u8], seed_id: u64, iter: u64) -> Vec<u8> {
    let mut rng = Rng(seed_id.wrapping_mul(0x100000001B3) ^ iter.wrapping_mul(0xD6E8FEB86659FD93));
    let mut d = seed.to_vec();
    let dir = table_dir(&d);
    let r = rng.below(100);
    // region to mutate
    let (off, len) = if dir.is_empty() || r < 6 {
        (0usize, d.len().min(12 + 16 * dir.len().max(1) + 32)) // header + directory
    } else if r < 10 {
        (0usize, d.len())
    } else {
        let t = dir[rng.below(dir.len())];
        (t.1, t.2)
    };
    if len == 0 {
        return d;
    }
    // Bias to the start of the region (headers/counts/offsets live there).
    let pick = |rng: &mut Rng| -> usize {
        match rng.below(4) {
            0 => off + rng.below(len.min(64)),
            1 => off + rng.below(len.min(1024)),
            _ => off + rng.below(len),
        }
    };
    let n = 1 + rng.below(6);
    for _ in 0..n {
        let p = pick(&mut rng);
        if p >= d.len() {
            break;
        }
        match rng.below(12) {
            0 => {
                d[p] ^= 1 << rng.below(8);
            }
            1 => {
                d[p] = rng.next() as u8;
            }
            2 => {
                d[p] = [0u8, 0xFF, 0x7F, 0x80, 1][rng.below(5)];
            }
            3 | 4 => {
                let p = p & !1;
                if p + 2 <= d.len() {
                    let v = I16S[rng.below(I16S.len())];
                    d[p..p + 2].copy_from_slice(&v.to_be_bytes());
                }
            }
            5 => {
                let p = p & !1;
                if p + 4 <= d.len() {
                    let v = I32S[rng.below(I32S.len())];
                    d[p..p + 4].copy_from_slice(&v.to_be_bytes());
                }
            }
            6 | 7 => {
                // +- small delta on a u16
                let p = p & !1;
                if p + 2 <= d.len() {
                    let v = u16::from_be_bytes([d[p], d[p + 1]]);
                    let delta = 1 + rng.below(4) as u16;
                    let v = if rng.below(2) == 0 {
                        v.wrapping_add(delta)
                    } else {
                        v.wrapping_sub(delta)
                    };
                    d[p..p + 2].copy_from_slice(&v.to_be_bytes());
                }
            }
            8 => {
                // copy a chunk within the region
                let q = pick(&mut rng);
                let l = 1 + rng.below(32);
                if p + l <= d.len() && q + l <= d.len() {
                    let tmp = d[q..q + l].to_vec();
                    d[p..p + l].copy_from_slice(&tmp);
                }
            }
            9 => {
                let l = 1 + rng.below(16);
                let b = if rng.below(2) == 0 { 0 } else { 0xFF };
                for x in d.iter_mut().skip(p).take(l) {
                    *x = b;
                }
            }
            10 => {
                // u16 := another u16 from the region (plausible offsets/ids)
                let p = p & !1;
                let q = pick(&mut rng) & !1;
                if p + 2 <= d.len() && q + 2 <= d.len() {
                    let (a, b) = (d[q], d[q + 1]);
                    d[p] = a;
                    d[p + 1] = b;
                }
            }
            _ => {
                // rare: truncate file
                if rng.below(8) == 0 {
                    let nl = pick(&mut rng);
                    d.truncate(nl.max(12));
                } else {
                    d[p] = d[p].wrapping_add(1);
                }
            }
        }
        if d.len() <= off {
            break;
        }
    }
    d
}
