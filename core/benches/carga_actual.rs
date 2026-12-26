//! Benchmark (std-only, harness = false) de la ruta de carga actual:
//! lectura única a memoria → decodificación → hash → dimensiones →
//! redimensionado de vista previa. Ejecuta con `cargo bench --bench carga_actual`.
use one1mage::FileInfo;
use one1mage::hash::SHA256;
use one1mage::models::image_info::ImageInfo;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort();
    values[values.len() / 2]
}

fn bench<F: FnMut()>(label: &str, iters: usize, mut f: F) -> Duration {
    f(); // warmup
    let mut samples = Vec::with_capacity(iters);
    for _ in 0..iters {
        let start = Instant::now();
        f();
        samples.push(start.elapsed());
    }
    let med = median(samples);
    println!("  {label:<38} {:>9.3} ms", med.as_secs_f64() * 1e3);
    med
}

fn main() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files: Vec<PathBuf> = fs::read_dir(&fixtures)
        .expect("fixtures")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "jpg"))
        .collect();
    files.sort();

    println!(
        "fixture                                   bytes   WxH            read  decode+read   hash(from mem)  info(from mem)  resize1280x720"
    );
    for path in &files {
        let info = FileInfo::from_path(path).expect("FileInfo");
        let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let bytes0 = fs::read(path).expect("read");
        let dims = ImageInfo::from_file_n_data(info.clone(), &bytes0).expect("info");
        println!(
            "{:<38} {:>7}   {}x{}",
            path.file_name().unwrap().to_string_lossy(),
            size,
            dims.width,
            dims.height
        );
        let iters = 15;
        bench("fs::read", iters, || {
            std::hint::black_box(fs::read(path).unwrap());
        });
        bench("load_image (read+decode RGBA)", iters, || {
            std::hint::black_box(info.load_image().unwrap());
        });
        let bytes = fs::read(path).unwrap();
        bench("SHA256::from_reader (mem)", iters, || {
            let mut c = Cursor::new(&bytes);
            std::hint::black_box(SHA256::from_reader(&mut c).unwrap());
        });
        bench("ImageInfo::from_file_n_data", iters, || {
            std::hint::black_box(ImageInfo::from_file_n_data(info.clone(), &bytes).unwrap());
        });
        let decoded = info.load_image().unwrap().0;
        bench("resize Lanczos3 -> 1280x720 area", iters, || {
            std::hint::black_box(image::imageops::resize(
                &decoded,
                1280,
                720,
                image::imageops::FilterType::Lanczos3,
            ));
        });
        println!();
    }
}
