//! Bounded UI Automation element-tree inspection using cached property reads.

use std::collections::VecDeque;

use mio_proto::{
    Rect, UiElementInfo, UI_PATTERN_INVOKE, UI_PATTERN_SCROLL, UI_PATTERN_SELECT,
    UI_PATTERN_TOGGLE, UI_PATTERN_VALUE,
};
use windows::Win32::UI::Accessibility::{
    AutomationElementMode_Full, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition,
    IUIAutomationElement, IUIAutomationElementArray, TreeScope, TreeScope_Children,
    TreeScope_Element, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId,
    UIA_ControlTypePropertyId, UIA_IsInvokePatternAvailablePropertyId,
    UIA_IsScrollPatternAvailablePropertyId, UIA_IsSelectionItemPatternAvailablePropertyId,
    UIA_IsTogglePatternAvailablePropertyId, UIA_IsValuePatternAvailablePropertyId,
    UIA_NamePropertyId, UIA_PROPERTY_ID,
};

use super::control_types::control_type_name;
use crate::raii::u64_to_hwnd;

const MAX_VISITED_NODES: usize = 4096;

const CACHED_PROPERTIES: [UIA_PROPERTY_ID; 9] = [
    UIA_AutomationIdPropertyId,
    UIA_NamePropertyId,
    UIA_ControlTypePropertyId,
    UIA_BoundingRectanglePropertyId,
    UIA_IsInvokePatternAvailablePropertyId,
    UIA_IsValuePatternAvailablePropertyId,
    UIA_IsTogglePatternAvailablePropertyId,
    UIA_IsSelectionItemPatternAvailablePropertyId,
    UIA_IsScrollPatternAvailablePropertyId,
];

/// Builds a reusable full-mode cache request for control-view element and
/// immediate-child properties, so inspection avoids per-property COM calls.
pub(super) fn build_cache_request(
    automation: &IUIAutomation,
) -> std::result::Result<IUIAutomationCacheRequest, String> {
    // SAFETY: `automation` is a live interface pointer.
    let request = unsafe { automation.CreateCacheRequest() }
        .map_err(|err| format!("CreateCacheRequest: {err}"))?;
    // SAFETY: `automation` is a live interface pointer.
    let condition: IUIAutomationCondition = unsafe { automation.ControlViewCondition() }
        .map_err(|err| format!("ControlViewCondition: {err}"))?;
    let scope = TreeScope(TreeScope_Element.0 | TreeScope_Children.0);
    // SAFETY: `request` and `condition` are live COM interfaces.
    unsafe {
        request.SetTreeScope(scope).map_err(|err| err.message())?;
        request
            .SetTreeFilter(&condition)
            .map_err(|err| format!("SetTreeFilter: {err}"))?;
        request
            .SetAutomationElementMode(AutomationElementMode_Full)
            .map_err(|err| format!("SetAutomationElementMode: {err}"))?;
        for property in CACHED_PROPERTIES {
            request
                .AddProperty(property)
                .map_err(|err| format!("AddProperty {:?}: {err}", property))?;
        }
    }
    Ok(request)
}

/// Traverses a window's control view in breadth-first document order up to
/// `max_depth` and `max_elements`, skipping unnamed wrapper containers so
/// deeply nested accessibility trees do not starve leaf controls.
pub(super) fn inspect_window(
    automation: &IUIAutomation,
    cache_request: &IUIAutomationCacheRequest,
    hwnd_raw: u64,
    max_depth: u8,
    max_elements: u16,
) -> std::result::Result<Vec<UiElementInfo>, String> {
    let hwnd = u64_to_hwnd(hwnd_raw).ok_or_else(|| "invalid window handle".to_owned())?;
    // SAFETY: `automation`, `cache_request`, and `hwnd` are valid for this call.
    let root = unsafe { automation.ElementFromHandleBuildCache(hwnd, cache_request) }
        .map_err(|err| err.message())?;
    let limit = usize::from(max_elements);
    let mut elements = Vec::new();
    let mut queue = VecDeque::from([(root, 0u8)]);
    let mut visited = 0usize;
    while let Some((element, depth)) = queue.pop_front() {
        if elements.len() >= limit || visited >= MAX_VISITED_NODES {
            break;
        }
        visited += 1;
        let info = describe_cached_element(&element, depth);
        let expand = depth < max_depth && !is_leaf_control_type(&info.control_type);
        if depth == 0 || !is_empty_wrapper(&info) {
            elements.push(info);
        }
        if expand {
            enqueue_children(&element, cache_request, depth, &mut queue);
        }
    }
    Ok(elements)
}

fn enqueue_children(
    element: &IUIAutomationElement,
    cache_request: &IUIAutomationCacheRequest,
    depth: u8,
    queue: &mut VecDeque<(IUIAutomationElement, u8)>,
) {
    let children = if depth == 0 {
        // Root cache was populated by ElementFromHandleBuildCache.
        // SAFETY: `element` is a live cached UIA element.
        unsafe { element.GetCachedChildren() }
    } else {
        // SAFETY: `element` and `cache_request` are live UIA interfaces.
        let updated = unsafe { element.BuildUpdatedCache(cache_request) };
        let Ok(updated) = updated else {
            return;
        };
        // SAFETY: `updated` is a live cached UIA element.
        unsafe { updated.GetCachedChildren() }
    };
    if let Ok(children) = children {
        push_cached_children(&children, depth, queue);
    }
}

fn push_cached_children(
    children: &IUIAutomationElementArray,
    depth: u8,
    queue: &mut VecDeque<(IUIAutomationElement, u8)>,
) {
    // SAFETY: `children` is a live cached UIA element array.
    let count = unsafe { children.Length() }.unwrap_or(0).max(0);
    let next_depth = depth.saturating_add(1);
    for index in 0..count {
        // SAFETY: `children` is live and `index` is within its reported length.
        if let Ok(child) = unsafe { children.GetElement(index) } {
            queue.push_back((child, next_depth));
        }
    }
}

fn is_leaf_control_type(control_type: &str) -> bool {
    matches!(control_type, "Text" | "Image" | "Separator")
}

fn is_empty_wrapper(info: &UiElementInfo) -> bool {
    info.name.is_empty()
        && info.automation_id.is_empty()
        && info.patterns == 0
        && matches!(info.control_type.as_str(), "Pane" | "Group" | "Custom")
}

fn describe_cached_element(element: &IUIAutomationElement, depth: u8) -> UiElementInfo {
    // SAFETY: `element` is a live cached UIA element.
    let automation_id = unsafe { element.CachedAutomationId() }
        .map(|value| value.to_string())
        .unwrap_or_default();
    // SAFETY: `element` is a live cached UIA element.
    let name = unsafe { element.CachedName() }
        .map(|value| value.to_string())
        .unwrap_or_default();
    // SAFETY: `element` is a live cached UIA element.
    let control_type = unsafe { element.CachedControlType() }
        .map(|id| control_type_name(id.0).to_owned())
        .unwrap_or_default();
    // SAFETY: `element` is a live cached UIA element.
    let bounds = unsafe { element.CachedBoundingRectangle() }
        .map(|rect| Rect {
            x: rect.left,
            y: rect.top,
            width: u32::try_from(rect.right.saturating_sub(rect.left)).unwrap_or(0),
            height: u32::try_from(rect.bottom.saturating_sub(rect.top)).unwrap_or(0),
        })
        .unwrap_or_default();
    UiElementInfo {
        automation_id,
        name,
        control_type,
        bounds,
        patterns: cached_patterns(element),
        depth,
    }
}

fn cached_patterns(element: &IUIAutomationElement) -> u32 {
    let mut patterns = 0u32;
    if cached_bool(element, UIA_IsInvokePatternAvailablePropertyId) {
        patterns |= UI_PATTERN_INVOKE;
    }
    if cached_bool(element, UIA_IsValuePatternAvailablePropertyId) {
        patterns |= UI_PATTERN_VALUE;
    }
    if cached_bool(element, UIA_IsTogglePatternAvailablePropertyId) {
        patterns |= UI_PATTERN_TOGGLE;
    }
    if cached_bool(element, UIA_IsSelectionItemPatternAvailablePropertyId) {
        patterns |= UI_PATTERN_SELECT;
    }
    if cached_bool(element, UIA_IsScrollPatternAvailablePropertyId) {
        patterns |= UI_PATTERN_SCROLL;
    }
    patterns
}

fn cached_bool(element: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> bool {
    // SAFETY: `element` is a live cached UIA element and `property` was cached.
    unsafe { element.GetCachedPropertyValue(property) }
        .ok()
        .and_then(|value| bool::try_from(&value).ok())
        .unwrap_or(false)
}
