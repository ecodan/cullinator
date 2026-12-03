//! Times the screen-sized preview a web front end would be sent.
use std::time::Instant;
fn main() {
    let dir: String = std::env::args().nth(1).expect("folder");
    let long: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(2816);
    let photos = spike_core::scan(std::path::Path::new(&dir));
    let (mut ms, mut kb): (Vec<f64>, Vec<usize>) = (Vec::new(), Vec::new());
    for p in photos.iter().step_by((photos.len() / 60).max(1)) {
        let t: Instant = Instant::now();
        if let Ok(b) = spike_core::sized_preview(&p.path, long) {
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
            kb.push(b.len() / 1024);
        }
    }
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    kb.sort();
    println!("{} photos at long side >= {long}: time median {:.0} ms, worst {:.0} ms; size median {} KB, largest {} KB",
        ms.len(), ms[ms.len() / 2], ms[ms.len() - 1], kb[kb.len() / 2], kb[kb.len() - 1]);
}
