//! Compares the time to generate one ID and turn it into a `String`.
//!
//! - Single thread: `RUNS` runs of `N` IDs; reports the median and the fastest run.
//! - All threads: one thread per CPU, each generating `N` IDs at the same time; reports the median
//!   wall time per ID over `RUNS` runs. For USID this includes contention on the shared
//!   compare-and-swap of the time part.
//!
//! Run with `--release`. Results depend on the machine; compare the ratios.

use std::hint::black_box;
use std::sync::Barrier;
use std::thread;
use std::time::Instant;

const N: usize = 2_000_000;
const RUNS: usize = 11;

type Gen = fn() -> String;

fn cases() -> Vec<(&'static str, Gen)> {
    let uuid = if cfg!(feature = "uuid-fast-rng") {
        "fast-rng"
    } else {
        "default features"
    };
    let v4: &'static str = Box::leak(format!("uuid 1.29 Uuid::new_v4() ({uuid})").into_boxed_str());
    let v7: &'static str = Box::leak(format!("uuid 1.29 Uuid::now_v7() ({uuid})").into_boxed_str());
    vec![
        ("usid 0.1 generate() (USID-24)", || {
            usid::generate().unwrap()
        }),
        ("usid 0.1 USID-20", || {
            usid::generate_with(usid::Length::L20, usid::Format::default()).unwrap()
        }),
        ("usid 0.1 USID-26", || {
            usid::generate_with(usid::Length::L26, usid::Format::default()).unwrap()
        }),
        (v4, || uuid::Uuid::new_v4().to_string()),
        (v7, || uuid::Uuid::now_v7().to_string()),
        ("ulid 3.0 Ulid::generate()", || {
            ulid::Ulid::generate().to_string()
        }),
        ("nanoid 0.5 nanoid!()", || nanoid::nanoid!()),
        ("svix-ksuid 0.11 Ksuid::new", || {
            use svix_ksuid::KsuidLike;
            svix_ksuid::Ksuid::new(None::<std::time::SystemTime>, None).to_string()
        }),
    ]
}

/// Nanoseconds per ID for one run of `n` IDs on the current thread
fn run(f: Gen, n: usize) -> f64 {
    let start = Instant::now();
    for _ in 0..n {
        black_box(f());
    }
    start.elapsed().as_nanos() as f64 / n as f64
}

/// Wall-clock nanoseconds per ID with `threads` threads generating `n` IDs each.
///
/// Two barriers: all threads are created and waiting at `ready`, then the timer starts, then
/// `go` releases them together. No worker can start before the timer, so nothing is left out of
/// the measured interval; only the release of `go` (microseconds) is added to it
fn run_parallel(f: Gen, threads: usize, n: usize) -> f64 {
    let ready = Barrier::new(threads + 1);
    let go = Barrier::new(threads + 1);
    let elapsed = thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    ready.wait();
                    go.wait();
                    for _ in 0..n {
                        black_box(f());
                    }
                })
            })
            .collect();
        ready.wait();
        let start = Instant::now();
        go.wait();
        for w in workers {
            w.join().unwrap();
        }
        start.elapsed()
    });
    elapsed.as_nanos() as f64 / (threads * n) as f64
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn main() {
    let threads = thread::available_parallelism().map_or(1, |n| n.get());
    println!("{N} IDs x {RUNS} runs; parallel: {threads} threads x {N} IDs");
    println!(
        "| {:<44} | {:>13} | {:>13} | {:>17} |",
        "case", "median ns/ID", "fastest ns/ID", "parallel ns/ID"
    );
    for (name, f) in cases() {
        run(f, N / 10); // warm-up
        let single: Vec<f64> = (0..RUNS).map(|_| run(f, N)).collect();
        let fastest = single.iter().copied().fold(f64::INFINITY, f64::min);
        let parallel = median((0..RUNS).map(|_| run_parallel(f, threads, N)).collect());
        println!(
            "| {:<44} | {:>13.1} | {:>13.1} | {:>17.1} |",
            name,
            median(single),
            fastest,
            parallel
        );
    }
}
