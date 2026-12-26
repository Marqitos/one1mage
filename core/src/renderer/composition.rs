//! DirectComposition device, target, and visual management
//!
//! Provides utilities for creating DirectComposition devices,
//! targets for HWND, and visuals for independent visual tree.

use windows::{
    Win32::Foundation::{BOOL, HWND},
    Win32::Graphics::DirectComposition::{
        DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
    },
    Win32::Graphics::Dxgi::IDXGIDevice,
    core::Result,
};

/// Helper to set up full composition chain: device -> target -> visual -> swap chain
pub fn setup_composition_chain(
    dxgi_device: &IDXGIDevice,
    hwnd: HWND,
    swap_chain: &windows::Win32::Graphics::Dxgi::IDXGISwapChain1,
    topmost: bool,
) -> Result<(
    IDCompositionDevice,
    IDCompositionTarget,
    IDCompositionVisual,
)> {
    // Create a DirectComposition device from a DXGI device
    let comp_device: IDCompositionDevice = unsafe { DCompositionCreateDevice(dxgi_device) }?;
    // Create a composition target for an HWND
    let target: IDCompositionTarget =
        unsafe { comp_device.CreateTargetForHwnd(hwnd, BOOL(topmost as i32)) }?;
    // Create a visual
    let visual: IDCompositionVisual = unsafe { comp_device.CreateVisual() }?;
    // Set visual content to a swap chain
    unsafe { visual.SetContent(swap_chain) }?;
    // Set the root visual on a target
    unsafe { target.SetRoot(&visual) }?;
    // Commit composition changes
    unsafe { comp_device.Commit() }?;

    Ok((comp_device, target, visual))
}
