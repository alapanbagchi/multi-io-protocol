//! Bounded UI Automation element-tree inspection.

use std::collections::VecDeque;

use mio_proto::{
    Rect, UiElementInfo, UI_PATTERN_INVOKE, UI_PATTERN_SCROLL, UI_PATTERN_SELECT,
    UI_PATTERN_TOGGLE, UI_PATTERN_VALUE,
};
use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationElement, UIA_ButtonControlTypeId, UIA_CalendarControlTypeId,
    UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_CustomControlTypeId,
    UIA_DataItemControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    UIA_GroupControlTypeId, UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId,
    UIA_HyperlinkControlTypeId, UIA_ImageControlTypeId, UIA_IsInvokePatternAvailablePropertyId,
    UIA_IsScrollPatternAvailablePropertyId, UIA_IsSelectionItemPatternAvailablePropertyId,
    UIA_IsTogglePatternAvailablePropertyId, UIA_IsValuePatternAvailablePropertyId,
    UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_MenuBarControlTypeId,
    UIA_MenuControlTypeId, UIA_MenuItemControlTypeId, UIA_PaneControlTypeId,
    UIA_ProgressBarControlTypeId, UIA_RadioButtonControlTypeId, UIA_ScrollBarControlTypeId,
    UIA_SeparatorControlTypeId, UIA_SliderControlTypeId, UIA_SpinnerControlTypeId,
    UIA_SplitButtonControlTypeId, UIA_StatusBarControlTypeId, UIA_TabControlTypeId,
    UIA_TabItemControlTypeId, UIA_TableControlTypeId, UIA_TextControlTypeId,
    UIA_ThumbControlTypeId, UIA_TitleBarControlTypeId, UIA_ToolBarControlTypeId,
    UIA_ToolTipControlTypeId, UIA_TreeControlTypeId, UIA_TreeItemControlTypeId,
    UIA_WindowControlTypeId, UIA_PROPERTY_ID,
};

use crate::raii::u64_to_hwnd;

const MAX_VISITED_NODES: usize = 4096;

/// Traverses a window's control view in breadth-first document order up to
/// `max_depth` and `max_elements`, skipping unnamed wrapper containers so
/// deep browser/Electron DOMs do not starve leaf controls.
pub(super) fn inspect_window(
    automation: &IUIAutomation,
    hwnd_raw: u64,
    max_depth: u8,
    max_elements: u16,
) -> std::result::Result<Vec<UiElementInfo>, String> {
    let hwnd = u64_to_hwnd(hwnd_raw).ok_or_else(|| "invalid window handle".to_owned())?;
    // SAFETY: `automation` and `hwnd` are live, valid handles for this call.
    let root = unsafe { automation.ElementFromHandle(hwnd) }.map_err(|err| err.message())?;
    // SAFETY: `automation` is a live interface pointer.
    let walker = unsafe { automation.ControlViewWalker() }.map_err(|err| err.message())?;
    let limit = usize::from(max_elements);
    let mut elements = Vec::new();
    let mut queue = VecDeque::from([(root, 0u8)]);
    let mut visited = 0usize;
    while let Some((element, depth)) = queue.pop_front() {
        if elements.len() >= limit || visited >= MAX_VISITED_NODES {
            break;
        }
        visited += 1;
        let info = describe_element(&element, depth);
        if depth == 0 || !is_empty_wrapper(&info) {
            elements.push(info);
        }
        if depth >= max_depth {
            continue;
        }
        // SAFETY: `walker` and `element` are live UIA interfaces.
        let mut child = unsafe { walker.GetFirstChildElement(&element) }.ok();
        while let Some(node) = child {
            // SAFETY: `walker` and `node` are live UIA interfaces.
            let next = unsafe { walker.GetNextSiblingElement(&node) }.ok();
            queue.push_back((node, depth.saturating_add(1)));
            child = next;
        }
    }
    Ok(elements)
}

fn is_empty_wrapper(info: &UiElementInfo) -> bool {
    info.name.is_empty()
        && info.automation_id.is_empty()
        && info.patterns == 0
        && matches!(info.control_type.as_str(), "Pane" | "Group" | "Custom")
}

fn describe_element(element: &IUIAutomationElement, depth: u8) -> UiElementInfo {
    // SAFETY: `element` is a live UIA element.
    let automation_id = unsafe { element.CurrentAutomationId() }
        .map(|value| value.to_string())
        .unwrap_or_default();
    // SAFETY: `element` is a live UIA element.
    let name = unsafe { element.CurrentName() }
        .map(|value| value.to_string())
        .unwrap_or_default();
    // SAFETY: `element` is a live UIA element.
    let control_type = unsafe { element.CurrentControlType() }
        .map(|id| control_type_name(id.0).to_owned())
        .unwrap_or_default();
    // SAFETY: `element` is a live UIA element.
    let bounds = unsafe { element.CurrentBoundingRectangle() }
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
        patterns: probe_patterns(element),
        depth,
    }
}

fn probe_patterns(element: &IUIAutomationElement) -> u32 {
    let mut patterns = 0u32;
    if has_pattern(element, UIA_IsInvokePatternAvailablePropertyId) {
        patterns |= UI_PATTERN_INVOKE;
    }
    if has_pattern(element, UIA_IsValuePatternAvailablePropertyId) {
        patterns |= UI_PATTERN_VALUE;
    }
    if has_pattern(element, UIA_IsTogglePatternAvailablePropertyId) {
        patterns |= UI_PATTERN_TOGGLE;
    }
    if has_pattern(element, UIA_IsSelectionItemPatternAvailablePropertyId) {
        patterns |= UI_PATTERN_SELECT;
    }
    if has_pattern(element, UIA_IsScrollPatternAvailablePropertyId) {
        patterns |= UI_PATTERN_SCROLL;
    }
    patterns
}

fn has_pattern(element: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> bool {
    // SAFETY: `element` is a live UIA element and `property` is a documented id.
    unsafe { element.GetCurrentPropertyValue(property) }
        .ok()
        .and_then(|value| bool::try_from(&value).ok())
        .unwrap_or(false)
}

fn control_type_name(id: i32) -> &'static str {
    // UIA control type ids are stable documented constants.
    let id = windows::Win32::UI::Accessibility::UIA_CONTROLTYPE_ID(id);
    match id {
        x if x == UIA_ButtonControlTypeId => "Button",
        x if x == UIA_CalendarControlTypeId => "Calendar",
        x if x == UIA_CheckBoxControlTypeId => "CheckBox",
        x if x == UIA_ComboBoxControlTypeId => "ComboBox",
        x if x == UIA_EditControlTypeId => "Edit",
        x if x == UIA_HyperlinkControlTypeId => "Hyperlink",
        x if x == UIA_ImageControlTypeId => "Image",
        x if x == UIA_ListItemControlTypeId => "ListItem",
        x if x == UIA_ListControlTypeId => "List",
        x if x == UIA_MenuControlTypeId => "Menu",
        x if x == UIA_MenuBarControlTypeId => "MenuBar",
        x if x == UIA_MenuItemControlTypeId => "MenuItem",
        x if x == UIA_ProgressBarControlTypeId => "ProgressBar",
        x if x == UIA_RadioButtonControlTypeId => "RadioButton",
        x if x == UIA_ScrollBarControlTypeId => "ScrollBar",
        x if x == UIA_SliderControlTypeId => "Slider",
        x if x == UIA_SpinnerControlTypeId => "Spinner",
        x if x == UIA_StatusBarControlTypeId => "StatusBar",
        x if x == UIA_TabControlTypeId => "Tab",
        x if x == UIA_TabItemControlTypeId => "TabItem",
        x if x == UIA_TextControlTypeId => "Text",
        x if x == UIA_ToolBarControlTypeId => "ToolBar",
        x if x == UIA_ToolTipControlTypeId => "ToolTip",
        x if x == UIA_TreeControlTypeId => "Tree",
        x if x == UIA_TreeItemControlTypeId => "TreeItem",
        x if x == UIA_CustomControlTypeId => "Custom",
        x if x == UIA_GroupControlTypeId => "Group",
        x if x == UIA_ThumbControlTypeId => "Thumb",
        x if x == UIA_DataItemControlTypeId => "DataItem",
        x if x == UIA_DocumentControlTypeId => "Document",
        x if x == UIA_SplitButtonControlTypeId => "SplitButton",
        x if x == UIA_WindowControlTypeId => "Window",
        x if x == UIA_PaneControlTypeId => "Pane",
        x if x == UIA_HeaderControlTypeId => "Header",
        x if x == UIA_HeaderItemControlTypeId => "HeaderItem",
        x if x == UIA_TableControlTypeId => "Table",
        x if x == UIA_SeparatorControlTypeId => "Separator",
        x if x == UIA_TitleBarControlTypeId => "TitleBar",
        _ => "Unknown",
    }
}
