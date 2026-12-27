//! Direct3D 11 device and context management
//!
//! Provides utilities for creating and managing D3D11 devices with
//! BGRA support for Direct2D interop.

use windows::{
    Win32::Graphics::Direct3D::{
        D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0,
        D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0,
    },
    Win32::Graphics::Direct3D11::{
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
        ID3D11DeviceContext,
    },
    core::Result,
};

/// Create a D3D11 device with BGRA support for Direct2D interop
pub fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let feature_levels = [
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&feature_levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    let device = device.ok_or_else(windows::core::Error::from_win32)?;
    let context = context.ok_or_else(windows::core::Error::from_win32)?;
    Ok((device, context))
}

/// Create a D3D11 device with specific feature level
pub fn create_device_with_feature_level(
    feature_level: D3D_FEATURE_LEVEL,
) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[feature_level]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    let device = device.ok_or_else(windows::core::Error::from_win32)?;
    let context = context.ok_or_else(windows::core::Error::from_win32)?;
    Ok((device, context))
}

/// Check if a D3D feature level is supported
pub fn is_feature_level_supported(feature_level: D3D_FEATURE_LEVEL) -> bool {
    let mut device = None;
    let mut context = None;
    let result = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[feature_level]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    };
    result.is_ok()
}

/// Get the highest supported feature level
pub fn get_highest_supported_feature_level() -> Option<D3D_FEATURE_LEVEL> {
    [
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ]
    .into_iter()
    .find(|&level| is_feature_level_supported(level))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d3d_device_helpers_execute_without_panicking() {
        let _ = create_device();
        let _ = create_device_with_feature_level(D3D_FEATURE_LEVEL_11_0);
        let _ = is_feature_level_supported(D3D_FEATURE_LEVEL_11_0);
        let _ = get_highest_supported_feature_level();
    }
}
