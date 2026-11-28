//! DXGI factory, swap chain, and surface management
//!
//! Provides utilities for creating DXGI factories, swap chains,
//! and managing presentation.

use windows::{
    Win32::Graphics::Dxgi::{
        Common::{
            DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
            DXGI_SAMPLE_DESC,
        },
        CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH,
        DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGIOutput, IDXGISurface,
        IDXGISwapChain1,
    },
    Win32::Foundation::{BOOL, HWND},
    Win32::Graphics::Direct3D11::ID3D11Device,
    core::Result,
};

/// Create a DXGI factory
pub fn create_factory() -> Result<IDXGIFactory2> {
    unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }
}

/// Create a swap chain for composition (DirectComposition interop)
pub fn create_swap_chain_for_composition(
    factory: &IDXGIFactory2,
    device: &ID3D11Device,
    _hwnd: HWND,
    width: u32,
    height: u32,
    buffer_count: u32,
) -> Result<IDXGISwapChain1> {
    let swap_chain_desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: BOOL(0),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: buffer_count,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    unsafe {
        factory.CreateSwapChainForComposition(
            device,
            &swap_chain_desc,
            None::<&IDXGIOutput>,
        )
    }
}

/// Create a swap chain for HWND (traditional presentation)
pub fn create_swap_chain_for_hwnd(
    factory: &IDXGIFactory2,
    device: &ID3D11Device,
    hwnd: HWND,
    width: u32,
    height: u32,
    buffer_count: u32,
) -> Result<IDXGISwapChain1> {
    let swap_chain_desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: BOOL(0),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: buffer_count,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    unsafe {
        factory.CreateSwapChainForHwnd(
            device,
            hwnd,
            &swap_chain_desc,
            None,
            None,
        )
    }
}

/// Resize swap chain buffers
pub fn resize_swap_chain(
    swap_chain: &IDXGISwapChain1,
    width: u32,
    height: u32,
) -> Result<()> {
    if width == 0 || height == 0 {
        return Ok(());
    }
    unsafe {
        swap_chain.ResizeBuffers(
            0,
            width,
            height,
            DXGI_FORMAT_UNKNOWN,
            DXGI_SWAP_CHAIN_FLAG(0),
        )
    }
}

/// Get the back buffer surface
pub fn get_back_buffer(swap_chain: &IDXGISwapChain1) -> Result<IDXGISurface> {
    unsafe { swap_chain.GetBuffer(0) }
}

/// Present the swap chain
pub fn present(swap_chain: &IDXGISwapChain1, sync_interval: u32) -> Result<()> {
    unsafe { swap_chain.Present(sync_interval, DXGI_PRESENT(0)).ok() }
}