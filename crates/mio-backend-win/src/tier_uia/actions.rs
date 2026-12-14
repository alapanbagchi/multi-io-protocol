//! UIA element lookup and control-pattern action helpers.

use mio_proto::SemanticActionKind;
use windows::core::{Error, Result, VARIANT};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationScrollItemPattern, IUIAutomationScrollPattern, IUIAutomationSelectionItemPattern,
    IUIAutomationTogglePattern, IUIAutomationValuePattern, ScrollAmount,
    ScrollAmount_LargeDecrement, ScrollAmount_LargeIncrement, ScrollAmount_NoAmount,
    ScrollAmount_SmallDecrement, ScrollAmount_SmallIncrement, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_InvokePatternId, UIA_NamePropertyId, UIA_ScrollItemPatternId,
    UIA_ScrollPatternId, UIA_SelectionItemPatternId, UIA_TogglePatternId, UIA_ValuePatternId,
    UIA_PROPERTY_ID,
};

use super::locator::{parse_locator, LocatorKind};
use crate::raii::u64_to_hwnd;

pub(super) fn invoke_at_point(
    automation: &IUIAutomation,
    px: i32,
    py: i32,
) -> std::result::Result<(), String> {
    let result = with_point(automation, px, py, |element| unsafe {
        let pattern: IUIAutomationInvokePattern =
            element.GetCurrentPatternAs(UIA_InvokePatternId)?;
        pattern.Invoke()
    });
    result.map_err(format_error)
}

pub(super) fn set_value_at_point(
    automation: &IUIAutomation,
    px: i32,
    py: i32,
    text: &str,
    replace: bool,
) -> std::result::Result<(), String> {
    let result = with_point(automation, px, py, |element| {
        // SAFETY: `element` is a live UIA element from ElementFromPoint.
        let pattern: IUIAutomationValuePattern =
            unsafe { element.GetCurrentPatternAs(UIA_ValuePatternId) }?;
        let value = if replace {
            text.to_owned()
        } else {
            // SAFETY: `pattern` is a live ValuePattern; append to current value.
            unsafe { pattern.CurrentValue() }
                .map_or_else(|_| text.to_owned(), |value| format!("{value}{text}"))
        };
        let bstr = windows::core::BSTR::from(value.as_str());
        // SAFETY: `pattern` is a live ValuePattern and `bstr` is a valid BSTR.
        unsafe { pattern.SetValue(&bstr) }
    });
    result.map_err(format_error)
}

pub(super) fn toggle_at_point(
    automation: &IUIAutomation,
    px: i32,
    py: i32,
) -> std::result::Result<(), String> {
    let result = with_point(automation, px, py, |element| unsafe {
        let pattern: IUIAutomationTogglePattern =
            element.GetCurrentPatternAs(UIA_TogglePatternId)?;
        pattern.Toggle()
    });
    result.map_err(format_error)
}

pub(super) fn scroll_at_point(
    automation: &IUIAutomation,
    px: i32,
    py: i32,
    dx: f32,
    dy: f32,
) -> std::result::Result<(), String> {
    let horizontal = scroll_amount(dx);
    let vertical = scroll_amount(dy);
    let result = with_point(automation, px, py, |element| {
        // SAFETY: `element` is a live UIA element from ElementFromPoint.
        let pattern: IUIAutomationScrollPattern =
            unsafe { element.GetCurrentPatternAs(UIA_ScrollPatternId) }?;
        unsafe { pattern.Scroll(horizontal, vertical) }
    });
    result.map_err(format_error)
}

pub(super) fn semantic_action(
    automation: &IUIAutomation,
    hwnd: Option<u64>,
    px: i32,
    py: i32,
    action: SemanticActionKind,
    locator: &[u8],
) -> std::result::Result<(), String> {
    let element = resolve_element(automation, hwnd, px, py, locator).map_err(format_error)?;
    let result: Result<()> = match action {
        SemanticActionKind::Invoke => invoke_element(&element),
        SemanticActionKind::Focus => unsafe { element.SetFocus() },
        SemanticActionKind::ScrollIntoView => scroll_into_view(&element),
        SemanticActionKind::Toggle => toggle_element(&element),
        SemanticActionKind::Select => select_element(&element),
    };
    result.map_err(format_error)
}

fn invoke_element(element: &IUIAutomationElement) -> Result<()> {
    // SAFETY: `element` is a live UIA element.
    let pattern: IUIAutomationInvokePattern =
        unsafe { element.GetCurrentPatternAs(UIA_InvokePatternId) }?;
    unsafe { pattern.Invoke() }
}

fn scroll_into_view(element: &IUIAutomationElement) -> Result<()> {
    // SAFETY: `element` is a live UIA element.
    let pattern: IUIAutomationScrollItemPattern =
        unsafe { element.GetCurrentPatternAs(UIA_ScrollItemPatternId) }?;
    unsafe { pattern.ScrollIntoView() }
}

fn toggle_element(element: &IUIAutomationElement) -> Result<()> {
    // SAFETY: `element` is a live UIA element.
    let pattern: IUIAutomationTogglePattern =
        unsafe { element.GetCurrentPatternAs(UIA_TogglePatternId) }?;
    unsafe { pattern.Toggle() }
}

fn select_element(element: &IUIAutomationElement) -> Result<()> {
    // SAFETY: `element` is a live UIA element.
    let pattern: IUIAutomationSelectionItemPattern =
        unsafe { element.GetCurrentPatternAs(UIA_SelectionItemPatternId) }?;
    unsafe { pattern.Select() }
}

fn with_point<F>(automation: &IUIAutomation, px: i32, py: i32, action: F) -> Result<()>
where
    F: FnOnce(&IUIAutomationElement) -> Result<()>,
{
    // SAFETY: `automation` is a live interface pointer.
    let element = unsafe { automation.ElementFromPoint(POINT { x: px, y: py }) }?;
    action(&element)
}

fn scroll_amount(delta: f32) -> ScrollAmount {
    if delta > 0.0 {
        if delta >= 3.0 {
            ScrollAmount_LargeIncrement
        } else {
            ScrollAmount_SmallIncrement
        }
    } else if delta < 0.0 {
        if delta <= -3.0 {
            ScrollAmount_LargeDecrement
        } else {
            ScrollAmount_SmallDecrement
        }
    } else {
        ScrollAmount_NoAmount
    }
}

fn resolve_element(
    automation: &IUIAutomation,
    hwnd: Option<u64>,
    px: i32,
    py: i32,
    locator: &[u8],
) -> Result<IUIAutomationElement> {
    let hwnd = hwnd.and_then(u64_to_hwnd);
    if let Some(hwnd) = hwnd {
        if let Ok(text) = std::str::from_utf8(locator) {
            if !text.trim().is_empty() {
                let root = unsafe { automation.ElementFromHandle(hwnd) }?;
                if let Some(found) = find_locator_element(automation, &root, text) {
                    return Ok(found);
                }
            }
        }
    }
    if px != 0 || py != 0 {
        // SAFETY: `automation` is a live interface pointer.
        return unsafe { automation.ElementFromPoint(POINT { x: px, y: py }) };
    }
    if let Some(hwnd) = hwnd {
        // SAFETY: `hwnd` came from a validated u64 window identifier.
        return unsafe { automation.ElementFromHandle(hwnd) };
    }
    Err(Error::from(windows::Win32::Foundation::E_INVALIDARG))
}

fn find_locator_element(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    locator: &str,
) -> Option<IUIAutomationElement> {
    let (kind, value) = parse_locator(locator);
    if value.is_empty() {
        return None;
    }
    match kind {
        LocatorKind::AutomationId => {
            find_by_property(automation, root, UIA_AutomationIdPropertyId, value).ok()
        }
        LocatorKind::Name => find_by_property(automation, root, UIA_NamePropertyId, value).ok(),
        LocatorKind::Plain => find_by_property(automation, root, UIA_AutomationIdPropertyId, value)
            .ok()
            .or_else(|| find_by_property(automation, root, UIA_NamePropertyId, value).ok()),
    }
}

fn find_by_property(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    property: UIA_PROPERTY_ID,
    value: &str,
) -> Result<IUIAutomationElement> {
    let variant = VARIANT::from(value);
    let condition = unsafe { automation.CreatePropertyCondition(property, &variant) }?;
    unsafe { root.FindFirst(TreeScope_Descendants, &condition) }
}

fn format_error(err: Error) -> String {
    err.message()
}
