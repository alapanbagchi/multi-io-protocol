//! Workspace, region, and window payload codecs (`0x0100-0x01FF`).

use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::error::ProtoError;
use crate::messages::{
    CreateWorkspace, DestroyWorkspace, ListWindows, WindowList, WorkspaceCreated, WorkspaceList,
    WorkspaceTopologyChanged,
};
use crate::types::{
    invalid_enum, DeliveryTier, Rect, Region, WindowInfo, WorkspaceInfo, WorkspaceKind,
};

fn encode_region(w: &mut ByteWriter, region: &Region) -> Result<(), ProtoError> {
    w.write_u32(region.region_id);
    w.write_i32(region.x);
    w.write_i32(region.y);
    w.write_u32(region.width);
    w.write_u32(region.height);
    w.write_u32(region.scale_x_fp16);
    w.write_u32(region.scale_y_fp16);
    w.write_u32(region.refresh_mhz);
    w.write_u32(region.flags);
    w.write_string(&region.name)
}

fn decode_region(r: &mut ByteReader<'_>) -> Result<Region, ProtoError> {
    Ok(Region {
        region_id: r.read_u32()?,
        x: r.read_i32()?,
        y: r.read_i32()?,
        width: r.read_u32()?,
        height: r.read_u32()?,
        scale_x_fp16: r.read_u32()?,
        scale_y_fp16: r.read_u32()?,
        refresh_mhz: r.read_u32()?,
        flags: r.read_u32()?,
        name: r.read_string()?,
    })
}

fn read_regions(r: &mut ByteReader<'_>) -> Result<Vec<Region>, ProtoError> {
    let count = r.read_u32()? as usize;
    r.ensure_count(count)?;
    let mut regions = Vec::with_capacity(count);
    for _ in 0..count {
        regions.push(decode_region(r)?);
    }
    Ok(regions)
}

fn encode_workspace_info(w: &mut ByteWriter, info: &WorkspaceInfo) -> Result<(), ProtoError> {
    w.write_u32(info.workspace_id);
    w.write_u8(info.kind.as_u8());
    w.write_u64(info.capabilities);
    w.write_vec(&info.regions, encode_region)?;
    w.write_option_string(info.capture_descriptor.as_deref())
}

fn decode_workspace_info(r: &mut ByteReader<'_>) -> Result<WorkspaceInfo, ProtoError> {
    let workspace_id = r.read_u32()?;
    let raw_kind = r.read_u8()?;
    let kind =
        WorkspaceKind::from_u8(raw_kind).ok_or_else(|| invalid_enum("workspace_kind", raw_kind))?;
    let capabilities = r.read_u64()?;
    let regions = read_regions(r)?;
    let capture_descriptor = r.read_option_string()?;
    Ok(WorkspaceInfo {
        workspace_id,
        kind,
        capabilities,
        regions,
        capture_descriptor,
    })
}

fn encode_window_info(w: &mut ByteWriter, info: &WindowInfo) -> Result<(), ProtoError> {
    w.write_u64(info.window_id);
    w.write_u32(info.pid);
    w.write_string(&info.title)?;
    w.write_string(&info.app_id)?;
    w.write_i32(info.bounds.x);
    w.write_i32(info.bounds.y);
    w.write_u32(info.bounds.width);
    w.write_u32(info.bounds.height);
    w.write_u8(info.resolved_tier.as_u8());
    w.write_u32(info.policy_flags);
    Ok(())
}

fn decode_window_info(r: &mut ByteReader<'_>) -> Result<WindowInfo, ProtoError> {
    let window_id = r.read_u64()?;
    let pid = r.read_u32()?;
    let title = r.read_string()?;
    let app_id = r.read_string()?;
    let bounds = Rect {
        x: r.read_i32()?,
        y: r.read_i32()?,
        width: r.read_u32()?,
        height: r.read_u32()?,
    };
    let raw_tier = r.read_u8()?;
    let resolved_tier =
        DeliveryTier::from_u8(raw_tier).ok_or_else(|| invalid_enum("delivery_tier", raw_tier))?;
    let policy_flags = r.read_u32()?;
    Ok(WindowInfo {
        window_id,
        pid,
        title,
        app_id,
        bounds,
        resolved_tier,
        policy_flags,
    })
}

pub(crate) fn encode_workspace_list(
    w: &mut ByteWriter,
    msg: &WorkspaceList,
) -> Result<(), ProtoError> {
    w.write_vec(&msg.workspaces, encode_workspace_info)
}

pub(crate) fn decode_workspace_list(r: &mut ByteReader<'_>) -> Result<WorkspaceList, ProtoError> {
    let count = r.read_u32()? as usize;
    r.ensure_count(count)?;
    let mut workspaces = Vec::with_capacity(count);
    for _ in 0..count {
        workspaces.push(decode_workspace_info(r)?);
    }
    Ok(WorkspaceList { workspaces })
}

pub(crate) fn encode_create_workspace(
    w: &mut ByteWriter,
    msg: &CreateWorkspace,
) -> Result<(), ProtoError> {
    w.write_u8(msg.kind.as_u8());
    w.write_u32(msg.width);
    w.write_u32(msg.height);
    w.write_u32(msg.scale_fp16);
    w.write_string(&msg.label)
}

pub(crate) fn decode_create_workspace(
    r: &mut ByteReader<'_>,
) -> Result<CreateWorkspace, ProtoError> {
    let raw_kind = r.read_u8()?;
    let kind =
        WorkspaceKind::from_u8(raw_kind).ok_or_else(|| invalid_enum("workspace_kind", raw_kind))?;
    Ok(CreateWorkspace {
        kind,
        width: r.read_u32()?,
        height: r.read_u32()?,
        scale_fp16: r.read_u32()?,
        label: r.read_string()?,
    })
}

pub(crate) fn encode_workspace_created(
    w: &mut ByteWriter,
    msg: &WorkspaceCreated,
) -> Result<(), ProtoError> {
    encode_workspace_info(w, &msg.workspace)
}

pub(crate) fn decode_workspace_created(
    r: &mut ByteReader<'_>,
) -> Result<WorkspaceCreated, ProtoError> {
    Ok(WorkspaceCreated {
        workspace: decode_workspace_info(r)?,
    })
}

pub(crate) fn encode_destroy_workspace(
    w: &mut ByteWriter,
    msg: &DestroyWorkspace,
) -> Result<(), ProtoError> {
    w.write_u32(msg.workspace_id);
    Ok(())
}

pub(crate) fn decode_destroy_workspace(
    r: &mut ByteReader<'_>,
) -> Result<DestroyWorkspace, ProtoError> {
    Ok(DestroyWorkspace {
        workspace_id: r.read_u32()?,
    })
}

pub(crate) fn encode_topology_changed(
    w: &mut ByteWriter,
    msg: &WorkspaceTopologyChanged,
) -> Result<(), ProtoError> {
    w.write_u32(msg.workspace_id);
    w.write_vec(&msg.regions, encode_region)
}

pub(crate) fn decode_topology_changed(
    r: &mut ByteReader<'_>,
) -> Result<WorkspaceTopologyChanged, ProtoError> {
    let workspace_id = r.read_u32()?;
    let regions = read_regions(r)?;
    Ok(WorkspaceTopologyChanged {
        workspace_id,
        regions,
    })
}

pub(crate) fn encode_list_windows(w: &mut ByteWriter, msg: &ListWindows) -> Result<(), ProtoError> {
    w.write_u32(msg.workspace_id);
    Ok(())
}

pub(crate) fn decode_list_windows(r: &mut ByteReader<'_>) -> Result<ListWindows, ProtoError> {
    Ok(ListWindows {
        workspace_id: r.read_u32()?,
    })
}

pub(crate) fn encode_window_list(w: &mut ByteWriter, msg: &WindowList) -> Result<(), ProtoError> {
    w.write_vec(&msg.windows, encode_window_info)
}

pub(crate) fn decode_window_list(r: &mut ByteReader<'_>) -> Result<WindowList, ProtoError> {
    let count = r.read_u32()? as usize;
    r.ensure_count(count)?;
    let mut windows = Vec::with_capacity(count);
    for _ in 0..count {
        windows.push(decode_window_info(r)?);
    }
    Ok(WindowList { windows })
}
