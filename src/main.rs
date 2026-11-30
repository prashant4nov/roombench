//! roombench — measure what a "rooms/s" number actually depends on.
//!
//! Workload (same as the Asolaria room check): a store of N 8-byte "rooms";
//! room n holds stub = mix(n ^ SEED), and a lookup is verified by
//! unmix(stub) ^ SEED == n.  Three ways to get the stub:
//!   pread : one positioned-read syscall per room
//!   mmap  : direct load from a read-only mapping
//!   proc  : no storage at all, compute mix(n ^ SEED) (pure ALU)
//! Factors: access pattern, working-set size, cache state, threads,
//! throughput (independent ops) vs latency (dependent chain).
//!
//! Std-only. Unix only (Linux, macOS).

use std::fs::{File, OpenOptions};
use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::os::unix::fs::FileExt;
use std::os::unix::io::AsRawFd;
use std::sync::Barrier;
use std::thread;
use std::time::Instant;

const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const LAT_BATCH: usize = 32; // dependent ops timed per sample (amortises timer cost)

// ---------- SplitMix64 finalizer and its inverse ----------
#[inline(always)]
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
#[inline(always)]
fn unxs(v: u64, s: u32) -> u64 {
    let mut x = v;
    let mut i = 0;
    while i < 64 / s + 1 {
        x = v ^ (x >> s);
        i += 1;
    }
    x
}
#[inline(always)]
fn unmix(mut z: u64) -> u64 {
    z = unxs(z, 31);
    z = z.wrapping_mul(0x319642B2D24D8EC3); // inverse of 0x94D049BB133111EB
    z = unxs(z, 27);
    z = z.wrapping_mul(0x96DE1B173F119089); // inverse of 0xBF58476D1CE4E5B9
    unxs(z, 30)
}

// ---------- minimal libc surface (declared directly; std links libc) ----------
mod sys {
    use std::ffi::c_void;
    extern "C" {
        pub fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64)
            -> *mut c_void;
        pub fn munmap(addr: *mut c_void, len: usize) -> i32;
        pub fn madvise(addr: *mut c_void, len: usize, advice: i32) -> i32;
        #[cfg(target_os = "linux")]
        pub fn posix_fadvise(fd: i32, off: i64, len: i64, advice: i32) -> i32;
    }
    pub const PROT_READ: i32 = 1;
    pub const MAP_SHARED: i32 = 1;
    pub const MADV_RANDOM: i32 = 1;
    pub const MADV_SEQUENTIAL: i32 = 2;
    #[cfg(target_os = "linux")]
    pub const POSIX_FADV_DONTNEED: i32 = 4;
}

struct Mapping {
    ptr: *mut u8,
    len: usize,
}
unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}
impl Mapping {
    fn new(file: &File, len: usize, advice: i32) -> Mapping {
        let p = unsafe {
            sys::mmap(std::ptr::null_mut(), len, sys::PROT_READ, sys::MAP_SHARED, file.as_raw_fd(), 0)
        };
        if p as isize == -1 {
            panic!("mmap failed: {}", std::io::Error::last_os_error());
        }
        unsafe { sys::madvise(p, len, advice) };
        Mapping { ptr: p as *mut u8, len }
    }
    #[inline(always)]
    fn get(&self, room: u64) -> u64 {
        let off = (room as usize) * 8;
        debug_assert!(off + 8 <= self.len);
        unsafe { std::ptr::read_unaligned(self.ptr.add(off) as *const u64) }
    }
}
impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe { sys::munmap(self.ptr as *mut _, self.len) };
    }
}

// ---------- access patterns ----------
#[derive(Clone, Copy, PartialEq)]
enum Pattern {
    Seq,
    Stride,
    Rand,
    Hot,
}
impl Pattern {
    fn parse(s: &str) -> Pattern {
        match s {
            "seq" => Pattern::Seq,
            "stride" => Pattern::Stride,
            "rand" => Pattern::Rand,
            "hot" => Pattern::Hot,
            _ => die("pattern must be seq|stride|rand|hot"),
        }
    }
}

struct Gen {
    pat: Pattern,
    rooms: u64,
    base: u64,
    stride: u64,
    hot_rooms: u64,
    rng: u64,
    i: u64,
}
impl Gen {
    fn new(pat: Pattern, rooms: u64, base: u64, stride: u64, seed: u64) -> Gen {
        Gen { pat, rooms, base, stride, hot_rooms: (rooms / 20).max(1), rng: seed | 1, i: 0 }
    }
    #[inline(always)]
    fn next_rng(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Next room index; `dep` is always 0 at run time but derived from the
    /// previously loaded value in latency mode, making the address data-dependent.
    #[inline(always)]
    fn next(&mut self, dep: u64) -> u64 {
        let i = self.i;
        self.i += 1;
        let raw = match self.pat {
            Pattern::Seq => self.base.wrapping_add(i),
            Pattern::Stride => self.base.wrapping_add(i.wrapping_mul(self.stride)),
            Pattern::Rand => self.next_rng(),
            Pattern::Hot => {
                let r = self.next_rng();
                if (r & 0xFF) < 205 {
                    (r >> 8) % self.hot_rooms
                } else {
                    r >> 8
                }
            }
        };
        raw.wrapping_add(dep) % self.rooms
    }
}

// ---------- per-thread run ----------
struct ThreadResult {
    wall_ns: u64,
    bad: u64,
    xor: u64,
    lat_samples: Vec<f64>, // ns/op, one per LAT_BATCH ops (latency mode only)
}

#[allow(clippy::too_many_arguments)]
fn run_thread<F: Fn(u64) -> u64>(
    get: F,
    mut gen: Gen,
    ops: u64,
    latency: bool,
    verify: bool,
    barrier: &Barrier,
) -> ThreadResult {
    let zero = black_box(0u64); // opaque zero: `zero & v` cannot be folded away
    let mut bad = 0u64;
    let mut acc = 0u64;
    let mut dep = 0u64;
    let mut samples = Vec::new();
    barrier.wait();
    let t0 = Instant::now();
    if latency {
        samples.reserve((ops as usize) / LAT_BATCH + 1);
        let batches = ops / LAT_BATCH as u64;
        for _ in 0..batches {
            let b0 = Instant::now();
            for _ in 0..LAT_BATCH {
                let idx = gen.next(dep);
                let stub = get(idx);
                if verify && (unmix(stub) ^ SEED) != idx {
                    bad += 1;
                }
                acc ^= stub;
                dep = zero & stub;
            }
            samples.push(b0.elapsed().as_nanos() as f64 / LAT_BATCH as f64);
        }
    } else {
        for _ in 0..ops {
            let idx = gen.next(0);
            let stub = get(idx);
            if verify && (unmix(stub) ^ SEED) != idx {
                bad += 1;
            }
            acc ^= stub;
        }
    }
    let wall = t0.elapsed().as_nanos() as u64;
    black_box(acc);
    ThreadResult { wall_ns: wall, bad, xor: acc, lat_samples: samples }
}

// ---------- commands ----------
fn die(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(2);
}

fn make(path: &str, mib: u64) {
    let rooms = mib * 1024 * 1024 / 8;
    let f = OpenOptions::new().create(true).write(true).truncate(true).open(path).unwrap();
    let mut w = BufWriter::with_capacity(1 << 20, f);
    for n in 0..rooms {
        w.write_all(&mix(n ^ SEED).to_le_bytes()).unwrap();
    }
    w.flush().unwrap();
    w.get_ref().sync_all().unwrap();
    eprintln!("wrote {path}: {mib} MiB, {rooms} rooms");
}

fn drop_cache(file: &File) -> &'static str {
    #[cfg(target_os = "linux")]
    {
        let _ = file.sync_all();
        let r = unsafe { sys::posix_fadvise(file.as_raw_fd(), 0, 0, sys::POSIX_FADV_DONTNEED) };
        return if r == 0 { "fadvise_dontneed" } else { "fadvise_failed" };
    }
    #[allow(unreachable_code)]
    {
        let _ = file;
        "none(run `sudo purge` first on macOS)"
    }
}

fn warm_file(file: &File, bytes: u64) {
    let mut buf = vec![0u8; 1 << 20];
    let mut off = 0;
    let mut sink = 0u8;
    while off < bytes {
        let n = ((bytes - off) as usize).min(buf.len());
        file.read_exact_at(&mut buf[..n], off).unwrap();
        sink ^= buf[0];
        off += n as u64;
    }
    black_box(sink);
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let k = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[k]
}

fn run(args: &[String]) {
    let mut file = String::new();
    let (mut method, mut pattern, mut mode, mut cache) =
        ("mmap".to_string(), "rand".to_string(), "tput".to_string(), "warm".to_string());
    let (mut threads, mut ws_mib, mut ops, mut stride, mut verify) = (1usize, 64u64, 5_000_000u64, 521u64, true);
    let mut i = 0;
    while i < args.len() {
        let v = || args.get(i + 1).cloned().unwrap_or_else(|| die("missing value"));
        match args[i].as_str() {
            "--file" => file = v(),
            "--method" => method = v(),
            "--pattern" => pattern = v(),
            "--mode" => mode = v(),
            "--cache" => cache = v(),
            "--threads" => threads = v().parse().unwrap(),
            "--ws-mib" => ws_mib = v().parse().unwrap(),
            "--ops" => ops = v().parse().unwrap(),
            "--stride" => stride = v().parse().unwrap(),
            "--verify" => verify = v() != "0",
            x => die(&format!("unknown flag {x}")),
        }
        i += 2;
    }
    let pat = Pattern::parse(&pattern);
    let latency = match mode.as_str() {
        "tput" => false,
        "lat" => true,
        _ => die("mode must be tput|lat"),
    };
    let rooms = ws_mib * 1024 * 1024 / 8;
    let per_thread_ops = ops / threads as u64;

    let ts = |t: usize| (t as u64) * (rooms / threads as u64);
    let barrier = Barrier::new(threads);
    let mut cache_note = "n/a";
    let results: Vec<ThreadResult>;

    match method.as_str() {
        "proc" => {
            results = thread::scope(|s| {
                let hs: Vec<_> = (0..threads)
                    .map(|t| {
                        let g = Gen::new(pat, rooms, ts(t), stride, 0xA5A5 + t as u64 * 7919);
                        let b = &barrier;
                        s.spawn(move || run_thread(|n| mix(n ^ SEED), g, per_thread_ops, latency, verify, b))
                    })
                    .collect();
                hs.into_iter().map(|h| h.join().unwrap()).collect()
            });
        }
        "pread" | "mmap" => {
            if file.is_empty() {
                die("--file required for pread/mmap");
            }
            let f = File::open(&file).unwrap_or_else(|e| die(&format!("open {file}: {e}")));
            let fsize = f.metadata().unwrap().len();
            if ws_mib * 1024 * 1024 > fsize {
                die("working set larger than file; run `make` with more MiB");
            }
            let ws_bytes = rooms * 8;
            if cache == "cold" {
                cache_note = drop_cache(&f);
            } else {
                warm_file(&f, ws_bytes);
                cache_note = "prewarmed";
            }
            if method == "pread" {
                let fr = &f;
                results = thread::scope(|s| {
                    let hs: Vec<_> = (0..threads)
                        .map(|t| {
                            let g = Gen::new(pat, rooms, ts(t), stride, 0xA5A5 + t as u64 * 7919);
                            let b = &barrier;
                            s.spawn(move || {
                                run_thread(
                                    |n| {
                                        let mut buf = [0u8; 8];
                                        fr.read_exact_at(&mut buf, n * 8).unwrap();
                                        u64::from_le_bytes(buf)
                                    },
                                    g, per_thread_ops, latency, verify, b,
                                )
                            })
                        })
                        .collect();
                    hs.into_iter().map(|h| h.join().unwrap()).collect()
                });
            } else {
                let adv = if pat == Pattern::Seq { sys::MADV_SEQUENTIAL } else { sys::MADV_RANDOM };
                let m = Mapping::new(&f, ws_bytes as usize, adv);
                if cache == "warm" {
                    let mut sink = 0u64;
                    for n in (0..rooms).step_by(512) {
                        sink ^= m.get(n); // touch every 4 KiB page
                    }
                    black_box(sink);
                }
                let mr = &m;
                results = thread::scope(|s| {
                    let hs: Vec<_> = (0..threads)
                        .map(|t| {
                            let g = Gen::new(pat, rooms, ts(t), stride, 0xA5A5 + t as u64 * 7919);
                            let b = &barrier;
                            s.spawn(move || run_thread(|n| mr.get(n), g, per_thread_ops, latency, verify, b))
                        })
                        .collect();
                    hs.into_iter().map(|h| h.join().unwrap()).collect()
                });
            }
        }
        _ => die("method must be pread|mmap|proc"),
    }

    let total_ops = per_thread_ops * threads as u64;
    let wall = results.iter().map(|r| r.wall_ns).max().unwrap();
    let bad: u64 = results.iter().map(|r| r.bad).sum();
    let xor = results.iter().fold(0u64, |a, r| a ^ r.xor);
    let mut lat: Vec<f64> = results.iter().flat_map(|r| r.lat_samples.iter().copied()).collect();
    lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let ns_per_op_wall = wall as f64 / per_thread_ops as f64; // per-thread service time
    let mops = total_ops as f64 / (wall as f64 / 1e9) / 1e6;
    println!(
        "{method},{pattern},{mode},{threads},{ws_mib},{cache},{cache_note},{total_ops},{wall},{ns_per_op_wall:.2},{mops:.3},{:.1},{:.1},{:.1},{bad},{verify},{xor:016x}",
        percentile(&lat, 0.50),
        percentile(&lat, 0.99),
        percentile(&lat, 0.999),
    );
}

const HEADER: &str = "method,pattern,mode,threads,ws_mib,cache,cache_note,total_ops,wall_ns,ns_per_op_per_thread,mops_total,lat_p50_ns,lat_p99_ns,lat_p999_ns,bad,verify,xor";

fn selftest() {
    for n in [0u64, 1, 2, 12345, u64::MAX, 6_250_000_000, 0x1234_5678_9ABC_DEF0] {
        assert_eq!(unmix(mix(n)), n, "unmix(mix({n})) failed");
    }
    let mut x = 1u64;
    for _ in 0..100_000 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        assert_eq!(unmix(mix(x)), x);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    selftest();
    match args.first().map(String::as_str) {
        Some("make") => {
            if args.len() != 3 {
                die("usage: roombench make <path> <MiB>");
            }
            make(&args[1], args[2].parse().unwrap());
        }
        Some("header") => println!("{HEADER}"),
        Some("run") => run(&args[1..]),
        _ => {
            eprintln!(
                "usage:\n  roombench make <path> <MiB>\n  roombench header\n  roombench run --method pread|mmap|proc --pattern seq|stride|rand|hot \\\n    --mode tput|lat --threads N --ws-mib M --ops K --cache warm|cold [--file path] [--stride R] [--verify 0|1]"
            );
            std::process::exit(2);
        }
    }
}
