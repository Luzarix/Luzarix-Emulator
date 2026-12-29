// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! CPU-heavy workloads timed in milliseconds: integer (sieve), hashing loop, floating point
//! (matrix multiply). Built for x86_64 and aarch64; the ratio of the two runs in the guest is the
//! cost of ARM64 translation by Digitalis.

use std::hint::black_box;
use std::time::Instant;

fn sieve(limit: usize) -> usize {
    let mut composite = vec![false; limit + 1];
    let mut count = 0;
    for n in 2..=limit {
        if !composite[n] {
            count += 1;
            let mut multiple = n * n;
            while multiple <= limit {
                composite[multiple] = true;
                multiple += n;
            }
        }
    }
    count
}

fn hash_loop(rounds: u64) -> u64 {
    let mut state = 0xcbf2_9ce4_8422_2325_u64;
    for i in 0..rounds {
        state ^= i;
        state = state.wrapping_mul(0x0000_0100_0000_01b3);
        state = state.rotate_left(13) ^ (state >> 7);
    }
    state
}

fn matmul(size: usize) -> f64 {
    let a: Vec<f64> = (0..size * size).map(|i| (i % 97) as f64 * 0.5).collect();
    let b: Vec<f64> = (0..size * size).map(|i| (i % 89) as f64 * 0.25).collect();
    let mut c = vec![0.0; size * size];
    for i in 0..size {
        for k in 0..size {
            let aik = a[i * size + k];
            for j in 0..size {
                c[i * size + j] += aik * b[k * size + j];
            }
        }
    }
    c.iter().sum()
}

fn timed<T>(name: &str, work: impl FnOnce() -> T) {
    let started = Instant::now();
    let result = black_box(work());
    let _ = result;
    println!("{name} {:.1}", started.elapsed().as_secs_f64() * 1000.0);
}

fn main() {
    println!("arch {}", std::env::consts::ARCH);
    timed("sieve_ms", || sieve(black_box(30_000_000)));
    timed("hash_ms", || hash_loop(black_box(300_000_000)));
    timed("matmul_ms", || matmul(black_box(384)));
}
