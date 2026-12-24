//! Direct3D11 + Direct2D + DirectComposition resource acquisition.

use windows::core::Interface;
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
use windows::Win32::Graphics::DirectWrite::{IDWriteFactory, IDWriteTextFormat};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGIOutput, IDXGISwapChain1, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

use super::geometry::GeometryCache;
use super::text_format::create_text_format;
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
    // SAFETY: `hwnd` is a live overlay window, and all resources created here are
    // returned in `GpuResources` and used only on this same UI thread.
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
// SAFETY: caller must pass a live overlay `HWND` owned by the current UI thread
// and keep the returned resources on that same thread, since Direct2D is single-threaded.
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
    // SAFETY: `None` selects the default adapter, `feature_levels` is a valid
    // borrowable slice, and the out-pointers target initialized stack locals whose
    // interfaces are null-checked immediately below.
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
    // SAFETY: `dxgi_device` is a live `IDXGIDevice` obtained from the D3D11 device.
    let dxgi_adapter = unsafe { dxgi_device.GetAdapter() }?;
    // SAFETY: `dxgi_adapter` is a live DXGI adapter and `IDXGIFactory2` is a valid
    // parent interface; the returned factory is a reference-counted COM pointer.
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
    // SAFETY: `dxgi_factory` and `dxgi_device` are live; `desc` is a fully
    // initialized composition swap-chain descriptor and no output is supplied.
    let swapchain = unsafe {
        dxgi_factory.CreateSwapChainForComposition(&dxgi_device, &desc, None::<&IDXGIOutput>)
    }?;

    // SAFETY: `dxgi_device` is a live DXGI device suitable for DirectComposition.
    let dcomp_device: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi_device) }?;
    // SAFETY: `dcomp_device` is live and `hwnd` is the overlay window created on
    // this thread; `BOOL(1)` requests topmost composition targeting.
    let dcomp_target = unsafe { dcomp_device.CreateTargetForHwnd(hwnd, BOOL(1)) }?;
    // SAFETY: `dcomp_device` is a live DirectComposition device.
    let dcomp_visual = unsafe { dcomp_device.CreateVisual() }?;
    // SAFETY: all four interfaces are live COM objects; the swap chain becomes the
    // visual content, the visual becomes the window target root, and `Commit`
    // atomically applies that visual tree to the overlay window.
    unsafe {
        dcomp_visual.SetContent(&swapchain)?;
        dcomp_target.SetRoot(&dcomp_visual)?;
        dcomp_device.Commit()?;
    }

    // SAFETY: single-threaded factory creation takes no borrowed inputs and
    // returns a new COM interface owned by `GpuResources`.
    let d2d_factory: ID2D1Factory1 =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
    // SAFETY: `d2d_factory` and `dxgi_device` are live on this UI thread, and the
    // resulting Direct2D device shares the DXGI device's lifetime via COM ownership.
    let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device) }?;
    // SAFETY: `d2d_device` is live and `D2D1_DEVICE_CONTEXT_OPTIONS_NONE` is a
    // valid option flag for a single-threaded device context.
    let d2d_context = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }?;
    // SAFETY: `d2d_context` is a live Direct2D context owned by this UI thread;
    // setting DPI only updates its rendering transform.
    unsafe { d2d_context.SetDpi(96.0, 96.0) };
    // SAFETY: `d2d_context` is live, the white color is stack-owned and copied,
    // and `None` requests no custom brush properties.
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
// SAFETY: caller must pass `GpuResources` created on the current thread and must
// use the returned brush reference before any other `set_brush` call mutates it.
pub(super) unsafe fn set_brush(
    resources: &GpuResources,
    color: D2D1_COLOR_F,
) -> &ID2D1SolidColorBrush {
    // SAFETY: `resources.brush` is a live `ID2D1SolidColorBrush` owned by the
    // same single-threaded context, and `color` is copied into the brush.
    unsafe { resources.brush.SetColor(&color) };
    &resources.brush
}
