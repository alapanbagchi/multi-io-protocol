//! Bounded TTL cache for occlusion-safe child-control resolution.

#![cfg(windows)]

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::HWND;

use crate::raii::{hwnd_to_u64, u64_to_hwnd};
use crate::windows::{is_edit_class, is_window, resolve_input_child};

const MAX_CHILD_CACHE_ENTRIES: usize = 512;
const CHILD_CACHE_TTL: Duration = Duration::from_millis(150);
const POINT_BUCKET_SHIFT: u32 = 2;

type ChildKey = (u64, Option<(i32, i32)>);

#[derive(Debug, Clone, Copy)]
struct ChildEntry {
    child: u64,
    is_edit: bool,
    checked_at: Instant,
}

fn cache() -> &'static Mutex<HashMap<ChildKey, ChildEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<ChildKey, ChildEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Resolves the target child control using a short-lived bounded cache.
#[must_use]
pub(crate) fn resolve_input_child_cached(
    root: HWND,
    physical_point: Option<(i32, i32)>,
) -> (HWND, bool) {
    let key = (
        hwnd_to_u64(root),
        physical_point.map(|(px, py)| (px >> POINT_BUCKET_SHIFT, py >> POINT_BUCKET_SHIFT)),
    );
    {
        let map = cache().lock();
        if let Some(entry) = map.get(&key) {
            if entry.checked_at.elapsed() < CHILD_CACHE_TTL {
                if let Some(child) = u64_to_hwnd(entry.child) {
                    if is_window(child) {
                        return (child, entry.is_edit);
                    }
                }
            }
        }
    }
    let child = resolve_input_child(root, physical_point);
    let is_edit = is_edit_class(child);
    let mut map = cache().lock();
    if map.len() >= MAX_CHILD_CACHE_ENTRIES {
        map.clear();
    }
    map.insert(
        key,
        ChildEntry {
            child: hwnd_to_u64(child),
            is_edit,
            checked_at: Instant::now(),
        },
    );
    (child, is_edit)
}

#[cfg(test)]
mod tests {
    use std::mem::size_of;
    use std::sync::atomic::{AtomicU64, Ordering};

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, RegisterClassExW,
        ES_AUTOHSCROLL, HMENU, WINDOW_STYLE, WNDCLASSEXW, WNDCLASS_STYLES, WS_BORDER, WS_CHILD,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };

    use super::resolve_input_child_cached;
    use crate::windows::resolve_input_child;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Pass-through to the default window procedure for test windows.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    struct TestWindow {
        parent: HWND,
        edit: HWND,
        edit_alive: bool,
    }

    impl TestWindow {
        fn destroy_edit(&mut self) {
            if self.edit_alive {
                // SAFETY: `self.edit` was created by this test and is owned here.
                let _ = unsafe { DestroyWindow(self.edit) };
                self.edit_alive = false;
            }
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            self.destroy_edit();
            // SAFETY: `self.parent` was created by this test and is owned here.
            let _ = unsafe { DestroyWindow(self.parent) };
        }
    }

    fn create_test_window() -> TestWindow {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let class_name = wide(&format!("MioChildCacheTest{id}"));
        let edit_class = wide("EDIT");
        // SAFETY: Queries the module handle for the current test process.
        let module = unsafe { GetModuleHandleW(PCWSTR::null()) }.expect("GetModuleHandleW");
        let instance = HINSTANCE(module.0);
        let class = WNDCLASSEXW {
            cbSize: u32::try_from(size_of::<WNDCLASSEXW>()).expect("WNDCLASSEXW size"),
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            lpszClassName: PCWSTR::from_raw(class_name.as_ptr()),
            ..Default::default()
        };
        // SAFETY: `class` and `class_name` stay alive across registration.
        assert_ne!(unsafe { RegisterClassExW(&class) }, 0, "RegisterClassExW");
        // SAFETY: All pointers refer to live buffers for the call duration.
        let parent = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                PCWSTR::from_raw(class_name.as_ptr()),
                PCWSTR::null(),
                WS_POPUP | WS_VISIBLE,
                -2000,
                -2000,
                240,
                120,
                None::<&HWND>,
                None::<&HMENU>,
                instance,
                None,
            )
        }
        .expect("CreateWindowExW parent");
        // SAFETY: `parent` is live, `edit_class` is static, and handles are local.
        let edit = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                PCWSTR::from_raw(edit_class.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                10,
                10,
                120,
                30,
                Some(&parent),
                None::<&HMENU>,
                instance,
                None,
            )
        }
        .expect("CreateWindowExW edit");
        TestWindow {
            parent,
            edit,
            edit_alive: true,
        }
    }

    #[test]
    fn cached_child_matches_direct_and_invalidates_on_destroy() {
        let mut window = create_test_window();
        let mut rect = RECT::default();
        // SAFETY: `window.edit` is live and `rect` is a local out buffer.
        unsafe { GetWindowRect(window.edit, &mut rect) }.expect("GetWindowRect edit");
        let point = Some(((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2));

        let direct = resolve_input_child(window.parent, point);
        assert_eq!(direct, window.edit);
        let (child, is_edit) = resolve_input_child_cached(window.parent, point);
        assert_eq!(child, direct);
        assert!(is_edit);
        let (cached, cached_edit) = resolve_input_child_cached(window.parent, point);
        assert_eq!((cached, cached_edit), (direct, true));

        window.destroy_edit();
        let (after, after_edit) = resolve_input_child_cached(window.parent, point);
        assert_eq!(after, window.parent);
        assert!(!after_edit);
        assert_eq!(after, resolve_input_child(window.parent, point));
    }
}
