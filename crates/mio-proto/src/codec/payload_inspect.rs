//! Semantic UI inspection payload codecs (`0x0112-0x0113`).

use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::constants::MAX_INSPECT_ELEMENTS;
use crate::error::ProtoError;
use crate::messages::{ElementTree, InspectWindow};
use crate::types::{Rect, UiElementInfo};

fn encode_rect(w: &mut ByteWriter, rect: &Rect) {
    w.write_i32(rect.x);
    w.write_i32(rect.y);
    w.write_u32(rect.width);
    w.write_u32(rect.height);
}

fn decode_rect(r: &mut ByteReader<'_>) -> Result<Rect, ProtoError> {
    Ok(Rect {
        x: r.read_i32()?,
        y: r.read_i32()?,
        width: r.read_u32()?,
        height: r.read_u32()?,
    })
}

fn encode_element(w: &mut ByteWriter, element: &UiElementInfo) -> Result<(), ProtoError> {
    w.write_string(&element.automation_id)?;
    w.write_string(&element.name)?;
    w.write_string(&element.control_type)?;
    encode_rect(w, &element.bounds);
    w.write_u32(element.patterns);
    w.write_u8(element.depth);
    Ok(())
}

fn decode_element(r: &mut ByteReader<'_>) -> Result<UiElementInfo, ProtoError> {
    Ok(UiElementInfo {
        automation_id: r.read_string()?,
        name: r.read_string()?,
        control_type: r.read_string()?,
        bounds: decode_rect(r)?,
        patterns: r.read_u32()?,
        depth: r.read_u8()?,
    })
}

pub(crate) fn encode_inspect_window(
    w: &mut ByteWriter,
    msg: &InspectWindow,
) -> Result<(), ProtoError> {
    w.write_u32(msg.workspace_id);
    w.write_u64(msg.window_id);
    w.write_u8(msg.max_depth);
    w.write_u16(msg.max_elements);
    Ok(())
}

pub(crate) fn decode_inspect_window(r: &mut ByteReader<'_>) -> Result<InspectWindow, ProtoError> {
    Ok(InspectWindow {
        workspace_id: r.read_u32()?,
        window_id: r.read_u64()?,
        max_depth: r.read_u8()?,
        max_elements: r.read_u16()?,
    })
}

pub(crate) fn encode_element_tree(w: &mut ByteWriter, msg: &ElementTree) -> Result<(), ProtoError> {
    let max = usize::from(MAX_INSPECT_ELEMENTS);
    if msg.elements.len() > max {
        return Err(ProtoError::TooManyElements {
            count: msg.elements.len(),
            max,
        });
    }
    w.write_u64(msg.window_id);
    w.write_vec(&msg.elements, encode_element)
}

pub(crate) fn decode_element_tree(r: &mut ByteReader<'_>) -> Result<ElementTree, ProtoError> {
    let window_id = r.read_u64()?;
    let count = r.read_u32()? as usize;
    let max = usize::from(MAX_INSPECT_ELEMENTS);
    if count > max {
        return Err(ProtoError::TooManyElements { count, max });
    }
    r.ensure_count(count)?;
    let mut elements = Vec::with_capacity(count);
    for _ in 0..count {
        elements.push(decode_element(r)?);
    }
    Ok(ElementTree {
        window_id,
        elements,
    })
}
