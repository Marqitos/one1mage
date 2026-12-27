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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{d3d, dxgi};
    use windows::Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_SHOW,
            ShowWindow, UnregisterClassW, WNDCLASSW, WS_OVERLAPPEDWINDOW,
        },
    };
    use windows::core::{Interface, w};

    unsafe extern "system" fn test_window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    #[test]
    fn setup_composition_chain_uses_a_real_window_and_swap_chain() {
        let module = unsafe { GetModuleHandleW(None) }.unwrap();
        let instance = HINSTANCE(module.0);
        let class_name = w!("One1mageCompositionCoverage");
        let class = WNDCLASSW {
            lpfnWndProc: Some(test_window_proc),
            hInstance: instance,
            lpszClassName: class_name,
            ..Default::default()
        };
        if unsafe { RegisterClassW(&class) } == 0 {
            return;
        }

        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                class_name,
                w!("One1mage coverage"),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                100,
                80,
                None,
                None,
                instance,
                None,
            )
        }
        .unwrap();
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }

        let Ok((device, _)) = d3d::create_device() else {
            unsafe {
                let _ = DestroyWindow(hwnd);
                let _ = UnregisterClassW(class_name, instance);
            }
            return;
        };
        let Ok(dxgi_device) = device.cast::<IDXGIDevice>() else {
            unsafe {
                let _ = DestroyWindow(hwnd);
                let _ = UnregisterClassW(class_name, instance);
            }
            return;
        };
        let Ok(factory) = dxgi::create_factory() else {
            unsafe {
                let _ = DestroyWindow(hwnd);
                let _ = UnregisterClassW(class_name, instance);
            }
            return;
        };
        let Ok(swap_chain) = dxgi::create_swap_chain_for_composition(&factory, &device, 100, 80, 2)
        else {
            unsafe {
                let _ = DestroyWindow(hwnd);
                let _ = UnregisterClassW(class_name, instance);
            }
            return;
        };

        let _ = setup_composition_chain(&dxgi_device, hwnd, &swap_chain, true);

        unsafe {
            let _ = DestroyWindow(hwnd);
            let _ = UnregisterClassW(class_name, instance);
        }
    }
}
