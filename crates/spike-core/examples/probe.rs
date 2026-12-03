//! Prints what preview each file yields and how long extraction + thumbnail take.
use std::time::Instant;
fn main() {
    let dir: String = std::env::args().nth(1).expect("folder");
    for p in spike_core::scan(std::path::Path::new(&dir)) {
        let t: Instant = Instant::now();
        match spike_core::extract_preview(&p.path) {
            Ok(pv) => {
                let t_ex = t.elapsed();
                let t2: Instant = Instant::now();
                let full = spike_core::decode_rgba(&pv.jpeg, 3000, pv.orientation).map(|i| i.dimensions());
                let t_full = t2.elapsed();
                let t3: Instant = Instant::now();
                let th = spike_core::decode_rgba(&pv.jpeg, 320, pv.orientation).map(|i| i.dimensions());
                println!(
                    "{:32} {}x{} orient={} {:>5}KB extract={:?} view-decode={:?}->{:?} thumb-decode={:?}->{:?}",
                    p.name, pv.width, pv.height, pv.orientation, pv.jpeg.len() / 1024, t_ex, t_full, full, t3.elapsed(), th
                );
            }
            Err(e) => println!("{:32} ERROR {e:#}", p.name),
        }
    }
}
