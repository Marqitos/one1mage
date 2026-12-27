//! Benchmark (std-only, harness = false) de decodificación WIC:
//! completa a RGBA y completa + escalado WIC a tamaño preview.
//! Ejecuta con `cargo bench --bench wic_carga`. Requiere la feature
//! Win32_Graphics_Imaging del crate `windows`.
#![allow(non_snake_case)]

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICBitmapFrameDecode, IWICBitmapSource,
    IWICBitmapSourceTransform, IWICImagingFactory, IWICPalette, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeCustom,
    WICBitmapTransformRotate0, WICDecodeMetadataCacheOnLoad, WICRect,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::{Interface, PCWSTR};

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort();
    values[values.len() / 2]
}

fn bench<F: FnMut() -> u64>(label: &str, iters: usize, mut f: F) -> Duration {
    std::hint::black_box(f()); // warmup
    let mut samples = Vec::with_capacity(iters);
    for _ in 0..iters {
        let start = Instant::now();
        std::hint::black_box(f());
        samples.push(start.elapsed());
    }
    let med = median(samples);
    println!("  {label:<38} {:>9.3} ms", med.as_secs_f64() * 1e3);
    med
}

fn wide(path: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut v: Vec<u16> = path.as_os_str().encode_wide().collect();
    v.push(0);
    v
}

fn frame(
    factory: &IWICImagingFactory,
    path: &std::path::Path,
) -> (IWICBitmapFrameDecode, u32, u32) {
    let w = wide(path);
    let decoder = unsafe {
        factory.CreateDecoderFromFilename(
            PCWSTR(w.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnLoad,
        )
    }
    .expect("decoder");
    let frame = unsafe { decoder.GetFrame(0) }.expect("frame");
    let (mut width, mut height) = (0u32, 0u32);
    unsafe { frame.GetSize(&mut width, &mut height) }.expect("size");
    (frame, width, height)
}

fn copy_rgba(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let converter = unsafe { factory.CreateFormatConverter() }.expect("converter");
    unsafe {
        converter.Initialize(
            source,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            Option::<&IWICPalette>::None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
    }
    .expect("converter init");
    let mut buffer = vec![0u8; (width * height * 4) as usize];
    unsafe {
        converter.CopyPixels(
            &WICRect {
                X: 0,
                Y: 0,
                Width: width as i32,
                Height: height as i32,
            },
            width * 4,
            &mut buffer,
        )
    }
    .expect("copy");
    buffer
}

fn decode_rgba(factory: &IWICImagingFactory, path: &std::path::Path) -> (u32, u32, Vec<u8>) {
    let (frame, w, h) = frame(factory, path);
    let source: IWICBitmapSource = frame.cast().expect("source");
    let buf = copy_rgba(factory, &source, w, h);
    (w, h, buf)
}

fn fit(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let scale = (max_w as f64 / w as f64)
        .min(max_h as f64 / h as f64)
        .min(1.0);
    (
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    )
}

fn decode_scaled(
    factory: &IWICImagingFactory,
    path: &std::path::Path,
    max_w: u32,
    max_h: u32,
) -> (u32, u32, Vec<u8>) {
    let (frame, w, h) = frame(factory, path);
    let (tw, th) = fit(w, h, max_w, max_h);
    let source: IWICBitmapSource = frame.cast().expect("source");
    let scaler = unsafe { factory.CreateBitmapScaler() }.expect("scaler");
    unsafe { scaler.Initialize(&source, tw, th, WICBitmapInterpolationModeHighQualityCubic) }
        .expect("scaler init");
    let scaled: IWICBitmapSource = scaler.cast().expect("scaled source");
    let buf = copy_rgba(factory, &scaled, tw, th);
    (tw, th, buf)
}

fn decode_transform_scaled(
    factory: &IWICImagingFactory,
    path: &std::path::Path,
    max_w: u32,
    max_h: u32,
) -> (u32, u32, Vec<u8>) {
    let (frame, w, h) = frame(factory, path);
    let transform: IWICBitmapSourceTransform = frame.cast().expect("transform");
    let (mut tw, mut th) = fit(w, h, max_w, max_h);
    unsafe { transform.GetClosestSize(&mut tw, &mut th) }.expect("closest size");
    // El transform solo acepta el formato nativo del decoder (JPEG: 24bpp BGR).
    let native = unsafe { frame.GetPixelFormat() }.expect("pixel format");
    let bpp: usize = if native == windows::Win32::Graphics::Imaging::GUID_WICPixelFormat32bppRGBA
        || native == windows::Win32::Graphics::Imaging::GUID_WICPixelFormat32bppBGRA
    {
        4
    } else {
        3
    };
    let mut buffer = vec![0u8; (tw * th) as usize * bpp];
    unsafe {
        transform.CopyPixels(
            std::ptr::null(),
            tw,
            th,
            &native,
            WICBitmapTransformRotate0,
            tw as usize as u32 * bpp as u32,
            &mut buffer,
        )
    }
    .expect("transform copy");
    (tw, th, buffer)
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(Some(std::ptr::null()), COINIT_MULTITHREADED);
    }
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
            .expect("WIC factory");

    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files: Vec<PathBuf> = fs::read_dir(&fixtures)
        .expect("fixtures")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "jpg"))
        .collect();
    files.sort();

    for path in &files {
        let (w, h, _) = decode_rgba(&factory, path);
        println!(
            "{:<38} {}x{}",
            path.file_name().unwrap().to_string_lossy(),
            w,
            h
        );
        bench("WIC decode RGBA (completa)", 15, || {
            let (_, _, buf) = decode_rgba(&factory, path);
            buf.iter().step_by(1_000_003).map(|b| *b as u64).sum()
        });
        bench("WIC decode+scaler 1280x720", 15, || {
            let (_, _, buf) = decode_scaled(&factory, path, 1280, 720);
            buf.iter().step_by(1_000_003).map(|b| *b as u64).sum()
        });
        bench("WIC transform scaled 1280x720", 15, || {
            let (_, _, buf) = decode_transform_scaled(&factory, path, 1280, 720);
            buf.iter().step_by(1_000_003).map(|b| *b as u64).sum()
        });
        println!();
    }
}
