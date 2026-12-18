//! Direct3D11 + Direct2D + DirectComposition resource acquisition.

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{BOOL, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, ID2D1SolidColorBrush,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGIOutput, IDXGISwapChain1, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

use super::geometry::GeometryCache;
use crate::error::OverlayError;

/// Owned GPU composition resources for one overlay window.
pub(super) struct GpuResources {
    _d3d_device: ID3D11Device,
    _d3d_context: ID3D11DeviceContext,
    _dxgi_device: IDXGIDevice,
    _d2d_device: ID2D1Device,
    _d2d_factory: ID2D1Factory1,
    pub(super) d2d_context: ID2D1DeviceContext,
    pub(super) brush: ID2D1SolidColorBrush,
    pub(super) geometry: GeometryCache,
    pub(super) swapchain: IDXGISwapChain1,
    pub(super) dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    _dwrite_factory: Option<IDWriteFactory>,
    pub(super) text_format: Option<IDWriteTextFormat>,
    pub(super) origin_x: f32,
    pub(super) origin_y: f32,
}

impl std::fmt::Debug for GpuResources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuResources")
            .field("origin_x", &self.origin_x)
            .field("origin_y", &self.origin_y)
            .field("has_text_format", &self.text_format.is_some())
            .finish_non_exhaustive()
    }
}

/// Builds GPU resources, or logs a warning and returns `None` for the no-op fallback.
pub(super) fn try_create_resources(
    hwnd: HWND,
    width: u32,
    height: u32,
    origin_x: f32,
    origin_y: f32,
) -> Option<GpuResources> {
    match unsafe { create_resources(hwnd, width, height, origin_x, origin_y) } {
        Ok(gpu) => Some(gpu),
        Err(error) => {
            tracing::warn!(
                %error,
                "DirectComposition/Direct2D overlay unavailable; using no-op draw fallback"
            );
            None
        }
    }
}

/// Builds D3D11, DXGI swap-chain, Direct2D, DirectComposition, and text resources.
pub(super) unsafe fn create_resources(
    hwnd: HWND,
    width: u32,
    height: u32,
    origin_x: f32,
    origin_y: f32,
) -> Result<GpuResources, OverlayError> {
    let (mut d3d_device, mut d3d_context) = (None, None);
    let feature_levels = [
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    unsafe {
        D3D11CreateDevice(
            None::<&IDXGIAdapter>,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&feature_levels),
            D3D11_SDK_VERSION,
            Some(&mut d3d_device),
            None,
            Some(&mut d3d_context),
        )
    }
    .map_err(|e| OverlayError::Graphics(format!("D3D11CreateDevice failed: {e}")))?;
    let d3d_device: ID3D11Device =
        d3d_device.ok_or_else(|| OverlayError::Graphics("D3D11 device pointer was null".into()))?;
    let d3d_context: ID3D11DeviceContext = d3d_context
        .ok_or_else(|| OverlayError::Graphics("D3D11 context pointer was null".into()))?;

    let dxgi_device: IDXGIDevice = d3d_device.cast()?;
    let dxgi_adapter = unsafe { dxgi_device.GetAdapter() }?;
    let dxgi_factory: IDXGIFactory2 = unsafe { dxgi_adapter.GetParent() }?;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width.max(1),
        Height: height.max(1),
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: BOOL(0),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    let swapchain = unsafe {
        dxgi_factory.CreateSwapChainForComposition(&dxgi_device, &desc, None::<&IDXGIOutput>)
    }?;

    let dcomp_device: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi_device) }?;
    let dcomp_target = unsafe { dcomp_device.CreateTargetForHwnd(hwnd, BOOL(1)) }?;
    let dcomp_visual = unsafe { dcomp_device.CreateVisual() }?;
    unsafe {
        dcomp_visual.SetContent(&swapchain)?;
        dcomp_target.SetRoot(&dcomp_visual)?;
        dcomp_device.Commit()?;
    }

    let d2d_factory: ID2D1Factory1 =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
    let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device) }?;
    let d2d_context = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }?;
    unsafe { d2d_context.SetDpi(96.0, 96.0) };
    let brush = unsafe {
        d2d_context.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            None,
        )
    }?;
    let geometry = GeometryCache::new(&d2d_factory)?;
    let (dwrite_factory, text_format) = match create_text_format() {
        Some((factory, format)) => (Some(factory), Some(format)),
        None => (None, None),
    };

    Ok(GpuResources {
        _d3d_device: d3d_device,
        _d3d_context: d3d_context,
        _dxgi_device: dxgi_device,
        _d2d_device: d2d_device,
        _d2d_factory: d2d_factory,
        d2d_context,
        brush,
        geometry,
        swapchain,
        dcomp_device,
        _dcomp_target: dcomp_target,
        _dcomp_visual: dcomp_visual,
        _dwrite_factory: dwrite_factory,
        text_format,
        origin_x,
        origin_y,
    })
}

/// Updates the reusable solid brush color and returns it for an immediate draw.
pub(super) unsafe fn set_brush(
    resources: &GpuResources,
    color: D2D1_COLOR_F,
) -> &ID2D1SolidColorBrush {
    unsafe { resources.brush.SetColor(&color) };
    &resources.brush
}

fn create_text_format() -> Option<(IDWriteFactory, IDWriteTextFormat)> {
    let factory: IDWriteFactory = match unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) } {
        Ok(factory) => factory,
        Err(error) => {
            tracing::warn!(%error, "DirectWrite unavailable; overlay text will be skipped");
            return None;
        }
    };
    let family: Vec<u16> = "Segoe UI".encode_utf16().chain(Some(0)).collect();
    let locale: Vec<u16> = "en-US".encode_utf16().chain(Some(0)).collect();
    let format = unsafe {
        factory.CreateTextFormat(
            PCWSTR::from_raw(family.as_ptr()),
            None::<&IDWriteFontCollection>,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.0,
            PCWSTR::from_raw(locale.as_ptr()),
        )
    };
    match format {
        Ok(format) => Some((factory, format)),
        Err(error) => {
            tracing::warn!(%error, "DirectWrite CreateTextFormat failed; text skipped");
            None
        }
    }
}
