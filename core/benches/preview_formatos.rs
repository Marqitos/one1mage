//! Benchmark (std-only, harness = false) de formatos de guardado de la
//! vista previa: PNG, JPEG q85, BMP, RGBA8 crudo y RGBA16F crudo.
//! Mide codificación (una vez) y carga hasta RGBA8 en memoria.
//! Ejecuta con `cargo bench --bench preview_formatos`.
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort();
    values[values.len() / 2]
}

fn bench<F: FnMut()>(label: &str, iters: usize, mut f: F) {
    f();
    let mut samples = Vec::with_capacity(iters);
    for _ in 0..iters {
        let start = Instant::now();
        f();
        samples.push(start.elapsed());
    }
    println!("  {label:<34} {:>9.3} ms", median(samples).as_secs_f64() * 1e3);
}

fn main() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files: Vec<PathBuf> = fs::read_dir(&fixtures)
        .expect("fixtures")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "jpg"))
        .collect();
    files.sort();

    // Área de imagen con ventana maximizada ~1920x1080 @96dpi menos 160 DIPs por eje.
    let (max_w, max_h) = (1760u32, 920u32);

    for path in &files {
        let decoded = image::open(path).expect("decode original");
        let preview = decoded.resize(max_w, max_h, image::imageops::FilterType::Lanczos3);
        let rgba8 = preview.to_rgba8();
        let (w, h) = (rgba8.width(), rgba8.height());
        println!(
            "{:<38} preview {}x{}",
            path.file_name().unwrap().to_string_lossy(),
            w,
            h
        );

        // PNG
        let mut png = Vec::new();
        bench("PNG encode", 5, || {
            png.clear();
            rgba8
                .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
                .unwrap();
            std::hint::black_box(&png);
        });
        println!("    PNG bytes: {}", png.len());
        bench("PNG load -> RGBA8", 15, || {
            std::hint::black_box(image::load_from_memory(&png).unwrap().to_rgba8());
        });

        // JPEG q85
        let dyn_img = image::DynamicImage::ImageRgba8(rgba8.clone());
        let mut jpg = Vec::new();
        bench("JPEG q85 encode", 5, || {
            jpg.clear();
            let mut cursor = Cursor::new(&mut jpg);
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 85);
            enc.encode_image(&dyn_img).unwrap();
            drop(enc);
            drop(cursor);
            std::hint::black_box(&jpg);
        });
        println!("    JPEG bytes: {}", jpg.len());
        bench("JPEG load -> RGBA8", 15, || {
            std::hint::black_box(image::load_from_memory(&jpg).unwrap().to_rgba8());
        });

        // RGBA8 crudo
        let raw: Vec<u8> = rgba8.as_raw().clone();
        println!("    RGBA8 bytes: {}", raw.len());
        bench("RGBA8 raw wrap", 15, || {
            std::hint::black_box(
                image::RgbaImage::from_raw(w, h, raw.clone()).expect("raw"),
            );
        });

        // RGBA16F crudo (u16 por canal, LE)
        let rgba16 = dyn_img.to_rgba16();
        let raw16: Vec<u8> = rgba16
            .as_raw()
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        println!("    RGBA16F bytes: {}", raw16.len());
        bench("RGBA16F raw -> RGBA8", 15, || {
            let u16s: Vec<u16> = raw16
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let img =
                image::ImageBuffer::<image::Rgba<u16>, Vec<u16>>::from_raw(w, h, u16s)
                    .expect("raw16");
            std::hint::black_box(image::DynamicImage::ImageRgba16(img).to_rgba8());
        });
        println!();
    }
}
