//! Benchmark del primer pintado desde la caché PBGRA8.
//! Ejecuta con `cargo bench --bench preview_cache`.

use one1mage::SHA256;
use one1mage::storage::Cache;
use std::time::{Duration, Instant};

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort();
    values[values.len() / 2]
}

fn bench<F: FnMut()>(label: &str, iterations: usize, mut operation: F) -> Duration {
    operation();
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        operation();
        samples.push(start.elapsed());
    }
    let median = median(samples);
    println!("  {label:<38} {:>9.3} ms", median.as_secs_f64() * 1e3);
    median
}

fn main() {
    let temp_dir = tempfile::tempdir().expect("directorio temporal");
    let cache = Cache(temp_dir.path().join("cache"));
    let hash = SHA256::new("ab".to_owned() + &"c".repeat(62)).expect("hash");
    let preview = image::RgbaImage::from_pixel(1884, 1248, image::Rgba([30, 20, 10, 255]));
    cache
        .save_preview(&hash, &preview)
        .expect("guardar preview");

    println!("preview cacheada 1884x1248 (PBGRA8)");
    bench("cached_preview -> RGBA", 15, || {
        std::hint::black_box(cache.cached_preview(&hash, 1884, 1248).expect("preview"));
    });
}
