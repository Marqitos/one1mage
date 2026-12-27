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
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICBitmapSource, IWICImagingFactory,
    IWICPalette, WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
    WICRect,
};
use windows::core::Interface;

use crate::shell::com::{ComApartment, create_instance};

fn invalid_data(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

pub fn decode_full(bytes: &[u8]) -> io::Result<(RgbaImage, u32, u32)> {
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
}
