//! DirectComposition device, target, and visual management
//!
//! Provides utilities for creating DirectComposition devices,
//! targets for HWND, and visuals for independent visual tree.

use windows::{
    Win32::Graphics::DirectComposition::{
        DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget,
        IDCompositionVisual,
    },
    Win32::Graphics::Dxgi::IDXGIDevice,
    Win32::Foundation::{BOOL, HWND},
    core::Result,
};

/// Create a DirectComposition device from a DXGI device
pub fn create_device(dxgi_device: &IDXGIDevice) -> Result<IDCompositionDevice> {
    unsafe { DCompositionCreateDevice(dxgi_device) }
}

/// Create a composition target for an HWND
pub fn create_target_for_hwnd(
    device: &IDCompositionDevice,
    hwnd: HWND,
    topmost: bool,
) -> Result<IDCompositionTarget> {
    unsafe { device.CreateTargetForHwnd(hwnd, BOOL(topmost as i32)) }
}

/// Create a visual
pub fn create_visual(device: &IDCompositionDevice) -> Result<IDCompositionVisual> {
    unsafe { device.CreateVisual() }
}

/// Set visual content to a swap chain
pub fn set_visual_content(
    visual: &IDCompositionVisual,
    swap_chain: &windows::Win32::Graphics::Dxgi::IDXGISwapChain1,
) -> Result<()> {
    unsafe { visual.SetContent(swap_chain) }
}

/// Set the root visual on a target
pub fn set_root_visual(
    target: &IDCompositionTarget,
    visual: &IDCompositionVisual,
) -> Result<()> {
    unsafe { target.SetRoot(visual) }
}

/// Commit composition changes
pub fn commit(device: &IDCompositionDevice) -> Result<()> {
    unsafe { device.Commit() }
}

/// Helper to set up full composition chain: device -> target -> visual -> swap chain
pub fn setup_composition_chain(
    dxgi_device: &IDXGIDevice,
    hwnd: HWND,
    swap_chain: &windows::Win32::Graphics::Dxgi::IDXGISwapChain1,
    topmost: bool,
) -> Result<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)> {
    let comp_device = create_device(dxgi_device)?;
    let target = create_target_for_hwnd(&comp_device, hwnd, topmost)?;
    let visual = create_visual(&comp_device)?;
    set_visual_content(&visual, swap_chain)?;
    set_root_visual(&target, &visual)?;
    commit(&comp_device)?;
    Ok((comp_device, target, visual))
}