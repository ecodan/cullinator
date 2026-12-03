//! Builds the whole thumbnail cache from the command line and reports throughput.
use rayon::prelude::*;
use std::time::Instant;
fn main() {
    let dir: String = std::env::args().nth(1).expect("folder");
    let photos = spike_core::scan(std::path::Path::new(&dir));
    let t = Instant::now();
    let failed: usize = photos.par_iter().filter(|p| spike_core::ensure_thumb(p).is_err()).count();
    let s: f64 = t.elapsed().as_secs_f64();
    println!("{} thumbnails in {:.2} s ({:.0}/s), {} failed, peak {:.0} MB", photos.len(), s, photos.len() as f64 / s, failed, spike_core::peak_memory_mb());
}
