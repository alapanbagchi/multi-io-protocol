//! DirectWrite factory and fallback text-format setup for overlay labels.

use windows::core::PCWSTR;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL,
};

/// Creates the shared DirectWrite factory and "Segoe UI" text format, if available.
pub(super) fn create_text_format() -> Option<(IDWriteFactory, IDWriteTextFormat)> {
    // SAFETY: `DWRITE_FACTORY_TYPE_SHARED` is a valid factory type and the call
    // takes no pointers or borrowed data; the returned interface is reference-counted.
    let factory: IDWriteFactory = match unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) } {
        Ok(factory) => factory,
        Err(error) => {
            tracing::warn!(%error, "DirectWrite unavailable; overlay text will be skipped");
            return None;
        }
    };
    let family: Vec<u16> = "Segoe UI".encode_utf16().chain(Some(0)).collect();
    let locale: Vec<u16> = "en-US".encode_utf16().chain(Some(0)).collect();
    // SAFETY: `family` and `locale` are NUL-terminated UTF-16 stack buffers alive
    // for the call, `None` requests the system font collection, and the numeric
    // weight/style/stretch values are valid DWRITE constants.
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
