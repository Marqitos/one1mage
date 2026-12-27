//! Decodificación completa de imágenes con WIC desde memoria.

#![deny(unsafe_op_in_unsafe_fn)]
#![deny(
    clippy::undocumented_unsafe_blocks,
    clippy::multiple_unsafe_ops_per_block,
    clippy::missing_safety_doc
)]

use image::RgbaImage;
use std::io;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppRGBA, IWICBitmapDecoder, IWICBitmapFrameDecode, IWICBitmapSource,
    IWICBitmapSourceTransform, IWICImagingFactory, IWICPalette, IWICStream,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICBitmapTransformRotate0,
    WICDecodeMetadataCacheOnLoad, WICRect,
};
use windows::core::Interface;

use crate::shell::com::{ComApartment, create_instance};

fn invalid_data(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

fn open_frame(
    bytes: &[u8],
) -> io::Result<(
    ComApartment,
    IWICImagingFactory,
    IWICStream,
    IWICBitmapDecoder,
    IWICBitmapFrameDecode,
)> {
    let _apartment = ComApartment::new().map_err(invalid_data)?;
    let factory =
        create_instance::<IWICImagingFactory>(&CLSID_WICImagingFactory).map_err(invalid_data)?;
    // SAFETY: CreateStream only creates a COM stream owned by this function.
    let stream = unsafe { factory.CreateStream() }.map_err(invalid_data)?;
    u32::try_from(bytes.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "imagen demasiado grande"))?;
    // SAFETY: The stream borrows bytes only while the decoder and frame are used below.
    unsafe { stream.InitializeFromMemory(bytes) }.map_err(invalid_data)?;
    // SAFETY: The stream is initialized above and remains alive for this call.
    let decoder = unsafe {
        factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
    }
    .map_err(invalid_data)?;
    // SAFETY: The decoder is valid and owns the frame returned here.
    let frame = unsafe { decoder.GetFrame(0) }.map_err(invalid_data)?;
    Ok((_apartment, factory, stream, decoder, frame))
}

pub fn decode_full(bytes: &[u8]) -> io::Result<(RgbaImage, u32, u32)> {
    let (_apartment, factory, _stream, _decoder, frame) = open_frame(bytes)?;
    let mut width = 0;
    let mut height = 0;
    // SAFETY: The output pointers are valid mutable references for this call.
    unsafe { frame.GetSize(&mut width, &mut height) }.map_err(invalid_data)?;
    if width == 0 || height == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "la imagen tiene dimensiones inválidas",
        ));
    }
    let rect_width = i32::try_from(width)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "ancho demasiado grande"))?;
    let rect_height = i32::try_from(height)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "alto demasiado grande"))?;

    let source: IWICBitmapSource = frame.cast().map_err(invalid_data)?;
    // SAFETY: CreateFormatConverter only creates a COM converter owned here.
    let converter = unsafe { factory.CreateFormatConverter() }.map_err(invalid_data)?;
    // SAFETY: The source and converter are valid; no palette is requested.
    unsafe {
        converter.Initialize(
            &source,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            Option::<&IWICPalette>::None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
    }
    .map_err(invalid_data)?;

    let stride = width
        .checked_mul(4)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "fila demasiado grande"))?;
    let buffer_len = stride
        .checked_mul(height)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "imagen demasiado grande"))?;
    let buffer_len = usize::try_from(buffer_len)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "imagen demasiado grande"))?;
    let mut pixels = vec![0; buffer_len];
    // SAFETY: The WICRect covers the frame and the buffer has exactly width * height * 4 bytes.
    unsafe {
        converter.CopyPixels(
            &WICRect {
                X: 0,
                Y: 0,
                Width: rect_width,
                Height: rect_height,
            },
            stride,
            &mut pixels,
        )
    }
    .map_err(invalid_data)?;

    let image = RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "buffer RGBA inválido"))?;
    Ok((image, width, height))
}

pub(crate) fn fit_dimensions(
    width: u32,
    height: u32,
    max_width: u32,
    max_height: u32,
) -> (u32, u32) {
    let scale = (max_width as f64 / width as f64)
        .min(max_height as f64 / height as f64)
        .min(1.0);
    (
        ((width as f64 * scale).round() as u32).max(1),
        ((height as f64 * scale).round() as u32).max(1),
    )
}

fn native_bgra_to_rgba(native: &[u8], bytes_per_pixel: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(native.len() / bytes_per_pixel * 4);
    for pixel in native.chunks_exact(bytes_per_pixel) {
        match bytes_per_pixel {
            3 => rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]),
            4 => rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]),
            _ => unreachable!("bytes_per_pixel was validated before conversion"),
        }
    }
    rgba
}

pub fn decode_scaled(bytes: &[u8], max_width: u32, max_height: u32) -> io::Result<RgbaImage> {
    if max_width == 0 || max_height == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "el área disponible debe ser mayor que cero",
        ));
    }
    let (_apartment, _factory, _stream, _decoder, frame) = open_frame(bytes)?;
    let mut source_width = 0;
    let mut source_height = 0;
    // SAFETY: The output pointers are valid mutable references for this call.
    unsafe { frame.GetSize(&mut source_width, &mut source_height) }.map_err(invalid_data)?;
    if source_width == 0 || source_height == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "la imagen tiene dimensiones inválidas",
        ));
    }

    let (desired_width, desired_height) =
        fit_dimensions(source_width, source_height, max_width, max_height);
    let transform: IWICBitmapSourceTransform = frame.cast().map_err(invalid_data)?;
    let mut target_width = desired_width;
    let mut target_height = desired_height;
    // SAFETY: The output pointers are valid mutable references for this call.
    unsafe { transform.GetClosestSize(&mut target_width, &mut target_height) }
        .map_err(invalid_data)?;
    if target_width == 0 || target_height == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "WIC devolvió dimensiones de escalado inválidas",
        ));
    }
    if target_width > source_width || target_height > source_height {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "WIC devolvió dimensiones mayores que la imagen original",
        ));
    }

    // SAFETY: The frame is valid and owns the pixel format returned here.
    let native_format = unsafe { frame.GetPixelFormat() }.map_err(invalid_data)?;
    let bytes_per_pixel = if native_format == GUID_WICPixelFormat24bppBGR {
        3
    } else if native_format == GUID_WICPixelFormat32bppBGRA
        || native_format == GUID_WICPixelFormat32bppRGBA
    {
        4
    } else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "WIC devolvió un formato de píxel no soportado",
        ));
    };
    let rect_width = i32::try_from(target_width)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "ancho demasiado grande"))?;
    let rect_height = i32::try_from(target_height)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "alto demasiado grande"))?;
    let stride = target_width
        .checked_mul(bytes_per_pixel as u32)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "fila demasiado grande"))?;
    let buffer_len = stride
        .checked_mul(target_height)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "imagen demasiado grande"))?;
    let buffer_len = usize::try_from(buffer_len)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "imagen demasiado grande"))?;
    let mut native_pixels = vec![0; buffer_len];
    // SAFETY: The WICRect covers the target frame and the buffer has exactly
    // target_width * target_height * bytes_per_pixel bytes.
    unsafe {
        transform.CopyPixels(
            &WICRect {
                X: 0,
                Y: 0,
                Width: rect_width,
                Height: rect_height,
            },
            target_width,
            target_height,
            &native_format,
            WICBitmapTransformRotate0,
            stride,
            &mut native_pixels,
        )
    }
    .map_err(invalid_data)?;

    let rgba = if native_format == GUID_WICPixelFormat32bppRGBA {
        native_pixels
    } else {
        native_bgra_to_rgba(&native_pixels, bytes_per_pixel)
    };
    let image = RgbaImage::from_raw(target_width, target_height, rgba)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "buffer RGBA inválido"))?;
    if image.dimensions() == (desired_width, desired_height) {
        Ok(image)
    } else {
        Ok(image::imageops::resize(
            &image,
            desired_width,
            desired_height,
            image::imageops::FilterType::Lanczos3,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Cursor;
    use std::path::PathBuf;

    fn fixture_bytes() -> Vec<u8> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        fs::read(path).unwrap()
    }

    #[test]
    fn decode_full_returns_the_original_dimensions_and_rgba_image() {
        let bytes = fixture_bytes();
        let (image, width, height) = decode_full(&bytes).unwrap();
        let expected_dimensions = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap();

        assert_eq!(image.dimensions(), (width, height));
        assert_eq!((width, height), expected_dimensions);
    }

    #[test]
    fn decode_full_returns_error_for_corrupt_content() {
        assert!(decode_full(&[0, 1, 2, 3]).is_err());
    }

    #[test]
    fn decode_scaled_fits_the_available_area_without_enlarging() {
        let bytes = fixture_bytes();
        let (full, full_width, full_height) = decode_full(&bytes).unwrap();
        let max_width = 320;
        let max_height = 180;

        let scaled = decode_scaled(&bytes, max_width, max_height).unwrap();

        assert!(scaled.width() <= max_width);
        assert!(scaled.height() <= max_height);
        assert!(scaled.width() <= full_width);
        assert!(scaled.height() <= full_height);
        assert_ne!(scaled.as_raw(), full.as_raw());
    }

    #[test]
    fn decode_scaled_does_not_enlarge_a_small_image() {
        let bytes = fixture_bytes();
        let (_, full_width, full_height) = decode_full(&bytes).unwrap();

        let scaled = decode_scaled(&bytes, full_width * 2, full_height * 2).unwrap();

        assert_eq!(scaled.dimensions(), (full_width, full_height));
    }
}
