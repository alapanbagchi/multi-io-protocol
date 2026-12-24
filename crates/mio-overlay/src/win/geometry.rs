//! Cached Direct2D path geometries and stroke styles for cursor themes.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D_POINT_2F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1Factory1, ID2D1PathGeometry, ID2D1StrokeStyle, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_SOLID, D2D1_LINE_JOIN_ROUND, D2D1_STROKE_STYLE_PROPERTIES,
};

use crate::error::OverlayError;
use crate::theme::CursorTheme;

const MAX_CACHED_GEOMETRIES: usize = 64;

type CachedGeometry = (Vec<[f32; 2]>, ID2D1PathGeometry);

/// GPU geometry cache keyed by the polygon fingerprint of each theme.
pub(super) struct GeometryCache {
    factory: ID2D1Factory1,
    paths: RefCell<HashMap<u64, CachedGeometry>>,
    pub(super) round_stroke: ID2D1StrokeStyle,
}

impl std::fmt::Debug for GeometryCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeometryCache")
            .field("cached", &self.paths.borrow().len())
            .finish_non_exhaustive()
    }
}

impl GeometryCache {
    /// Creates the cache and the shared round-join stroke style.
    pub(super) fn new(factory: &ID2D1Factory1) -> Result<Self, OverlayError> {
        let base: &ID2D1Factory = factory;
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
        };
        // SAFETY: `base` is a live Direct2D factory and `props` is a fully
        // initialized stroke-style descriptor; `None` passes no extra stroke array.
        let round_stroke = unsafe { base.CreateStrokeStyle(&props, None) }?;
        Ok(Self {
            factory: factory.clone(),
            paths: RefCell::new(HashMap::new()),
            round_stroke,
        })
    }

    /// Returns the cached path geometry for `theme`, building it on first use.
    pub(super) fn get_or_build(
        &self,
        theme: &CursorTheme,
    ) -> Result<ID2D1PathGeometry, OverlayError> {
        if !(3..=64).contains(&theme.points.len()) {
            return Err(OverlayError::Theme(format!(
                "cannot build geometry for theme '{}': {} points",
                theme.name,
                theme.points.len()
            )));
        }
        let key = theme.fingerprint();
        if let Some((cached_points, geometry)) = self.paths.borrow().get(&key) {
            if cached_points.as_slice() == theme.points.as_slice() {
                return Ok(geometry.clone());
            }
        }
        let geometry = build_path(&self.factory, &theme.points)?;
        let mut paths = self.paths.borrow_mut();
        if paths.len() >= MAX_CACHED_GEOMETRIES {
            paths.clear();
        }
        paths.insert(key, (theme.points.clone(), geometry.clone()));
        Ok(geometry)
    }
}

fn build_path(
    factory: &ID2D1Factory1,
    points: &[[f32; 2]],
) -> Result<ID2D1PathGeometry, OverlayError> {
    let base: &ID2D1Factory = factory;
    // SAFETY: `base` is a live Direct2D factory; `CreatePathGeometry` owns no
    // borrowed inputs and returns a fresh geometry object.
    let geometry = unsafe { base.CreatePathGeometry() }?;
    // SAFETY: `geometry` is a live Direct2D path geometry created just above;
    // opening it yields the only sink that will populate it.
    let sink = unsafe { geometry.Open() }?;
    let vertices: Vec<D2D_POINT_2F> = points.iter().map(|&[x, y]| D2D_POINT_2F { x, y }).collect();
    // SAFETY: `vertices` is validated to hold 3..=64 points and stays alive for
    // the whole block; the sink is live, accepts one closed figure, and `Close`
    // is deferenced before `vertices` is dropped.
    unsafe {
        sink.BeginFigure(vertices[0], D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&vertices[1..]);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
    }
    Ok(geometry)
}
