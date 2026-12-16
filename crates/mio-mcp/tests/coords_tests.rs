//! Pure coordinate-conversion tests across multi-monitor and DPI-scaled regions.

use mio_mcp::coords::{
    capture_scales, containing_region_id, desktop_to_region, image_to_desktop, physical_extent,
    region_bounds, scale_axis, select_region, window_to_region,
};
use mio_proto::{Rect, Region, REGION_FLAG_PRIMARY};

const ONE_X: u32 = 65_536;
const ONE_POINT_FIVE_X: u32 = 98_304;

fn region(
    region_id: u32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: u32,
    flags: u32,
) -> Region {
    Region {
        region_id,
        x,
        y,
        width,
        height,
        scale_x_fp16: scale,
        scale_y_fp16: scale,
        refresh_mhz: 60_000,
        flags,
        name: format!("DISPLAY-{region_id}"),
    }
}

fn sample_regions() -> Vec<Region> {
    vec![
        region(1, 0, 0, 1920, 1080, ONE_X, REGION_FLAG_PRIMARY),
        region(2, 1920, 0, 1280, 720, ONE_POINT_FIVE_X, 0),
        region(3, -1280, 0, 1280, 1024, ONE_X, 0),
    ]
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn physical_extent_and_scale_handle_one_point_five_x() {
    assert_close(scale_axis(ONE_POINT_FIVE_X), 1.5);
    assert_eq!(physical_extent(1280, ONE_POINT_FIVE_X), 1920);
    assert_eq!(physical_extent(720, ONE_POINT_FIVE_X), 1080);
    assert_eq!(physical_extent(100, 0), 100);
}

#[test]
fn desktop_points_map_across_multi_monitor_dpi_regions() {
    let regions = sample_regions();
    let primary = desktop_to_region(&regions, 100.0, 50.0).expect("primary");
    assert_eq!(primary.region_id, 1);
    assert_close(primary.x, 100.0);
    assert_close(primary.y, 50.0);

    let scaled = desktop_to_region(&regions, 2070.0, 150.0).expect("scaled");
    assert_eq!(scaled.region_id, 2);
    assert_close(scaled.x, 100.0);
    assert_close(scaled.y, 100.0);

    let left = desktop_to_region(&regions, -1180.0, 24.0).expect("left");
    assert_eq!(left.region_id, 3);
    assert_close(left.x, 100.0);
    assert_close(left.y, 24.0);

    let edge = desktop_to_region(&regions, 3839.0, 1079.0).expect("right edge");
    assert_eq!(edge.region_id, 2);
    assert!(desktop_to_region(&regions, 4000.0, 10.0).is_err());
}

#[test]
fn window_offsets_add_desktop_origin_before_region_mapping() {
    let regions = sample_regions();
    let window = mio_proto::WindowInfo {
        window_id: 42,
        pid: 7,
        title: "Scaled".to_owned(),
        app_id: "app.exe".to_owned(),
        bounds: Rect {
            x: 2070,
            y: 150,
            width: 600,
            height: 300,
        },
        resolved_tier: mio_proto::DeliveryTier::SemanticDirect,
        policy_flags: 0,
    };
    let origin = window_to_region(&regions, &window, 0.0, 0.0).expect("origin");
    assert_eq!(origin.region_id, 2);
    assert_close(origin.x, 100.0);
    assert_close(origin.y, 100.0);

    let offset = window_to_region(&regions, &window, 30.0, 45.0).expect("offset");
    assert_eq!(offset.region_id, 2);
    assert_close(offset.x, 120.0);
    assert_close(offset.y, 130.0);
}

#[test]
fn capture_image_pixels_scale_through_source_bounds() {
    let regions = sample_regions();
    let scaled_region = select_region(&regions, 2).expect("region 2");
    let bounds = region_bounds(scaled_region);
    assert_eq!((bounds.x, bounds.y), (1920, 0));
    assert_eq!((bounds.width, bounds.height), (1920, 1080));
    assert_eq!(containing_region_id(&regions, &bounds), Some(2));

    let (scale_x, scale_y) = capture_scales(bounds.width, bounds.height, 960, 540);
    assert_close(scale_x, 2.0);
    assert_close(scale_y, 2.0);
    let (desktop_x, desktop_y) =
        image_to_desktop(&bounds, 960, 540, 480.0, 270.0).expect("image point");
    let resolved = desktop_to_region(&regions, desktop_x, desktop_y).expect("region point");
    assert_eq!(resolved.region_id, 2);
    assert_close(resolved.x, 640.0);
    assert_close(resolved.y, 360.0);

    let window_bounds = mio_mcp::coords::SourceBounds {
        x: 2070,
        y: 150,
        width: 600,
        height: 300,
    };
    assert_eq!(capture_scales(600, 300, 300, 150), (2.0, 2.0));
    let (wx, wy) = image_to_desktop(&window_bounds, 300, 150, 15.0, 15.0).expect("window image");
    let resolved = desktop_to_region(&regions, wx, wy).expect("window region");
    assert_eq!(resolved.region_id, 2);
    assert_close(resolved.x, 120.0);
    assert_close(resolved.y, 120.0);
    assert!(image_to_desktop(&window_bounds, 0, 150, 1.0, 1.0).is_err());
}

#[test]
fn primary_region_selection_falls_back_to_first_region() {
    let regions = sample_regions();
    assert_eq!(select_region(&regions, 0).expect("primary").region_id, 1);
    assert_eq!(select_region(&regions, 3).expect("specific").region_id, 3);
    assert!(select_region(&regions, 99).is_none());
}
