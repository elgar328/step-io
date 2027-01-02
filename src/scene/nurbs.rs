//! Opt-in NURBS (rational B-spline) views over analytic STEP curves and
//! surfaces.
//!
//! The faithful model keeps curves in their original form (see
//! [`Curve::kind`](crate::scene::geometry::Curve::kind)); `to_nurbs()` derives a
//! single rational-B-spline representation on demand — e.g. for a geometry
//! kernel that wants every curve and surface as a NURBS. This is a *derived view*: it is
//! computed from the original entity and never written back.

// Vector math reads best with the conventional short axis/scale names (x, y, z,
// a, b) rather than spelled-out identifiers.
#![allow(clippy::many_single_char_names)]

use crate::generated::model as m;
use crate::scene::Ctx;

/// A rational B-spline curve — the one NURBS form every analytic curve converts to.
///
/// The knot vector is fully expanded (each knot repeated by its multiplicity).
/// Invariants: `weights.len() == control_points.len()` and
/// `knots.len() == control_points.len() + degree + 1`. What `to_nurbs` gives
/// has finite numbers only, and knots that never decrease, over a domain that
/// is not empty. Weights and the multiplicity of a knot are as the file writes
/// them: a few files hold a negative weight, or a knot repeated more often than
/// the degree allows.
#[derive(Clone, Debug, PartialEq)]
pub struct NurbsCurve {
    /// Polynomial degree (order − 1). `to_nurbs` gives one of up to 60; a
    /// kernel may take less (OCCT at most 25).
    pub degree: usize,
    /// Control points in the representation's own coordinates and the file's
    /// length unit (no placement applied).
    pub control_points: Vec<[f64; 3]>,
    /// One weight per control point (all `1.0` for a non-rational curve).
    pub weights: Vec<f64>,
    /// The expanded knot vector.
    pub knots: Vec<f64>,
}

/// A rational B-spline surface — the one NURBS form every analytic surface converts to.
///
/// `control_points[i][j]` / `weights[i][j]` are indexed `[u][v]`. Invariants:
/// the grid is `n_u × n_v`, `knots_u.len() == n_u + degree_u + 1`, and
/// `knots_v.len() == n_v + degree_v + 1`; the numbers, knots and weights
/// `to_nurbs` gives are as for [`NurbsCurve`].
#[derive(Clone, Debug, PartialEq)]
pub struct NurbsSurface {
    /// Polynomial degree in u. `to_nurbs` gives one of up to 60 in u and in v;
    /// a kernel may take less (OCCT at most 25).
    pub degree_u: usize,
    /// Polynomial degree in v.
    pub degree_v: usize,
    /// Control points in the representation's own coordinates and the file's
    /// length unit (no placement applied), indexed `[u][v]`.
    pub control_points: Vec<Vec<[f64; 3]>>,
    /// One weight per control point, indexed `[u][v]`.
    pub weights: Vec<Vec<f64>>,
    /// The expanded u knot vector.
    pub knots_u: Vec<f64>,
    /// The expanded v knot vector.
    pub knots_v: Vec<f64>,
}

// --- small vector helpers ---

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
/// The reference direction STEP takes for an `AXIS2_PLACEMENT_3D` that omits
/// one (`first_proj_axis`): `[0, 1, 0]` when the normalised axis is `[1, 0, 0]`
/// or `[-1, 0, 0]`, else `[1, 0, 0]`.
#[allow(clippy::float_cmp)] // the standard compares the normalised axis exactly
pub(crate) fn default_ref_direction(axis: [f64; 3]) -> [f64; 3] {
    match normalize(axis) {
        Some([x, y, z]) if x.abs() == 1.0 && y == 0.0 && z == 0.0 => [0.0, 1.0, 0.0],
        _ => [1.0, 0.0, 0.0],
    }
}

/// Unit vector, or `None` for a zero vector or one with a non-finite
/// component. Dividing by the largest component first keeps a tiny or huge
/// vector from underflowing or overflowing.
fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    if !a.iter().all(|c| c.is_finite()) {
        return None;
    }
    let m = a[0].abs().max(a[1].abs()).max(a[2].abs());
    if m == 0.0 {
        return None;
    }
    let b = [a[0] / m, a[1] / m, a[2] / m];
    let n = dot(b, b).sqrt();
    Some([b[0] / n, b[1] / n, b[2] / n])
}

/// `a` scaled by a power of two that brings its largest component into
/// `[1, 2)`. The scaling is exact while the results stay normal, so products of
/// scaled vectors round as the products of the written ones do. A zero or
/// non-finite vector comes back unchanged.
fn pow2_scaled(a: [f64; 3]) -> [f64; 3] {
    // 2^k for k in -1022..=1023, built from its exponent bits.
    let pow2 = |k: i32| f64::from_bits(u64::from((k + 1023).unsigned_abs()) << 52);
    let mut a = a;
    let mut m = a[0].abs().max(a[1].abs()).max(a[2].abs());
    if m == 0.0 || !m.is_finite() {
        return a;
    }
    if m < f64::MIN_POSITIVE {
        a = scale(a, pow2(64));
        m *= pow2(64);
    }
    // The unbiased exponent of `m`, which is now normal and positive.
    let e = i32::from(u16::try_from(m.to_bits() >> 52).unwrap_or(1023)) - 1023;
    if e == 1023 {
        // 2^-1023 is subnormal: apply it in two exact steps.
        scale(scale(a, pow2(-1022)), 0.5)
    } else {
        scale(a, pow2(-e))
    }
}

/// The orthonormal axes `(x, y, z)` of a placement with axis `axis` and
/// reference direction `ref_direction`, as written (STEP's derivation: z is
/// the axis, x the reference direction projected orthogonal to it, y = z × x).
/// `None` for a zero or non-finite axis or reference direction, or a reference
/// direction parallel to the axis: their cross product, computed in floating
/// point from the values as written up to a power-of-two scale, is zero.
pub(crate) fn orthonormal_frame(
    axis: [f64; 3],
    ref_direction: [f64; 3],
) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    let (a, r) = (pow2_scaled(axis), pow2_scaled(ref_direction));
    let z = normalize(a)?;
    // (a × r) × a is r − (r·â)â scaled by |a|²: the projection, without the
    // cancellation that would round a small x away.
    let x = normalize(cross(cross(a, r), a))?;
    Some((x, cross(z, x), z))
}

// --- reference resolution ---

pub(crate) fn point_coords(cx: Ctx<'_>, r: &m::CartesianPointRef) -> Option<[f64; 3]> {
    let c: &[f64] = match r {
        m::CartesianPointRef::CartesianPoint(id) => {
            &cx.model.cartesian_point_arena.get(id.0).coordinates
        }
        m::CartesianPointRef::ApllPoint(id) => &cx.model.apll_point_arena.get(id.0).coordinates,
        m::CartesianPointRef::ApllPointWithSurface(id) => {
            &cx.model.apll_point_with_surface_arena.get(id.0).coordinates
        }
        m::CartesianPointRef::Complex(id) => complex_point(cx, *id)?,
    };
    Some(xyz(c))
}

/// The coordinates of a complex instance's `CARTESIAN_POINT` part.
fn complex_point(cx: Ctx<'_>, id: m::ComplexEntityId) -> Option<&[f64]> {
    let coords = cx
        .model
        .complex_entity_arena
        .get(id.0)
        .parts
        .iter()
        .find_map(|p| match p {
            m::PartialEntity::CartesianPoint { coordinates } => Some(&coordinates[..]),
            _ => None,
        });
    if coords.is_none() {
        cx.warn("point is a complex instance without a cartesian point".to_owned());
    }
    coords
}

/// Coordinates as a 3-vector, missing components padded with `0.0`.
fn xyz(c: &[f64]) -> [f64; 3] {
    [
        c.first().copied().unwrap_or(0.0),
        c.get(1).copied().unwrap_or(0.0),
        c.get(2).copied().unwrap_or(0.0),
    ]
}

/// The point a trim names, if it names one rather than a parameter.
fn trim_point(cx: Ctx<'_>, s: &m::TrimmingSelectRef) -> Option<[f64; 3]> {
    let r = match s {
        m::TrimmingSelectRef::CartesianPoint(id) => m::CartesianPointRef::CartesianPoint(*id),
        m::TrimmingSelectRef::ApllPoint(id) => m::CartesianPointRef::ApllPoint(*id),
        m::TrimmingSelectRef::ApllPointWithSurface(id) => {
            m::CartesianPointRef::ApllPointWithSurface(*id)
        }
        m::TrimmingSelectRef::Complex(id) => m::CartesianPointRef::Complex(*id),
        m::TrimmingSelectRef::ParameterValue(_) => return None,
    };
    point_coords(cx, &r)
}

fn dir_ratios(cx: Ctx<'_>, r: &m::DirectionRef) -> Option<[f64; 3]> {
    let m::DirectionRef::Direction(id) = r else {
        cx.warn("direction is a complex instance; not read".to_owned());
        return None;
    };
    let d = &cx.model.direction_arena.get(id.0).direction_ratios;
    Some([
        d.first().copied().unwrap_or(0.0),
        d.get(1).copied().unwrap_or(0.0),
        d.get(2).copied().unwrap_or(0.0),
    ])
}

/// Unit local control points of the 4×90° rational-quadratic full circle.
const CIRCLE_U: [(f64, f64); 9] = [
    (1.0, 0.0),
    (1.0, 1.0),
    (0.0, 1.0),
    (-1.0, 1.0),
    (-1.0, 0.0),
    (-1.0, -1.0),
    (0.0, -1.0),
    (1.0, -1.0),
    (1.0, 0.0),
];
/// The clamped knot vector for a 9-control-point degree-2 full circle.
const CIRCLE_KNOTS: [f64; 12] = [0., 0., 0., 1., 1., 2., 2., 3., 3., 4., 4., 4.];

/// The circle control-point weights (corner points carry √2/2).
fn circle_weights() -> Vec<f64> {
    let w = std::f64::consts::FRAC_1_SQRT_2;
    vec![1.0, w, 1.0, w, 1.0, w, 1.0, w, 1.0]
}

/// An orthonormal local frame: `(centre, x, y, z)`.
type Frame = ([f64; 3], [f64; 3], [f64; 3], [f64; 3]);

/// A borrowed knot vector: `(knot values, multiplicities)`.
type KnotsRef<'a> = (&'a [f64], &'a [i64]);

/// The orthonormal local frame of an `AXIS2_PLACEMENT_3D` (z is the axis /
/// revolution direction). `None` for a degenerate frame, which is reported.
fn frame_of(cx: Ctx<'_>, id: m::Axis2Placement3dId) -> Option<Frame> {
    let p = cx.model.axis2_placement3d_arena.get(id.0);
    let center = point_coords(cx, &p.location)?;
    let axis = match &p.axis {
        Some(a) => dir_ratios(cx, a)?,
        None => [0.0, 0.0, 1.0],
    };
    let ref_direction = match &p.ref_direction {
        Some(d) => dir_ratios(cx, d)?,
        None => default_ref_direction(axis),
    };
    let Some((x, y, z)) = orthonormal_frame(axis, ref_direction) else {
        cx.warn(
            "AXIS2_PLACEMENT_3D is degenerate (a zero axis, or a reference direction that is \
             zero or parallel to it)"
                .to_owned(),
        );
        return None;
    };
    Some((center, x, y, z))
}

/// The frame of a curve's placement (2D parameter-space placements return
/// `None`).
fn placement_frame_3d(cx: Ctx<'_>, r: &m::Axis2PlacementRef) -> Option<Frame> {
    match r {
        m::Axis2PlacementRef::Axis2Placement3d(id) => frame_of(cx, *id),
        m::Axis2PlacementRef::Complex(_) => {
            cx.warn("placement is a complex instance".to_owned());
            None
        }
        m::Axis2PlacementRef::Axis2Placement2d(_) => {
            cx.warn("placement is an AXIS2_PLACEMENT_2D, not a 3D frame".to_owned());
            None
        }
    }
}

/// The frame of a surface's placement (always 3D).
fn frame_of_3dref(cx: Ctx<'_>, r: &m::Axis2Placement3dRef) -> Option<Frame> {
    let m::Axis2Placement3dRef::Axis2Placement3d(id) = r else {
        cx.warn("placement is a complex instance".to_owned());
        return None;
    };
    frame_of(cx, *id)
}

/// The frame of an `AXIS1_PLACEMENT` (z is the axis). An `AXIS1_PLACEMENT` has
/// no reference direction, so x/y are an arbitrary perpendicular pair — a full
/// revolution makes the u-origin choice immaterial.
pub(crate) fn axis1_frame(cx: Ctx<'_>, r: &m::Axis1PlacementRef) -> Option<Frame> {
    let m::Axis1PlacementRef::Axis1Placement(id) = r else {
        cx.warn("axis placement is a complex instance".to_owned());
        return None;
    };
    let p = cx.model.axis1_placement_arena.get(id.0);
    let center = point_coords(cx, &p.location)?;
    let axis = match &p.axis {
        Some(a) => dir_ratios(cx, a)?,
        None => [0.0, 0.0, 1.0],
    };
    let Some(z) = normalize(axis) else {
        cx.warn("AXIS1_PLACEMENT is degenerate (a zero axis)".to_owned());
        return None;
    };
    let x0 = if z[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    // x0 is never parallel to the axis, so this does not fail.
    let (x, y, z) = orthonormal_frame(axis, x0)?;
    Some((center, x, y, z))
}

/// A full circle/ellipse as a degree-2 rational B-spline (four 90° arcs, nine
/// control points). `a`/`b` scale the local x/y axes (radius for a circle;
/// semi-axes for an ellipse).
fn conic_nurbs(center: [f64; 3], x: [f64; 3], y: [f64; 3], a: f64, b: f64) -> NurbsCurve {
    let control_points = CIRCLE_U
        .iter()
        .map(|&(ux, uy)| add(center, add(scale(x, ux * a), scale(y, uy * b))))
        .collect();
    NurbsCurve {
        degree: 2,
        control_points,
        weights: circle_weights(),
        knots: CIRCLE_KNOTS.to_vec(),
    }
}

/// The frame of a circle or ellipse of semi-axes `ab`, which are lengths
/// greater than zero.
fn round_frame(cx: Ctx<'_>, position: &m::Axis2PlacementRef, (a, b): (f64, f64)) -> Option<Frame> {
    if a > 0.0 && b > 0.0 {
        return placement_frame_3d(cx, position);
    }
    cx.warn("to_nurbs: a circle or ellipse without a positive radius".to_owned());
    None
}

pub(crate) fn circle_to_nurbs(cx: Ctx<'_>, c: &m::Circle) -> Option<NurbsCurve> {
    let (center, x, y, _) = round_frame(cx, &c.position, (c.radius, c.radius))?;
    Some(conic_nurbs(center, x, y, c.radius, c.radius))
}

pub(crate) fn ellipse_to_nurbs(cx: Ctx<'_>, e: &m::Ellipse) -> Option<NurbsCurve> {
    let (center, x, y, _) = round_frame(cx, &e.position, (e.semi_axis_1, e.semi_axis_2))?;
    Some(conic_nurbs(center, x, y, e.semi_axis_1, e.semi_axis_2))
}

/// The highest B-spline degree converted. Files hold surfaces of degree 29;
/// the bound is for broken ones, as evaluation cost grows with its square.
const MAX_DEGREE: usize = 60;

/// Check a B-spline's degree and knot multiplicities against its `n` control
/// points, then expand `(distinct knots, multiplicities)` into the full knot
/// vector of `n + degree + 1` knots, in order and over a domain that is not
/// empty. Files hold knots that step back by a rounding error; each takes the
/// value before it. The multiplicities are summed before anything is expanded.
/// `Err` carries the reason for the warning.
fn expanded_knots(
    degree: i64,
    n: usize,
    knots: &[f64],
    mults: &[i64],
) -> Result<(usize, Vec<f64>), &'static str> {
    let degree = usize::try_from(degree)
        .ok()
        .filter(|d| (1..=MAX_DEGREE).contains(d))
        .ok_or("degree out of range")?;
    if n < degree + 1 {
        return Err("too few control points for the degree");
    }
    let len = n + degree + 1;
    let mismatch = "inconsistent weight/knot count";
    let mut total = 0usize;
    for mult in mults.iter().take(knots.len()) {
        total = total
            .checked_add(usize::try_from(*mult).unwrap_or(0))
            .filter(|t| *t <= len)
            .ok_or(mismatch)?;
    }
    if total != len {
        return Err(mismatch);
    }
    let mut out = Vec::with_capacity(len);
    for (k, mult) in knots.iter().zip(mults) {
        out.extend(std::iter::repeat_n(*k, usize::try_from(*mult).unwrap_or(0)));
    }
    let range = out[n] - out[degree];
    if !range.is_finite() {
        return Err("the knots span no finite range");
    }
    let rounding = 1e-9 * range.abs();
    for i in 1..len {
        if out[i] < out[i - 1] {
            if out[i - 1] - out[i] > rounding {
                return Err("the knots are not in increasing order");
            }
            out[i] = out[i - 1];
        }
    }
    if out[degree] >= out[n] {
        return Err("the knots span nothing");
    }
    Ok((degree, out))
}

fn all_finite(numbers: &[f64]) -> bool {
    numbers.iter().all(|v| v.is_finite())
}

/// A converted curve, unless a number of it is not finite (a cut at a control
/// point of weight zero, a sum past the range of a real), which is reported.
pub(crate) fn finite_curve(cx: Ctx<'_>, c: NurbsCurve) -> Option<NurbsCurve> {
    if all_finite(c.control_points.as_flattened()) && all_finite(&c.weights) && all_finite(&c.knots)
    {
        return Some(c);
    }
    cx.warn("to_nurbs: the curve has a number that is not finite".to_owned());
    None
}

/// As [`finite_curve`], for a surface.
pub(crate) fn finite_surface(cx: Ctx<'_>, s: NurbsSurface) -> Option<NurbsSurface> {
    if s.control_points
        .iter()
        .all(|r| all_finite(r.as_flattened()))
        && s.weights.iter().all(|r| all_finite(r))
        && all_finite(&s.knots_u)
        && all_finite(&s.knots_v)
    {
        return Some(s);
    }
    cx.warn("to_nurbs: the surface has a number that is not finite".to_owned());
    None
}

/// Assemble a B-spline curve from its raw pieces — shared by the standalone
/// `B_SPLINE_CURVE_WITH_KNOTS` and the complex (rational) form. `weights` is
/// `None` for a non-rational curve (all `1.0`).
fn nurbs_curve_from(
    cx: Ctx<'_>,
    degree: i64,
    cp: &[m::CartesianPointRef],
    knots: &[f64],
    mults: &[i64],
    weights: Option<&[f64]>,
) -> Option<NurbsCurve> {
    let control_points: Vec<[f64; 3]> = cp
        .iter()
        .map(|r| point_coords(cx, r))
        .collect::<Option<_>>()?;
    let n = control_points.len();
    let weights = weights.map_or_else(|| vec![1.0; n], <[f64]>::to_vec);
    let checked = if weights.len() == n {
        expanded_knots(degree, n, knots, mults)
    } else {
        Err("inconsistent weight/knot count")
    };
    let (degree, knots) = match checked {
        Ok(dk) => dk,
        Err(why) => {
            cx.warn(format!("B_SPLINE_CURVE.to_nurbs: {why}"));
            return None;
        }
    };
    Some(NurbsCurve {
        degree,
        control_points,
        weights,
        knots,
    })
}

/// Pass a standalone (non-rational) B-spline with explicit knots through.
pub(crate) fn bspline_wk_to_nurbs(cx: Ctx<'_>, b: &m::BSplineCurveWithKnots) -> Option<NurbsCurve> {
    nurbs_curve_from(
        cx,
        b.degree,
        &b.control_points_list,
        &b.knots,
        &b.knot_multiplicities,
        None,
    )
}

// --- uniform-knot B-spline subtypes (knots derived, not stored) ---

/// The B-spline subtypes whose knot vector is *derived* by an ISO 10303-42
/// rule rather than stored: `UNIFORM_*`, `QUASI_UNIFORM_*` and `BEZIER_*`.
#[derive(Clone, Copy)]
pub(crate) enum KnotFamily {
    Uniform,
    QuasiUniform,
    Bezier,
}

/// The standard knot vector of a knot family as `(knot values, multiplicities)`
/// — the same one OCCT synthesizes. Uniform: integers `0..=n+d`, all
/// multiplicity 1 (unclamped). Quasi-uniform: integers `0..=n−d`, clamped
/// ends (`d+1`).
/// Bézier: piecewise, interior multiplicity `d` — requires `n = k·d + 1`
/// control points (`None` otherwise, as for too few control points).
#[allow(clippy::cast_precision_loss)] // knot indices are far below 2^52
fn family_knots(family: KnotFamily, degree: i64, n_cp: usize) -> Option<(Vec<f64>, Vec<i64>)> {
    let d = usize::try_from(degree).ok()?;
    if d == 0 || n_cp < d + 1 {
        return None;
    }
    let d_i = i64::try_from(d).ok()?;
    Some(match family {
        KnotFamily::Uniform => {
            let count = n_cp + d + 1;
            ((0..count).map(|j| j as f64).collect(), vec![1; count])
        }
        KnotFamily::QuasiUniform => {
            let m = n_cp - d;
            let mut mults = vec![1; m + 1];
            mults[0] = d_i + 1;
            mults[m] = d_i + 1;
            ((0..=m).map(|j| j as f64).collect(), mults)
        }
        KnotFamily::Bezier => {
            if (n_cp - 1) % d != 0 {
                return None;
            }
            let k = (n_cp - 1) / d;
            let mut mults = vec![d_i; k + 1];
            mults[0] = d_i + 1;
            mults[k] = d_i + 1;
            ((0..=k).map(|j| j as f64).collect(), mults)
        }
    })
}

/// Convert a uniform-family B-spline curve (its knots derived, everything else
/// as in `B_SPLINE_CURVE_WITH_KNOTS`).
pub(crate) fn uniform_family_curve_to_nurbs(
    cx: Ctx<'_>,
    degree: i64,
    cp: &[m::CartesianPointRef],
    family: KnotFamily,
) -> Option<NurbsCurve> {
    let Some((knots, mults)) = family_knots(family, degree, cp.len()) else {
        cx.warn(
            "B_SPLINE_CURVE.to_nurbs: control-point count invalid for its knot family".to_owned(),
        );
        return None;
    };
    nurbs_curve_from(cx, degree, cp, &knots, &mults, None)
}

/// Convert a uniform-family B-spline surface (u and v knots both derived).
pub(crate) fn uniform_family_surface_to_nurbs(
    cx: Ctx<'_>,
    degrees: (i64, i64),
    cp: &[Vec<m::CartesianPointRef>],
    family: KnotFamily,
) -> Option<NurbsSurface> {
    let n_v = cp.first().map_or(0, Vec::len);
    let u = family_knots(family, degrees.0, cp.len());
    let v = family_knots(family, degrees.1, n_v);
    let (Some((uk, um)), Some((vk, vm))) = (u, v) else {
        cx.warn(
            "B_SPLINE_SURFACE.to_nurbs: control-grid size invalid for its knot family".to_owned(),
        );
        return None;
    };
    nurbs_surface_from(cx, degrees, cp, (&uk, &um), (&vk, &vm), None)
}

/// A polyline as an exact degree-1 B-spline: the points are the control points
/// and the knots are the quasi-uniform (clamped) degree-1 vector.
pub(crate) fn polyline_to_nurbs(cx: Ctx<'_>, p: &m::Polyline) -> Option<NurbsCurve> {
    if p.points.len() < 2 {
        cx.warn("POLYLINE.to_nurbs: fewer than two points".to_owned());
        return None;
    }
    let (knots, mults) = family_knots(KnotFamily::QuasiUniform, 1, p.points.len())?;
    nurbs_curve_from(cx, 1, &p.points, &knots, &mults, None)
}

/// Assemble a rational (or plain) B-spline curve from a complex instance's
/// parts: `B_SPLINE_CURVE` (degree + control points), knots from a
/// `B_SPLINE_CURVE_WITH_KNOTS` part or derived from a uniform-family marker
/// part, and an optional `RATIONAL_B_SPLINE_CURVE` (weights). `None` if it has
/// no `B_SPLINE_CURVE` part or no knots, explicit or derived.
pub(crate) fn complex_bspline_curve_to_nurbs(
    cx: Ctx<'_>,
    parts: &[m::PartialEntity],
) -> Option<NurbsCurve> {
    let Some((degree, cp)) = parts.iter().find_map(|p| match p {
        m::PartialEntity::BSplineCurve {
            degree,
            control_points_list,
            ..
        } => Some((*degree, control_points_list)),
        _ => None,
    }) else {
        cx.warn("complex curve has no B_SPLINE_CURVE part; not converted".to_owned());
        return None;
    };
    let explicit = parts.iter().find_map(|p| match p {
        m::PartialEntity::BSplineCurveWithKnots {
            knots,
            knot_multiplicities,
            ..
        } => Some((knots, knot_multiplicities)),
        _ => None,
    });
    let derived;
    let (knots, mults): (&[f64], &[i64]) = if let Some((k, m)) = explicit {
        (k, m)
    } else {
        let Some(family) = parts.iter().find_map(|p| match p {
            m::PartialEntity::UniformCurve => Some(KnotFamily::Uniform),
            m::PartialEntity::QuasiUniformCurve => Some(KnotFamily::QuasiUniform),
            m::PartialEntity::BezierCurve => Some(KnotFamily::Bezier),
            _ => None,
        }) else {
            cx.warn("B_SPLINE_CURVE.to_nurbs: a complex B-spline has no knots".to_owned());
            return None;
        };
        let Some(knots) = family_knots(family, degree, cp.len()) else {
            cx.warn(
                "B_SPLINE_CURVE.to_nurbs: control-point count invalid for its knot family"
                    .to_owned(),
            );
            return None;
        };
        derived = knots;
        (&derived.0, &derived.1)
    };
    let weights = parts.iter().find_map(|p| match p {
        m::PartialEntity::RationalBSplineCurve { weights_data } => Some(weights_data.as_slice()),
        _ => None,
    });
    nurbs_curve_from(cx, degree, cp, knots, mults, weights)
}

// --- trimmed curves (bounded arcs / segments) ---

/// The warning of a `LINE` whose vector gives no direction.
const ZERO_LINE: &str = "LINE direction is a zero vector";
/// The warning of an extrusion whose vector gives no direction.
const ZERO_EXTRUSION: &str = "SURFACE_OF_LINEAR_EXTRUSION face.to_nurbs: degenerate direction";

/// The unit direction and the magnitude of a `VECTOR`: its `orientation` gives
/// a direction only, whatever the length of the ratios written. `zero` is the
/// warning for ratios that give none.
fn vector_parts(cx: Ctx<'_>, r: &m::VectorRef, zero: &str) -> Option<([f64; 3], f64)> {
    let m::VectorRef::Vector(id) = r else {
        cx.warn("vector is a complex instance; not read".to_owned());
        return None;
    };
    let v = cx.model.vector_arena.get(id.0);
    let Some(d) = normalize(dir_ratios(cx, &v.orientation)?) else {
        cx.warn(zero.to_owned());
        return None;
    };
    Some((d, v.magnitude))
}

/// The world point of a line trim: a `CARTESIAN_POINT`, or a `PARAMETER_VALUE`
/// `t` (giving `base + t·dir`), the one `master` prefers first. The line's
/// vector already carries the scale, so this is unit-independent.
fn line_trim_point(
    cx: Ctx<'_>,
    trim: &[m::TrimmingSelectRef],
    base: [f64; 3],
    dir: [f64; 3],
    master: m::TrimmingPreference,
) -> Option<[f64; 3]> {
    let cartesian = || trim.iter().find_map(|s| trim_point(cx, s));
    let parameter = || {
        trim.iter().find_map(|s| match s {
            m::TrimmingSelectRef::ParameterValue(t) => Some(add(base, scale(dir, *t))),
            _ => None,
        })
    };
    match master {
        m::TrimmingPreference::Parameter => parameter().or_else(cartesian),
        _ => cartesian().or_else(parameter),
    }
}

/// The angle of a conic trim: from a `CARTESIAN_POINT` on the curve
/// (unit-independent), or from a `PARAMETER_VALUE` scaled by `factor` to
/// radians, the one `master` prefers first. With it comes what rounding may
/// leave it off by: for a point `Precision::PConfusion`, as OCCT takes them, for
/// a parameter more, as `factor` is rounded too (360 degrees of 0.0174533 run
/// 2.7e-6 past the turn).
fn conic_trim_angle(
    cx: Ctx<'_>,
    trim: &[m::TrimmingSelectRef],
    frame: ([f64; 3], [f64; 3], [f64; 3]),
    ab: (f64, f64),
    factor: f64,
    master: m::TrimmingPreference,
) -> Option<(f64, f64)> {
    let (center, x, y) = frame;
    let (a, b) = ab;
    // From a CartesianPoint on the curve — geometric, unit-independent.
    let cartesian = || {
        let p = trim.iter().find_map(|s| trim_point(cx, s))?;
        let d = sub(p, center);
        Some(((dot(d, y) / b).atan2(dot(d, x) / a), 1e-9))
    };
    // From a ParameterValue (an angle in the model's plane-angle unit).
    let parameter = || {
        trim.iter().find_map(|s| match s {
            m::TrimmingSelectRef::ParameterValue(v) => Some((*v * factor, 1e-5)),
            _ => None,
        })
    };
    match master {
        m::TrimmingPreference::Parameter => parameter().or_else(cartesian),
        _ => cartesian().or_else(parameter),
    }
}

/// A rational-quadratic arc from `theta_s` sweeping `sweep` radians (signed) in
/// the local frame, scaled by `a`/`b` (radius for a circle; semi-axes for an
/// ellipse — an ellipse arc is the affine image of the circle arc).
// Segment counts convert to/from f64 for the knot vector; the values are tiny.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn arc_nurbs(
    center: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    a: f64,
    b: f64,
    theta_s: f64,
    sweep: f64,
) -> NurbsCurve {
    let narcs = ((sweep.abs() / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1);
    let dtheta = sweep / narcs as f64;
    let w1 = (dtheta.abs() / 2.0).cos();
    let world = |lx: f64, ly: f64| add(center, add(scale(x, lx * a), scale(y, ly * b)));

    let mut control_points = vec![world(theta_s.cos(), theta_s.sin())];
    let mut weights = vec![1.0];
    for k in 0..narcs {
        let mid = theta_s + dtheta * (k as f64 + 0.5);
        control_points.push(world(mid.cos() / w1, mid.sin() / w1));
        weights.push(w1);
        let end = theta_s + dtheta * (k as f64 + 1.0);
        control_points.push(world(end.cos(), end.sin()));
        weights.push(1.0);
    }
    let mut knots = vec![0.0, 0.0, 0.0];
    for i in 1..narcs {
        knots.push(i as f64);
        knots.push(i as f64);
    }
    let n = narcs as f64;
    knots.extend([n, n, n]);

    NurbsCurve {
        degree: 2,
        control_points,
        weights,
        knots,
    }
}

fn arc_from_trims(
    cx: Ctx<'_>,
    t: &m::TrimmedCurve,
    frame: ([f64; 3], [f64; 3], [f64; 3]),
    ab: (f64, f64),
) -> Option<NurbsCurve> {
    use std::f64::consts::TAU;
    // ParameterValue trims are angles in the model's plane-angle unit.
    let factor = cx.angle_to_radians();
    let master = t.master_representation;
    let (theta1, off1) = conic_trim_angle(cx, &t.trim_1, frame, ab, factor, master)?;
    let (theta2, off2) = conic_trim_angle(cx, &t.trim_2, frame, ab, factor, master)?;
    let diff = theta2 - theta1;
    if !diff.is_finite() {
        cx.warn("TRIMMED_CURVE.to_nurbs: non-finite conic trim angle".to_owned());
        return None;
    }
    // What the sense leaves to run. Ends on one point of the conic are a full
    // turn, and so are angles a full turn or more apart but for rounding.
    let sign = if t.sense_agreement { 1.0 } else { -1.0 };
    let left = (sign * diff).rem_euclid(TAU);
    let rounded = off1.max(off2);
    let full = diff.abs() <= 1e-9
        || (diff.abs() >= TAU - rounded && (left <= rounded || left >= TAU - rounded));
    let sweep = sign * if full { TAU } else { left };
    let (center, x, y) = frame;
    let (a, b) = ab;
    Some(arc_nurbs(center, x, y, a, b, theta1, sweep))
}

/// A trimmed line (→ segment), trimmed circle/ellipse (→ arc), trimmed
/// parabola/hyperbola (→ the exact span), or trimmed B-spline-family basis
/// (→ the exact knot-inserted subcurve). Other basis curves are not yet
/// supported (→ `None`).
pub(crate) fn trimmed_to_nurbs(cx: Ctx<'_>, t: &m::TrimmedCurve) -> Option<NurbsCurve> {
    match &t.basis_curve {
        m::CurveRef::Line(id) => {
            let line = cx.model.line_arena.get(id.0);
            let base = point_coords(cx, &line.pnt)?;
            let (d, magnitude) = vector_parts(cx, &line.dir, ZERO_LINE)?;
            let dir = scale(d, magnitude);
            let master = t.master_representation;
            let p0 = line_trim_point(cx, &t.trim_1, base, dir, master)?;
            let p1 = line_trim_point(cx, &t.trim_2, base, dir, master)?;
            Some(NurbsCurve {
                degree: 1,
                control_points: vec![p0, p1],
                weights: vec![1.0, 1.0],
                knots: vec![0.0, 0.0, 1.0, 1.0],
            })
        }
        m::CurveRef::Circle(id) => {
            let c = cx.model.circle_arena.get(id.0);
            let ab = (c.radius, c.radius);
            let (center, x, y, _) = round_frame(cx, &c.position, ab)?;
            arc_from_trims(cx, t, (center, x, y), ab)
        }
        m::CurveRef::Ellipse(id) => {
            let e = cx.model.ellipse_arena.get(id.0);
            let ab = (e.semi_axis_1, e.semi_axis_2);
            let (center, x, y, _) = round_frame(cx, &e.position, ab)?;
            arc_from_trims(cx, t, (center, x, y), ab)
        }
        r @ (m::CurveRef::Parabola(_) | m::CurveRef::Hyperbola(_)) => {
            let (conic, frame) = OpenConic::of(cx, r)?;
            let (Some(u0), Some(u1)) = (
                open_conic_trim_param(cx, &t.trim_1, conic, frame),
                open_conic_trim_param(cx, &t.trim_2, conic, frame),
            ) else {
                cx.warn(format!(
                    "TRIMMED_CURVE.to_nurbs: no usable trim on a {}",
                    conic.keyword()
                ));
                return None;
            };
            open_conic_segment(cx, conic, frame, u0, u1, "TRIMMED_CURVE")
        }
        r => {
            if !converts_as_basis(r) {
                cx.warn(format!(
                    "TRIMMED_CURVE.to_nurbs: basis curve {} is not converted",
                    Ctx::keyword(r.entity_key())
                ));
                return None;
            }
            let basis = trimmed_basis_nurbs(cx, r)?;
            trimmed_bspline_to_nurbs(cx, t, &basis)
        }
    }
}

/// Whether [`trimmed_basis_nurbs`] takes this kind (it reports a bad instance
/// of one itself).
fn converts_as_basis(r: &m::CurveRef) -> bool {
    matches!(
        r,
        m::CurveRef::BSplineCurveWithKnots(_)
            | m::CurveRef::Complex(_)
            | m::CurveRef::UniformCurve(_)
            | m::CurveRef::QuasiUniformCurve(_)
            | m::CurveRef::BezierCurve(_)
            | m::CurveRef::Polyline(_)
    )
}

// --- bspline segment extraction (trimmed B-spline basis) ---

/// Convert a B-spline-family basis of a trimmed curve. The kinds are matched
/// here directly (not via the generic curve dispatcher) so a malformed
/// self-referencing `TRIMMED_CURVE` basis cannot recurse.
fn trimmed_basis_nurbs(cx: Ctx<'_>, r: &m::CurveRef) -> Option<NurbsCurve> {
    match r {
        m::CurveRef::BSplineCurveWithKnots(id) => {
            bspline_wk_to_nurbs(cx, cx.model.b_spline_curve_with_knots_arena.get(id.0))
        }
        m::CurveRef::Complex(id) => {
            complex_bspline_curve_to_nurbs(cx, &cx.model.complex_entity_arena.get(id.0).parts)
        }
        m::CurveRef::UniformCurve(id) => {
            let c = cx.model.uniform_curve_arena.get(id.0);
            uniform_family_curve_to_nurbs(cx, c.degree, &c.control_points_list, KnotFamily::Uniform)
        }
        m::CurveRef::QuasiUniformCurve(id) => {
            let c = cx.model.quasi_uniform_curve_arena.get(id.0);
            uniform_family_curve_to_nurbs(
                cx,
                c.degree,
                &c.control_points_list,
                KnotFamily::QuasiUniform,
            )
        }
        m::CurveRef::BezierCurve(id) => {
            let c = cx.model.bezier_curve_arena.get(id.0);
            uniform_family_curve_to_nurbs(cx, c.degree, &c.control_points_list, KnotFamily::Bezier)
        }
        m::CurveRef::Polyline(id) => polyline_to_nurbs(cx, cx.model.polyline_arena.get(id.0)),
        _ => None,
    }
}

/// A NURBS curve in homogeneous form `(w·x, w·y, w·z, w)`, with its first
/// derivative curve precomputed — the working representation for evaluation,
/// point inversion and knot insertion.
struct HomCurve {
    degree: usize,
    knots: Vec<f64>,
    cps: Vec<[f64; 4]>,
    dknots: Vec<f64>,
    dcps: Vec<[f64; 4]>,
}

fn hom_lerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// The knot span containing `t`: the largest non-empty span index `k` with
/// `knots[k] <= t`, clamped to the domain (in particular `t = domain end` maps
/// to the last span — the standard de Boor boundary case). A binary search, as
/// inverting a point asks for a span many times for each one the curve has. In
/// a file's knots that decrease somewhere the span may be another, never one
/// out of range.
fn find_span(knots: &[f64], degree: usize, t: f64) -> usize {
    let n = knots.len() - degree - 1; // number of control points
    if t >= knots[n] {
        return n - 1;
    }
    degree + knots[degree + 1..n].partition_point(|k| *k <= t)
}

/// De Boor evaluation of a (homogeneous) B-spline at `t`.
fn de_boor(cps: &[[f64; 4]], knots: &[f64], degree: usize, t: f64) -> [f64; 4] {
    let k = find_span(knots, degree, t);
    let mut d: Vec<[f64; 4]> = (0..=degree).map(|j| cps[k - degree + j]).collect();
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let i = k - degree + j;
            let denom = knots[i + degree + 1 - r] - knots[i];
            let a = if denom.abs() < 1e-300 {
                0.0
            } else {
                (t - knots[i]) / denom
            };
            d[j] = hom_lerp(d[j - 1], d[j], a);
        }
    }
    d[degree]
}

impl HomCurve {
    fn new(c: &NurbsCurve) -> Self {
        let p = c.degree;
        let cps: Vec<[f64; 4]> = c
            .control_points
            .iter()
            .zip(&c.weights)
            .map(|(&q, &w)| [q[0] * w, q[1] * w, q[2] * w, w])
            .collect();
        // The derivative curve: degree p−1 over the knot vector with the two
        // outermost knots dropped.
        #[allow(clippy::cast_precision_loss)] // the degree is tiny
        let dcps: Vec<[f64; 4]> = cps
            .windows(2)
            .enumerate()
            .map(|(i, w)| {
                let denom = c.knots[i + p + 1] - c.knots[i + 1];
                let s = if denom.abs() < 1e-300 {
                    0.0
                } else {
                    p as f64 / denom
                };
                [
                    (w[1][0] - w[0][0]) * s,
                    (w[1][1] - w[0][1]) * s,
                    (w[1][2] - w[0][2]) * s,
                    (w[1][3] - w[0][3]) * s,
                ]
            })
            .collect();
        HomCurve {
            degree: p,
            knots: c.knots.clone(),
            cps,
            dknots: c.knots[1..c.knots.len() - 1].to_vec(),
            dcps,
        }
    }

    fn domain(&self) -> (f64, f64) {
        let n = self.knots.len() - self.degree - 1;
        (self.knots[self.degree], self.knots[n])
    }

    /// The rational point and first derivative at `t` (quotient rule).
    fn point_deriv(&self, t: f64) -> ([f64; 3], [f64; 3]) {
        let h = de_boor(&self.cps, &self.knots, self.degree, t);
        let hd = de_boor(&self.dcps, &self.dknots, self.degree - 1, t);
        let w = h[3];
        let point = [h[0] / w, h[1] / w, h[2] / w];
        let deriv = [
            (hd[0] - point[0] * hd[3]) / w,
            (hd[1] - point[1] * hd[3]) / w,
            (hd[2] - point[2] * hd[3]) / w,
        ];
        (point, deriv)
    }

    /// Points along the curve from its start to its end, two steps per degree
    /// to a span.
    fn samples(&self) -> impl Iterator<Item = [f64; 3]> + '_ {
        let spans = (self.degree..self.cps.len()).filter(|k| self.knots[k + 1] > self.knots[*k]);
        let steps = 2 * u32::try_from(self.degree).unwrap_or(0);
        spans.flat_map(move |k| {
            let (a, b) = (self.knots[k], self.knots[k + 1]);
            let at = move |s| a + (b - a) * (f64::from(s) / f64::from(steps));
            (0..=steps).map(move |s| self.point_deriv(at(s)).0)
        })
    }

    /// The curve parameter of a point (assumed on or near the curve): a coarse
    /// per-span sampling picks the nearest start, then a point-projection
    /// iteration refines it to machine precision.
    fn invert_point(&self, target: [f64; 3]) -> Option<f64> {
        let (lo, hi) = self.domain();
        let span = hi - lo;
        if !span.is_finite() || span <= 0.0 {
            return None;
        }
        let mut best = (f64::MAX, lo);
        for w in self.knots.windows(2) {
            if w[1] - w[0] < 1e-300 || w[1] <= lo || w[0] >= hi {
                continue;
            }
            for s in 0..=8_i32 {
                let t = w[0] + (w[1] - w[0]) * (f64::from(s) / 8.0);
                let (p, _) = self.point_deriv(t);
                let d = sub(p, target);
                let d2 = dot(d, d);
                if d2 < best.0 {
                    best = (d2, t);
                }
            }
        }
        let mut t = best.1;
        for _ in 0..30 {
            let (p, dv) = self.point_deriv(t);
            let dd = dot(dv, dv);
            if dd < 1e-300 {
                break;
            }
            let dt = dot(sub(target, p), dv) / dd;
            t = (t + dt).clamp(lo, hi);
            if dt.abs() < 1e-13 * span {
                break;
            }
        }
        let size = 1.0 + dot(target, target).sqrt();
        Some(self.nearer_place(target, t, 1e-9 * size))
    }

    /// `t`, or where it is more than `tol` off `target`, the place on the curve
    /// nearest to it if that is ten times as near: on a curve that winds within
    /// a span, the nearest of a few samples may lie on another turn than the
    /// point. A point a little off the curve has other places about as near,
    /// and stays where it was.
    fn nearer_place(&self, target: [f64; 3], t: f64, tol: f64) -> f64 {
        // The distance at a parameter, and a number of the sign of its slope.
        let off = |t: f64| {
            let (p, dv) = self.point_deriv(t);
            let d = sub(p, target);
            (dot(d, d).sqrt(), dot(d, dv))
        };
        let first = off(t).0;
        if first.is_nan() || first <= tol {
            return t;
        }
        let mut best = (0.1 * first, t);
        // The square of the distance has twice the curve's degree, and the
        // samples crowd towards the ends of a span as its turns may.
        let steps = 4 * self.degree;
        for k in self.degree..self.cps.len() {
            let (a, b) = (self.knots[k], self.knots[k + 1]);
            if b - a < 1e-300 || self.span_distance(k, target) >= best.0 {
                continue;
            }
            let (mut before, mut slope) = (a, 0.0);
            for s in 0..=steps {
                #[allow(clippy::cast_precision_loss)] // the degree is tiny
                let angle = std::f64::consts::PI * s as f64 / steps as f64;
                let u = a + (b - a) * (0.5 - 0.5 * angle.cos());
                let (d, slope_here) = off(u);
                if d < best.0 {
                    best = (d, u);
                }
                // A nearest place lies between: halve down to it.
                if slope < 0.0 && slope_here > 0.0 {
                    let (mut lo, mut hi) = (before, u);
                    for _ in 0..60 {
                        let mid = f64::midpoint(lo, hi);
                        if off(mid).1 < 0.0 {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    let d = off(lo).0;
                    if d < best.0 {
                        best = (d, lo);
                    }
                }
                (before, slope) = (u, slope_here);
            }
        }
        best.1
    }

    /// A distance `target` is at least from the curve in span `k`: the one to
    /// the box of the span's control points, which holds the span where every
    /// weight is positive.
    fn span_distance(&self, k: usize, target: [f64; 3]) -> f64 {
        let cps = &self.cps[k - self.degree..=k];
        if !cps.iter().all(|h| h[3] > 0.0) {
            return 0.0;
        }
        let gap = |x: usize| {
            let (lo, hi) = cps
                .iter()
                .map(|h| h[x] / h[3])
                .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
            (lo - target[x]).max(target[x] - hi).max(0.0)
        };
        let d = [gap(0), gap(1), gap(2)];
        dot(d, d).sqrt()
    }
}

/// Insert `t` once (Boehm), updating the homogeneous control points and the
/// expanded knot vector in place.
fn insert_knot_once(cps: &mut Vec<[f64; 4]>, knots: &mut Vec<f64>, degree: usize, t: f64) {
    let k = find_span(knots, degree, t);
    let q: Vec<[f64; 4]> = ((k - degree + 1)..=k)
        .map(|i| {
            let denom = knots[i + degree] - knots[i];
            let a = if denom.abs() < 1e-300 {
                0.0
            } else {
                (t - knots[i]) / denom
            };
            hom_lerp(cps[i - 1], cps[i], a)
        })
        .collect();
    let tail = cps[k..].to_vec();
    cps.truncate(k - degree + 1);
    cps.extend(q);
    cps.extend(tail);
    knots.insert(k + 1, t);
}

/// The exact subcurve of a NURBS over `[t0, t1]` (both inside the domain,
/// `t0 < t1`): each end is knot-inserted to full multiplicity and the clamped
/// slice between them is taken.
fn bspline_segment(c: &NurbsCurve, t0: f64, t1: f64) -> Option<NurbsCurve> {
    let p = c.degree;
    let mut knots = c.knots.clone();
    let mut cps: Vec<[f64; 4]> = c
        .control_points
        .iter()
        .zip(&c.weights)
        .map(|(&q, &w)| [q[0] * w, q[1] * w, q[2] * w, w])
        .collect();
    let n = knots.len() - p - 1;
    let eps = 1e-9 * (knots[n] - knots[p]).abs();
    if t1 - t0 <= eps {
        return None;
    }
    for &t in &[t0, t1] {
        let mult = knots.iter().filter(|k| (**k - t).abs() <= eps).count();
        for _ in mult..p {
            insert_knot_once(&mut cps, &mut knots, p, t);
        }
    }
    let n_le = knots.iter().filter(|k| **k <= t0 + eps).count();
    let cp_start = n_le.checked_sub(p + 1)?;
    let interior: Vec<f64> = knots
        .iter()
        .copied()
        .filter(|k| *k > t0 + eps && *k < t1 - eps)
        .collect();
    let mut seg_knots = vec![t0; p + 1];
    seg_knots.extend(interior);
    seg_knots.extend(vec![t1; p + 1]);
    let n_seg = seg_knots.len() - p - 1;
    if cp_start + n_seg > cps.len() {
        return None;
    }
    let (control_points, weights) = cps[cp_start..cp_start + n_seg]
        .iter()
        .map(|h| ([h[0] / h[3], h[1] / h[3], h[2] / h[3]], h[3]))
        .unzip();
    Some(NurbsCurve {
        degree: p,
        control_points,
        weights,
        knots: seg_knots,
    })
}

/// Reverse a curve's direction (mirrored knots over the domain).
fn reverse_curve(c: &NurbsCurve) -> NurbsCurve {
    let (a, b) = (c.knots[0], c.knots[c.knots.len() - 1]);
    NurbsCurve {
        degree: c.degree,
        control_points: c.control_points.iter().rev().copied().collect(),
        weights: c.weights.iter().rev().copied().collect(),
        knots: c.knots.iter().rev().map(|k| a + b - k).collect(),
    }
}

/// Resolve one trim of a B-spline basis to a parameter: a `PARAMETER_VALUE` is
/// already in the basis's own knot space (unit-free); a `CARTESIAN_POINT` is
/// inverted by point projection. Ordered by `master_representation`.
fn bspline_trim_param(
    cx: Ctx<'_>,
    trim: &[m::TrimmingSelectRef],
    hc: &HomCurve,
    master: m::TrimmingPreference,
) -> Option<f64> {
    let parameter = || {
        trim.iter().find_map(|s| match s {
            m::TrimmingSelectRef::ParameterValue(v) => Some(*v),
            _ => None,
        })
    };
    let cartesian = || {
        let p = trim.iter().find_map(|s| trim_point(cx, s))?;
        hc.invert_point(p)
    };
    let t = match master {
        m::TrimmingPreference::Cartesian => cartesian().or_else(parameter),
        _ => parameter().or_else(cartesian),
    }?;
    let (a, b) = hc.domain();
    let (lo, hi) = (a.min(b), a.max(b));
    let tol = 1e-7 * (hi - lo);
    if !(lo - tol..=hi + tol).contains(&t) {
        return None;
    }
    Some(snap_param(hc, t))
}

/// Snap a parameter to an existing knot so an inversion residual cannot
/// create a sliver span on insertion.
fn snap_param(hc: &HomCurve, t: f64) -> f64 {
    let (lo, hi) = hc.domain();
    let snap = 1e-7 * (hi - lo);
    hc.knots
        .iter()
        .copied()
        .find(|k| (k - t).abs() <= snap)
        .unwrap_or(t)
}

/// Extract the segment from `t0` to `t1` — the `trim_1` → `trim_2` (or edge
/// start → end) direction; `sense` says that direction has increasing
/// parameter. A closed basis has a double solution at its seam, normalized by
/// the direction, and a segment may cross the seam. The error says how the
/// ends lie on the curve, not why: the caller knows what gave them.
fn segment_between_params(
    basis: &NurbsCurve,
    hc: &HomCurve,
    (t0, t1): (f64, f64),
    sense: bool,
) -> Result<NurbsCurve, &'static str> {
    let (lo, hi) = hc.domain();
    let eps = 1e-7 * (hi - lo);
    let meet = |u: f64, v: f64| {
        let (a, _) = hc.point_deriv(u);
        let (b, _) = hc.point_deriv(v);
        let d = sub(a, b);
        let size = 1.0 + dot(a, a).sqrt().max(dot(b, b).sqrt());
        dot(d, d).sqrt() <= 1e-9 * size
    };
    // The segment runs from `from` up to `to` in the parameter.
    let (mut from, mut to) = if sense { (t0, t1) } else { (t1, t0) };
    let closed = from > to && meet(lo, hi);
    // The seam of a closed basis is both `lo` and `hi`; pick the side that
    // makes the direction consistent.
    if closed {
        if (from - hi).abs() <= eps {
            from = lo;
        } else if (to - lo).abs() <= eps {
            to = hi;
        }
    }
    // So near that a rounding may have put `from` after `to`.
    let one_place = (to - from).abs() <= eps;
    let segment = if from < to {
        bspline_segment(basis, from, to).ok_or("the B-spline curve cannot be cut at the ends")
    } else if closed && !one_place {
        two_turns(basis, (lo, hi))
            .and_then(|c| bspline_segment(&c, from, hi + (to - lo)))
            .ok_or("the B-spline curve cannot be cut at the ends")
    } else {
        Err("the ends lie against the given direction on an open B-spline curve")
    };
    match segment {
        Ok(c) if sense => Ok(c),
        Ok(c) => Ok(reverse_curve(&c)),
        Err(_) if one_place => Err("both ends fall on the same point of the B-spline curve"),
        Err(why) => Err(why),
    }
}

/// A closed curve of domain `lo` to `hi` with a second turn after it, from `hi`
/// on, so that a part across the seam can be cut out like any other. A periodic
/// curve stays as smooth at the seam as it is; a clamped one, or one that ends
/// where it starts but does not repeat, has a knot of multiplicity `degree`
/// there.
fn two_turns(c: &NurbsCurve, (lo, hi): (f64, f64)) -> Option<NurbsCurve> {
    let p = c.degree;
    let close = |a: f64, b: f64, size: f64| (a - b).abs() <= 1e-9 * size;
    // The control points the end of a turn has in common with the start of the
    // next. The outermost knots shape nothing, and files give them any value.
    let at_seam = c.knots[1..=p].iter().filter(|k| close(**k, lo, hi - lo));
    let shared = p + 1 - at_seam.count();
    let turn = c.control_points.len() - shared;
    let scale = c.weights[turn] / c.weights[0];
    let repeats = !close(c.knots[p + 1], lo, hi - lo)
        && !close(c.knots[c.control_points.len() - 1], hi, hi - lo)
        && (1..p + shared).all(|i| close(c.knots[i] - lo, c.knots[i + turn] - hi, hi - lo))
        && (0..shared).all(|i| {
            let (a, b) = (c.control_points[i], c.control_points[i + turn]);
            let size = 1.0 + dot(a, a).sqrt();
            let w = c.weights[i + turn];
            (0..3).all(|k| close(a[k], b[k], size)) && close(c.weights[i] * scale, w, w.abs())
        });
    let (c, shared) = if repeats {
        (c.clone(), shared)
    } else {
        (bspline_segment(c, lo, hi)?, 1)
    };
    let turn = c.control_points.len() - shared;
    let scale = c.weights[turn] / c.weights[0];
    // Joined at the seam knot: the spans beside it are longer than the knots
    // there are apart, so the knots stay in order.
    let next = c.knots[p + 1..].iter().map(|k| hi + (k - lo));
    Some(NurbsCurve {
        degree: p,
        control_points: [&c.control_points[..turn], &c.control_points].concat(),
        weights: (c.weights[..turn].iter().copied())
            .chain(c.weights.iter().map(|w| w * scale))
            .collect(),
        knots: c.knots[..=turn + p].iter().copied().chain(next).collect(),
    })
}

/// A trimmed curve over a B-spline-family basis: resolve both trims to
/// parameters and extract the exact segment.
fn trimmed_bspline_to_nurbs(
    cx: Ctx<'_>,
    t: &m::TrimmedCurve,
    basis: &NurbsCurve,
) -> Option<NurbsCurve> {
    let hc = HomCurve::new(basis);
    let master = t.master_representation;
    let (Some(t0), Some(t1)) = (
        bspline_trim_param(cx, &t.trim_1, &hc, master),
        bspline_trim_param(cx, &t.trim_2, &hc, master),
    ) else {
        cx.warn("TRIMMED_CURVE.to_nurbs: no usable trim on a B-spline basis".to_owned());
        return None;
    };
    segment_between_params(basis, &hc, (t0, t1), t.sense_agreement)
        .map_err(|why| cx.warn(format!("TRIMMED_CURVE.to_nurbs: {why}")))
        .ok()
}

// --- surface curves (3D-curve + on-surface association containers) ---

/// Resolve through surface-curve containers to the underlying 3D curve.
/// `SURFACE_CURVE` and its subtypes pair a `curve_3d` with the same curve's
/// on-surface (pcurve) representations; the 3D curve carries the geometry.
/// The unwrap is an iterative hop (never recursion), so malformed nested or
/// self-referencing containers terminate; the limit is far above the real
/// nesting depth of one.
fn resolve_curve_3d<'m>(cx: Ctx<'m>, r: &'m m::CurveRef) -> Option<&'m m::CurveRef> {
    let mut cur = r;
    for _ in 0..16 {
        cur = match cur {
            m::CurveRef::SurfaceCurve(id) => &cx.model.surface_curve_arena.get(id.0).curve_3d,
            m::CurveRef::SeamCurve(id) => &cx.model.seam_curve_arena.get(id.0).curve_3d,
            m::CurveRef::BoundedSurfaceCurve(id) => {
                &cx.model.bounded_surface_curve_arena.get(id.0).curve_3d
            }
            m::CurveRef::IntersectionCurve(id) => {
                &cx.model.intersection_curve_arena.get(id.0).curve_3d
            }
            other => return Some(other),
        };
    }
    cx.warn("SURFACE_CURVE.to_nurbs: curve_3d container nesting too deep".to_owned());
    None
}

/// The terminal whole-curve dispatch for an already-resolved (non-container)
/// curve: trimmed / full conics / composite / the bounded B-spline family.
fn resolved_curve_to_nurbs(cx: Ctx<'_>, r: &m::CurveRef) -> Option<NurbsCurve> {
    match r {
        m::CurveRef::TrimmedCurve(id) => {
            trimmed_to_nurbs(cx, cx.model.trimmed_curve_arena.get(id.0))
        }
        m::CurveRef::Circle(id) => circle_to_nurbs(cx, cx.model.circle_arena.get(id.0)),
        m::CurveRef::Ellipse(id) => ellipse_to_nurbs(cx, cx.model.ellipse_arena.get(id.0)),
        m::CurveRef::CompositeCurve(id) => {
            composite_to_nurbs(cx, cx.model.composite_curve_arena.get(id.0))
        }
        // Unbounded: a caller with bounds handles them, or none applies.
        m::CurveRef::Line(_) | m::CurveRef::Parabola(_) | m::CurveRef::Hyperbola(_) => None,
        other if converts_as_basis(other) => trimmed_basis_nurbs(cx, other),
        other => {
            cx.warn(format!(
                "{} is not converted to NURBS here",
                Ctx::keyword(other.entity_key())
            ));
            None
        }
    }
}

/// Convert a surface-curve container by delegating to its 3D curve.
pub(crate) fn surface_curve_3d_to_nurbs(cx: Ctx<'_>, r: &m::CurveRef) -> Option<NurbsCurve> {
    resolved_curve_to_nurbs(cx, resolve_curve_3d(cx, r)?)
}

/// How far apart, against the length of its control polygon, the ends of a
/// curve may be that a closed edge takes as closed. Files hold closed curves
/// whose ends are up to a thousandth of their length apart, and open ones under
/// a closed edge whose ends are a tenth of it apart or more.
const CLOSED_GAP: f64 = 1e-2;

fn polygon_length(c: &NurbsCurve) -> f64 {
    c.control_points
        .windows(2)
        .map(|w| {
            let d = sub(w[1], w[0]);
            dot(d, d).sqrt()
        })
        .sum()
}

/// The bounded NURBS of a b-rep edge: its geometry between the two vertex
/// points `p0`/`p1`, in the edge's own direction (start → end). `same_sense`
/// says the edge direction agrees with the curve's parameter direction.
/// Contrast with `Curve::to_nurbs`, which converts the whole curve — here an
/// unbounded line becomes the finite segment and a partial arc/span is cut
/// out; an edge whose two vertices coincide is a closed edge and yields the
/// whole (closed) curve, reversed when `same_sense` is false, starting at the
/// curve's parameter origin rather than at the vertex. A curve that does not
/// close is refused there.
pub(crate) fn edge_to_nurbs(
    cx: Ctx<'_>,
    geometry: &m::CurveRef,
    p0: [f64; 3],
    p1: [f64; 3],
    same_sense: bool,
) -> Option<NurbsCurve> {
    let r = resolve_curve_3d(cx, geometry)?;
    if is_closed(&[p0, p1]) {
        // A closed edge: the whole (closed) curve.
        if matches!(r, m::CurveRef::Line(_)) {
            cx.warn("EDGE_CURVE.to_nurbs: closed edge on a line".to_owned());
            return None;
        }
        if let Some((conic, _)) = OpenConic::of(cx, r) {
            cx.warn(format!(
                "EDGE_CURVE.to_nurbs: closed edge on a {}",
                conic.keyword()
            ));
            return None;
        }
        let whole = resolved_curve_to_nurbs(cx, r)?;
        let hc = HomCurve::new(&whole);
        let (lo, hi) = hc.domain();
        let gap = sub(hc.point_deriv(lo).0, hc.point_deriv(hi).0);
        let gap = dot(gap, gap).sqrt();
        // Not finite where an end has weight zero.
        if !gap.is_finite()
            || (gap > 1e-9 * coordinate_size(&p0, &p1) && gap > CLOSED_GAP * polygon_length(&whole))
        {
            cx.warn(format!(
                "EDGE_CURVE.to_nurbs: closed edge on a curve whose ends are {gap:.1e} apart"
            ));
            return None;
        }
        return Some(if same_sense {
            whole
        } else {
            reverse_curve(&whole)
        });
    }
    match r {
        m::CurveRef::Line(_) => Some(NurbsCurve {
            degree: 1,
            control_points: vec![p0, p1],
            weights: vec![1.0, 1.0],
            knots: vec![0.0, 0.0, 1.0, 1.0],
        }),
        m::CurveRef::Circle(id) => {
            let c = cx.model.circle_arena.get(id.0);
            let ab = (c.radius, c.radius);
            let frame = round_frame(cx, &c.position, ab)?;
            Some(conic_edge_arc(frame, ab, p0, p1, same_sense))
        }
        m::CurveRef::Ellipse(id) => {
            let e = cx.model.ellipse_arena.get(id.0);
            let ab = (e.semi_axis_1, e.semi_axis_2);
            let frame = round_frame(cx, &e.position, ab)?;
            Some(conic_edge_arc(frame, ab, p0, p1, same_sense))
        }
        r @ (m::CurveRef::Parabola(_) | m::CurveRef::Hyperbola(_)) => {
            let (conic, frame) = OpenConic::of(cx, r)?;
            let (u0, u1) = (conic.param(frame, p0), conic.param(frame, p1));
            open_conic_segment(cx, conic, frame, u0, u1, "EDGE_CURVE")
        }
        other => {
            let whole = resolved_curve_to_nurbs(cx, other)?;
            let hc = HomCurve::new(&whole);
            let param = |p| {
                let t = hc.invert_point(p).filter(|t| t.is_finite())?;
                Some(snap_param(&hc, t))
            };
            let (Some(t0), Some(t1)) = (param(p0), param(p1)) else {
                cx.warn(
                    "EDGE_CURVE.to_nurbs: no position on the B-spline curve computed for a vertex"
                        .to_owned(),
                );
                return None;
            };
            segment_between_params(&whole, &hc, (t0, t1), same_sense)
                .map_err(|why| {
                    let off = |t: f64, p: [f64; 3]| {
                        let d = sub(hc.point_deriv(t).0, p);
                        dot(d, d).sqrt()
                    };
                    cx.warn(format!(
                        "EDGE_CURVE.to_nurbs: {why} (start vertex {:.1e} off the curve, \
                         end vertex {:.1e})",
                        off(t0, p0),
                        off(t1, p1)
                    ));
                })
                .ok()
        }
    }
}

/// The arc of a circle/ellipse between two on-curve points, sweeping in the
/// `sense` parameter direction (which of the two arcs between the points).
fn conic_edge_arc(
    frame: Frame,
    ab: (f64, f64),
    p0: [f64; 3],
    p1: [f64; 3],
    sense: bool,
) -> NurbsCurve {
    use std::f64::consts::TAU;
    let (center, x, y, _) = frame;
    let angle = |p: [f64; 3]| {
        let d = sub(p, center);
        (dot(d, y) / ab.1).atan2(dot(d, x) / ab.0)
    };
    let theta1 = angle(p0);
    let mut theta2 = angle(p1);
    if sense {
        while theta2 <= theta1 {
            theta2 += TAU;
        }
    } else {
        while theta2 >= theta1 {
            theta2 -= TAU;
        }
    }
    arc_nurbs(center, x, y, ab.0, ab.1, theta1, theta2 - theta1)
}

// --- open conics: parabola, hyperbola ---

/// A parabola or a hyperbola, the two conics without a closed form: a span
/// between two parameters converts exactly. Parameters are as ISO 10303-42
/// defines them — parabola `C + F(u² x + 2u y)`, hyperbola
/// `C + R1 cosh(u) x + R2 sinh(u) y` (the branch along `x`).
#[derive(Clone, Copy)]
enum OpenConic {
    Parabola { focal: f64 },
    Hyperbola { semi_axis: f64, semi_imag_axis: f64 },
}

impl OpenConic {
    /// The conic a curve reference names, with its frame; `None` for any other
    /// curve or a placement without a 3D frame.
    fn of(cx: Ctx<'_>, r: &m::CurveRef) -> Option<(Self, Frame)> {
        match r {
            m::CurveRef::Parabola(id) => {
                let p = cx.model.parabola_arena.get(id.0);
                let conic = OpenConic::Parabola {
                    focal: p.focal_dist,
                };
                Some((conic, placement_frame_3d(cx, &p.position)?))
            }
            m::CurveRef::Hyperbola(id) => {
                let h = cx.model.hyperbola_arena.get(id.0);
                let conic = OpenConic::Hyperbola {
                    semi_axis: h.semi_axis,
                    semi_imag_axis: h.semi_imag_axis,
                };
                Some((conic, placement_frame_3d(cx, &h.position)?))
            }
            _ => None,
        }
    }

    fn keyword(self) -> &'static str {
        match self {
            OpenConic::Parabola { .. } => "parabola",
            OpenConic::Hyperbola { .. } => "hyperbola",
        }
    }

    /// The parameter of the curve point level with `p` along the frame's `y`.
    fn param(self, frame: Frame, p: [f64; 3]) -> f64 {
        let (center, _, y, _) = frame;
        let ly = dot(sub(p, center), y);
        match self {
            OpenConic::Parabola { focal } => ly / (2.0 * focal),
            OpenConic::Hyperbola { semi_imag_axis, .. } => (ly / semi_imag_axis).asinh(),
        }
    }

    /// The span from parameter `u0` to `u1`, exactly: a quadratic Bézier for a
    /// parabola, rational quadratic pieces for a hyperbola. `None` when a value
    /// is not finite (a zero focal distance, or a hyperbola parameter past
    /// where `cosh` overflows).
    // Piece counts convert to/from f64 for the knot vector; they are small.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn segment(self, frame: Frame, u0: f64, u1: f64) -> Option<NurbsCurve> {
        let (center, x, y, _) = frame;
        let at = |lx: f64, ly: f64| add(center, add(scale(x, lx), scale(y, ly)));
        let curve = match self {
            OpenConic::Parabola { focal } => NurbsCurve {
                degree: 2,
                control_points: vec![
                    at(focal * u0 * u0, focal * 2.0 * u0),
                    at(focal * u0 * u1, focal * (u0 + u1)),
                    at(focal * u1 * u1, focal * 2.0 * u1),
                ],
                weights: vec![1.0; 3],
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            },
            OpenConic::Hyperbola {
                semi_axis,
                semi_imag_axis,
            } => {
                // cosh overflows past |u| ≈ 710; beyond that nothing is finite.
                if !(u0.abs() < 710.0 && u1.abs() < 710.0) {
                    return None;
                }
                let pieces = ((u1 - u0).abs().ceil() as usize).max(1);
                let du = (u1 - u0) / pieces as f64;
                let w = (du / 2.0).cosh();
                let on = |c: f64, s: f64| at(semi_axis * c, semi_imag_axis * s);
                let mut control_points = vec![on(u0.cosh(), u0.sinh())];
                let mut weights = vec![1.0];
                for k in 0..pieces {
                    let mid = u0 + du * (k as f64 + 0.5);
                    control_points.push(on(mid.cosh() / w, mid.sinh() / w));
                    weights.push(w);
                    let end = u0 + du * (k as f64 + 1.0);
                    control_points.push(on(end.cosh(), end.sinh()));
                    weights.push(1.0);
                }
                let mut knots = vec![0.0; 3];
                for i in 1..pieces {
                    knots.extend([i as f64; 2]);
                }
                knots.extend([pieces as f64; 3]);
                NurbsCurve {
                    degree: 2,
                    control_points,
                    weights,
                    knots,
                }
            }
        };
        curve
            .control_points
            .iter()
            .flatten()
            .chain(&curve.weights)
            .all(|v| v.is_finite())
            .then_some(curve)
    }
}

/// The parameter one trim of an open conic names: a `CARTESIAN_POINT` when the
/// trim has one, else its `PARAMETER_VALUE`. The point is taken whatever
/// `master_representation` prefers: writers disagree on the parabola's
/// parameter (Open CASCADE writes `2F·u`), while the point is unambiguous.
fn open_conic_trim_param(
    cx: Ctx<'_>,
    trim: &[m::TrimmingSelectRef],
    conic: OpenConic,
    frame: Frame,
) -> Option<f64> {
    let point = trim.iter().find_map(|s| trim_point(cx, s));
    if let Some(p) = point {
        return Some(conic.param(frame, p));
    }
    trim.iter().find_map(|s| match s {
        m::TrimmingSelectRef::ParameterValue(v) => Some(*v),
        _ => None,
    })
}

/// [`OpenConic::segment`], with a warning in place of a `None`.
fn open_conic_segment(
    cx: Ctx<'_>,
    conic: OpenConic,
    frame: Frame,
    u0: f64,
    u1: f64,
    what: &str,
) -> Option<NurbsCurve> {
    let curve = conic.segment(frame, u0, u1);
    if curve.is_none() {
        cx.warn(format!(
            "{what}.to_nurbs: {} span not finite",
            conic.keyword()
        ));
    }
    curve
}

// --- composite curves (segment chains joined into one NURBS) ---

/// Convert one composite-curve segment's parent curve. A trimmed curve is the
/// dominant case; the bounded B-spline family comes via the same direct table
/// as trimmed bases (again avoiding the generic dispatcher, so a malformed
/// self-referencing chain cannot recurse).
fn segment_parent_nurbs(cx: Ctx<'_>, r: &m::CurveRef) -> Option<NurbsCurve> {
    match r {
        m::CurveRef::TrimmedCurve(id) => {
            trimmed_to_nurbs(cx, cx.model.trimmed_curve_arena.get(id.0))
        }
        _ => trimmed_basis_nurbs(cx, r),
    }
}

/// Raise a clamped curve's degree by one — exactly. The curve is split into
/// Bézier pieces (every interior knot inserted to full multiplicity), each
/// piece is elevated by the closed form `C_i = a·B_{i−1} + (1−a)·B_i` with
/// `a = i/(p+1)` (in homogeneous coordinates), and the pieces are reassembled.
/// No knot removal afterwards: the representation is non-minimal (interior
/// multiplicity p+1) but the geometry is identical.
#[allow(clippy::cast_precision_loss)] // degrees are tiny
fn elevate_once(c: &NurbsCurve) -> Option<NurbsCurve> {
    let p = c.degree;
    let mut knots = c.knots.clone();
    let mut cps: Vec<[f64; 4]> = c
        .control_points
        .iter()
        .zip(&c.weights)
        .map(|(&q, &w)| [q[0] * w, q[1] * w, q[2] * w, w])
        .collect();
    let n = knots.len() - p - 1;
    let (lo, hi) = (knots[p], knots[n]);
    let eps = 1e-9 * (hi - lo).abs();
    let mut distinct: Vec<f64> = Vec::new();
    for &k in &c.knots {
        if k > lo + eps && k < hi - eps && !distinct.iter().any(|d| (d - k).abs() <= eps) {
            distinct.push(k);
        }
    }
    for &t in &distinct {
        let mult = knots.iter().filter(|k| (**k - t).abs() <= eps).count();
        for _ in mult..p {
            insert_knot_once(&mut cps, &mut knots, p, t);
        }
    }
    // Clamped + fully split: pieces are consecutive windows of p+1 control
    // points stepping by p.
    let m = distinct.len() + 1;
    if cps.len() != m * p + 1 {
        return None;
    }
    let mut out = Vec::with_capacity(m * (p + 1) + 1);
    for j in 0..m {
        let b = &cps[j * p..=j * p + p];
        let start = usize::from(j != 0); // share the boundary control point
        for i in start..=(p + 1) {
            out.push(if i == 0 {
                b[0]
            } else if i == p + 1 {
                b[p]
            } else {
                hom_lerp(b[i], b[i - 1], i as f64 / (p + 1) as f64)
            });
        }
    }
    let mut out_knots = vec![lo; p + 2];
    for &d in &distinct {
        out_knots.extend(std::iter::repeat_n(d, p + 1));
    }
    out_knots.extend(std::iter::repeat_n(hi, p + 2));
    let (control_points, weights) = out
        .iter()
        .map(|h| ([h[0] / h[3], h[1] / h[3], h[2] / h[3]], h[3]))
        .unzip();
    Some(NurbsCurve {
        degree: p + 1,
        control_points,
        weights,
        knots: out_knots,
    })
}

/// Join consecutive segment curves into one NURBS: clamp-normalize each (an
/// unclamped B-spline's end control points are not its end points), elevate
/// all to the maximum degree, verify each junction actually meets, rescale
/// weights across junctions (a projective no-op) and chain the knot vectors
/// over consecutive unit intervals.
#[allow(clippy::cast_precision_loss)] // segment indices are tiny
fn join_segments(cx: Ctx<'_>, parts: &[NurbsCurve]) -> Option<NurbsCurve> {
    let failed = || cx.warn("COMPOSITE_CURVE.to_nurbs: a segment cannot be joined".to_owned());
    let clamped: Option<Vec<NurbsCurve>> = parts
        .iter()
        .map(|c| {
            let p = c.degree;
            let n = c.knots.len() - p - 1;
            bspline_segment(c, c.knots[p], c.knots[n])
        })
        .collect();
    let Some(clamped) = clamped else {
        failed();
        return None;
    };
    let target = clamped.iter().map(|c| c.degree).max()?;
    let elevated: Option<Vec<NurbsCurve>> = clamped
        .into_iter()
        .map(|mut c| {
            while c.degree < target {
                c = elevate_once(&c)?;
            }
            Some(c)
        })
        .collect();
    let Some(elevated) = elevated else {
        failed();
        return None;
    };
    let size = elevated
        .iter()
        .flat_map(|c| c.control_points.iter())
        .flat_map(|q| q.iter())
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    let eps = 1e-9 * (1.0 + size);
    let p = target;
    let (mut cps, mut ws, mut knots) = (Vec::new(), Vec::new(), Vec::<f64>::new());
    for (i, seg) in elevated.iter().enumerate() {
        let (lo, hi) = (seg.knots[p], seg.knots[seg.knots.len() - p - 1]);
        if !(hi - lo).is_finite() || hi - lo <= 0.0 {
            failed();
            return None;
        }
        let remap = |k: f64| i as f64 + (k - lo) / (hi - lo);
        if i == 0 {
            knots.extend(seg.knots.iter().map(|&k| remap(k)));
            cps.extend(seg.control_points.iter().copied());
            ws.extend(seg.weights.iter().copied());
        } else {
            let prev: [f64; 3] = *cps.last()?;
            let d = sub(prev, seg.control_points[0]);
            if dot(d, d).sqrt() > eps {
                cx.warn(
                    "COMPOSITE_CURVE.to_nurbs: segments do not join (discontinuous)".to_owned(),
                );
                return None;
            }
            // The junction knot keeps multiplicity p (C0): drop one clamp
            // knot from the accumulated end and the p+1 leading clamps of
            // the incoming segment; the shared control point is kept once.
            knots.pop();
            knots.extend(seg.knots.iter().skip(p + 1).map(|&k| remap(k)));
            let w_scale = *ws.last()? / seg.weights[0];
            cps.extend(seg.control_points.iter().skip(1).copied());
            ws.extend(seg.weights.iter().skip(1).map(|w| w * w_scale));
        }
    }
    debug_assert_eq!(knots.len(), cps.len() + p + 1);
    Some(NurbsCurve {
        degree: p,
        control_points: cps,
        weights: ws,
        knots,
    })
}

/// A composite curve as one exact NURBS: each segment converts on its own
/// (reversed when `same_sense` is false) and the chain is joined. The last
/// segment's transition code only marks the curve open/closed, so joinability
/// is decided by the junctions themselves.
pub(crate) fn composite_to_nurbs(cx: Ctx<'_>, cc: &m::CompositeCurve) -> Option<NurbsCurve> {
    let mut parts = Vec::with_capacity(cc.segments.len());
    for s in &cc.segments {
        let m::CompositeCurveSegmentRef::CompositeCurveSegment(id) = s else {
            cx.warn("COMPOSITE_CURVE.to_nurbs: unsupported complex segment".to_owned());
            return None;
        };
        let seg = cx.model.composite_curve_segment_arena.get(id.0);
        let Some(mut c) = segment_parent_nurbs(cx, &seg.parent_curve) else {
            cx.warn("COMPOSITE_CURVE.to_nurbs: unsupported segment parent curve".to_owned());
            return None;
        };
        if !seg.same_sense {
            c = reverse_curve(&c);
        }
        parts.push(c);
    }
    if parts.is_empty() {
        cx.warn("COMPOSITE_CURVE.to_nurbs: no segments".to_owned());
        return None;
    }
    join_segments(cx, &parts)
}

// --- surfaces of revolution ---

/// Revolve profile control points, given in the axis frame as
/// `((a, b), h, weight)` — perpendicular components a/b along x/y and height h
/// along z — a full turn to build a rational surface. u is the full
/// 9-control-point circle; v is the profile. Each `CIRCLE_U` entry acts on
/// (a, b) as a complex multiplication: the even entries rotate by 0/90/180/
/// 270°, the odd `(±1, ±1)` entries rotate by the mid-angle and scale the
/// perpendicular part by √2 (the tangent-intersection corner; h unscaled).
/// Exact — a rotation is linear in (cos v, sin v).
fn revolve_frame_cps(
    frame: Frame,
    cps: &[((f64, f64), f64, f64)],
    degree_v: usize,
    knots_v: Vec<f64>,
) -> NurbsSurface {
    let (center, x, y, z) = frame;
    let w_u = circle_weights();
    let control_points = CIRCLE_U
        .iter()
        .map(|&(ux, uy)| {
            cps.iter()
                .map(|&((a, b), h, _)| {
                    let (ra, rb) = (ux * a - uy * b, ux * b + uy * a);
                    add(center, add(add(scale(x, ra), scale(y, rb)), scale(z, h)))
                })
                .collect()
        })
        .collect();
    let weights = w_u
        .iter()
        .map(|&wu| cps.iter().map(|&(_, _, wv)| wu * wv).collect())
        .collect();
    NurbsSurface {
        degree_u: 2,
        degree_v,
        control_points,
        weights,
        knots_u: CIRCLE_KNOTS.to_vec(),
        knots_v,
    }
}

/// Revolve a meridian profile (`(rho, h, weight)` control points, where `rho`
/// is the radial distance from the axis and `h` the height along it) a full
/// turn — the in-meridian-plane (b = 0) case of [`revolve_frame_cps`].
fn revolve_nurbs(
    center: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    z: [f64; 3],
    profile: &[(f64, f64, f64)],
    knots_v: Vec<f64>,
) -> NurbsSurface {
    let cps: Vec<((f64, f64), f64, f64)> = profile
        .iter()
        .map(|&(rho, h, w)| ((rho, 0.0), h, w))
        .collect();
    revolve_frame_cps((center, x, y, z), &cps, 2, knots_v)
}

/// Revolve an arbitrary NURBS profile curve a full turn around the frame's z
/// axis. Each profile control point is decomposed into the axis frame and
/// swept by the rational circle structure; v keeps the profile's degree and
/// knots. Exact for rational profiles too (the standard tensor construction).
pub(crate) fn revolve_curve(profile: &NurbsCurve, frame: Frame) -> NurbsSurface {
    let (center, x, y, z) = frame;
    let cps: Vec<((f64, f64), f64, f64)> = profile
        .control_points
        .iter()
        .zip(&profile.weights)
        .map(|(&p, &w)| {
            let d = sub(p, center);
            ((dot(d, x), dot(d, y)), dot(d, z), w)
        })
        .collect();
    revolve_frame_cps(frame, &cps, profile.degree, profile.knots.clone())
}

pub(crate) fn sphere_to_nurbs(cx: Ctx<'_>, s: &m::SphericalSurface) -> Option<NurbsSurface> {
    Some(sphere_nurbs(frame_of_3dref(cx, &s.position)?, s.radius))
}

/// A whole sphere of radius `r` about the frame's centre.
fn sphere_nurbs((center, x, y, z): Frame, r: f64) -> NurbsSurface {
    let w = std::f64::consts::FRAC_1_SQRT_2;
    // A 180° meridian (south pole → +x equator → north pole), two 90° arcs.
    let profile = [
        (0.0, -r, 1.0),
        (r, -r, w),
        (r, 0.0, 1.0),
        (r, r, w),
        (0.0, r, 1.0),
    ];
    let knots_v = vec![0., 0., 0., 1., 1., 2., 2., 2.];
    revolve_nurbs(center, x, y, z, &profile, knots_v)
}

pub(crate) fn torus_to_nurbs(cx: Ctx<'_>, t: &m::ToroidalSurface) -> Option<NurbsSurface> {
    Some(torus_nurbs(
        frame_of_3dref(cx, &t.position)?,
        t.major_radius,
        t.minor_radius,
    ))
}

/// A whole torus about the frame's axis: tube radius `r` around the circle of
/// radius `big`.
fn torus_nurbs((center, x, y, z): Frame, big: f64, r: f64) -> NurbsSurface {
    let w = std::f64::consts::FRAC_1_SQRT_2;
    // The full tube circle in the (rho, h) half-plane, centred at (major, 0).
    let profile = [
        (big + r, 0.0, 1.0),
        (big + r, r, w),
        (big, r, 1.0),
        (big - r, r, w),
        (big - r, 0.0, 1.0),
        (big - r, -r, w),
        (big, -r, 1.0),
        (big + r, -r, w),
        (big + r, 0.0, 1.0),
    ];
    revolve_nurbs(center, x, y, z, &profile, CIRCLE_KNOTS.to_vec())
}

/// The part of a degenerate torus its `select_outer` picks, on the torus's
/// own parametrization with the profile angle narrowed: the tube circle
/// crosses the axis where `cos v = −major / minor`, the outer lobe lies
/// between the two crossings through `v = 0`, the inner spindle through
/// `v = π` (on the far side of the axis, where the radius term is negative).
/// A tube that does not reach the axis has the whole circle as its outer lobe
/// and no spindle.
pub(crate) fn degenerate_torus_to_nurbs(
    cx: Ctx<'_>,
    t: &m::DegenerateToroidalSurface,
) -> Option<NurbsSurface> {
    let frame @ (center, x, _, z) = frame_of_3dref(cx, &t.position)?;
    let (big, r) = (t.major_radius, t.minor_radius);
    let crossing = (-big / r).clamp(-1.0, 1.0).acos();
    if crossing.is_nan() {
        cx.warn("DEGENERATE_TOROIDAL_SURFACE.to_nurbs: degenerate radii".to_owned());
        return None;
    }
    let (start, sweep) = if t.select_outer {
        (-crossing, 2.0 * crossing)
    } else {
        (crossing, 2.0 * (std::f64::consts::PI - crossing))
    };
    if sweep <= 0.0 {
        cx.warn(
            "DEGENERATE_TOROIDAL_SURFACE.to_nurbs: no inner spindle (minor radius not above major)"
                .to_owned(),
        );
        return None;
    }
    let profile = arc_nurbs(add(center, scale(x, big)), x, z, r, r, start, sweep);
    Some(revolve_curve(&profile, frame))
}

/// Assemble a B-spline surface from its raw pieces — shared by the standalone
/// `B_SPLINE_SURFACE_WITH_KNOTS` and the complex (rational) form. `weights` is
/// `None` for a non-rational surface (all `1.0`). `u`/`v` are each
/// `(knots, multiplicities)`.
fn nurbs_surface_from(
    cx: Ctx<'_>,
    degrees: (i64, i64),
    cp: &[Vec<m::CartesianPointRef>],
    u: (&[f64], &[i64]),
    v: (&[f64], &[i64]),
    weights: Option<&[Vec<f64>]>,
) -> Option<NurbsSurface> {
    let control_points: Vec<Vec<[f64; 3]>> = cp
        .iter()
        .map(|row| {
            row.iter()
                .map(|r| point_coords(cx, r))
                .collect::<Option<_>>()
        })
        .collect::<Option<_>>()?;
    let n_u = control_points.len();
    let n_v = control_points.first().map_or(0, Vec::len);
    if n_u == 0 || n_v == 0 || control_points.iter().any(|row| row.len() != n_v) {
        cx.warn("B_SPLINE_SURFACE.to_nurbs: empty or ragged control grid".to_owned());
        return None;
    }
    let weights = weights.map_or_else(|| vec![vec![1.0; n_v]; n_u], <[Vec<f64>]>::to_vec);
    let checked = if weights.len() == n_u && weights.iter().all(|row| row.len() == n_v) {
        expanded_knots(degrees.0, n_u, u.0, u.1)
            .and_then(|ku| Ok((ku, expanded_knots(degrees.1, n_v, v.0, v.1)?)))
    } else {
        Err("inconsistent weight/knot count")
    };
    let ((degree_u, knots_u), (degree_v, knots_v)) = match checked {
        Ok(uv) => uv,
        Err(why) => {
            cx.warn(format!("B_SPLINE_SURFACE.to_nurbs: {why}"));
            return None;
        }
    };
    Some(NurbsSurface {
        degree_u,
        degree_v,
        control_points,
        weights,
        knots_u,
        knots_v,
    })
}

/// Pass a standalone (non-rational) B-spline surface with explicit knots through.
pub(crate) fn bspline_surf_wk_to_nurbs(
    cx: Ctx<'_>,
    b: &m::BSplineSurfaceWithKnots,
) -> Option<NurbsSurface> {
    nurbs_surface_from(
        cx,
        (b.u_degree, b.v_degree),
        &b.control_points_list,
        (&b.u_knots, &b.u_multiplicities),
        (&b.v_knots, &b.v_multiplicities),
        None,
    )
}

/// Assemble a rational (or plain) B-spline surface from a complex instance's
/// parts — knots from a `B_SPLINE_SURFACE_WITH_KNOTS` part or derived from a
/// uniform-family marker part. `None` if it has no `B_SPLINE_SURFACE` part or
/// no knots, explicit or derived.
pub(crate) fn complex_bspline_surface_to_nurbs(
    cx: Ctx<'_>,
    parts: &[m::PartialEntity],
) -> Option<NurbsSurface> {
    let Some((u_degree, v_degree, cp)) = parts.iter().find_map(|p| match p {
        m::PartialEntity::BSplineSurface {
            u_degree,
            v_degree,
            control_points_list,
            ..
        } => Some((*u_degree, *v_degree, control_points_list)),
        _ => None,
    }) else {
        cx.warn("complex surface has no B_SPLINE_SURFACE part; not converted".to_owned());
        return None;
    };
    let explicit = parts.iter().find_map(|p| match p {
        m::PartialEntity::BSplineSurfaceWithKnots {
            u_knots,
            u_multiplicities,
            v_knots,
            v_multiplicities,
            ..
        } => Some((u_knots, u_multiplicities, v_knots, v_multiplicities)),
        _ => None,
    });
    let derived;
    let (u, v): (KnotsRef<'_>, KnotsRef<'_>) = if let Some((uk, um, vk, vm)) = explicit {
        ((uk, um), (vk, vm))
    } else {
        let Some(family) = parts.iter().find_map(|p| match p {
            m::PartialEntity::UniformSurface => Some(KnotFamily::Uniform),
            m::PartialEntity::QuasiUniformSurface => Some(KnotFamily::QuasiUniform),
            m::PartialEntity::BezierSurface => Some(KnotFamily::Bezier),
            _ => None,
        }) else {
            cx.warn("B_SPLINE_SURFACE.to_nurbs: a complex B-spline has no knots".to_owned());
            return None;
        };
        let n_v = cp.first().map_or(0, Vec::len);
        let (Some(u), Some(v)) = (
            family_knots(family, u_degree, cp.len()),
            family_knots(family, v_degree, n_v),
        ) else {
            cx.warn(
                "B_SPLINE_SURFACE.to_nurbs: control-grid size invalid for its knot family"
                    .to_owned(),
            );
            return None;
        };
        derived = (u, v);
        ((&derived.0.0, &derived.0.1), (&derived.1.0, &derived.1.1))
    };
    let weights = parts.iter().find_map(|p| match p {
        m::PartialEntity::RationalBSplineSurface { weights_data } => Some(weights_data.as_slice()),
        _ => None,
    });
    nurbs_surface_from(cx, (u_degree, v_degree), cp, u, v, weights)
}

// --- offset surfaces ---

/// A closed offset surface whole: an offset of a sphere or a torus that keeps
/// the surface's sense (see [`offset_patch`] for the open ones). `None` for
/// any other basis.
pub(crate) fn offset_to_nurbs(cx: Ctx<'_>, o: &m::OffsetSurface) -> Option<NurbsSurface> {
    let d = o.distance;
    match &o.basis_surface {
        m::SurfaceRef::SphericalSurface(i) => {
            let s = cx.model.spherical_surface_arena.get(i.0);
            let r = s.radius + d;
            if r <= 0.0 {
                return None;
            }
            Some(sphere_nurbs(frame_of_3dref(cx, &s.position)?, r))
        }
        m::SurfaceRef::ToroidalSurface(i) => {
            let t = cx.model.toroidal_surface_arena.get(i.0);
            let (big, r) = (t.major_radius, t.minor_radius + d);
            // A tube grown past the axis crosses itself.
            if r <= 0.0 || r > big * (1.0 + 1e-9) {
                return None;
            }
            Some(torus_nurbs(frame_of_3dref(cx, &t.position)?, big, r))
        }
        _ => None,
    }
}

/// An open offset surface bounded by a face, as [`plane_patch`] and
/// [`cylinder_cone_patch`] bound their basis: an offset of a plane, a
/// cylinder or a cone that keeps the surface's sense. The offset of a
/// cylinder or cone is the same kind of surface on the same placement — its
/// radius `r + d`, or `r + d / cos(semi_angle)` for a cone, the same semi-
/// angle. `None` for any other basis.
pub(crate) fn offset_patch(
    cx: Ctx<'_>,
    o: &m::OffsetSurface,
    points: &[[f64; 3]],
    holds: impl Fn([f64; 3], [f64; 3]) -> bool,
) -> Option<NurbsSurface> {
    let d = o.distance;
    match &o.basis_surface {
        m::SurfaceRef::Plane(i) => {
            plane_patch(cx, &cx.model.plane_arena.get(i.0).position, d, points)
        }
        m::SurfaceRef::CylindricalSurface(i) => {
            let c = cx.model.cylindrical_surface_arena.get(i.0);
            let r = c.radius + d;
            if r <= 0.0 {
                return None;
            }
            cylinder_cone_patch(cx, &c.position, r, 0.0, points, holds)
        }
        m::SurfaceRef::ConicalSurface(i) => {
            let c = cx.model.conical_surface_arena.get(i.0);
            let cos = (c.semi_angle * cx.angle_to_radians()).cos();
            // Past this the offset runs through the apex.
            if c.radius + d * cos < 0.0 {
                return None;
            }
            cylinder_cone_patch(
                cx,
                &c.position,
                c.radius + d / cos,
                c.semi_angle,
                points,
                holds,
            )
        }
        _ => None,
    }
}

// --- bounded patches from a face ---

/// How many turns a curve makes round the axis through `center` along `z`,
/// counted from its start to its end; negative against the axis.
pub(crate) fn turns_about(c: &NurbsCurve, center: [f64; 3], z: [f64; 3]) -> f64 {
    use std::f64::consts::{PI, TAU};
    let side = if z[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let Some((x, y, _)) = orthonormal_frame(z, side) else {
        return 0.0;
    };
    let (mut last, mut sum) = (None, 0.0);
    for p in HomCurve::new(c).samples() {
        let d = sub(p, center);
        let angle = dot(d, y).atan2(dot(d, x));
        let step = angle - last.unwrap_or(angle);
        sum += if step > PI {
            step - TAU
        } else if step < -PI {
            step + TAU
        } else {
            step
        };
        last = Some(angle);
    }
    sum / TAU
}

/// The range `lo..=hi` a face's boundary takes up along a cone, within `noise`,
/// carried on to the `apex` where the face reaches it: where the boundary sits
/// at one level, as the face closes nowhere else, and where the face `holds`
/// the apex inside. A cylinder's is not finite.
fn to_apex(
    (lo, hi): (f64, f64),
    apex: f64,
    noise: f64,
    holds: impl FnOnce() -> bool,
) -> (f64, f64) {
    let outside = || !(lo - noise..=hi + noise).contains(&apex);
    if apex.is_finite() && (hi - lo <= noise || (outside() && holds())) {
        (lo.min(apex), hi.max(apex))
    } else {
        (lo, hi)
    }
}

/// Whether an edge between these two vertex points is closed.
pub(crate) fn is_closed(ends: &[[f64; 3]]) -> bool {
    let [a, b] = ends else { return false };
    let d = sub(*b, *a);
    dot(d, d).sqrt() <= 1e-9 * coordinate_size(a, b)
}

/// One plus the largest coordinate of two points: what a distance between
/// them is measured against.
fn coordinate_size(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    1.0 + a.iter().chain(b).fold(0.0_f64, |m, v| m.max(v.abs()))
}

/// A finite bilinear patch of a `PLANE` at `position`, moved `offset` along
/// its normal, sized to the parameter-space bounding box of the face's
/// boundary points. The result is the *untrimmed* base surface over that box
/// — the face's edge loops trim it separately. `points` are the face's
/// boundary points in world coordinates — its edges' NURBS control points and
/// its vertex loops' vertices — so the box covers the face.
pub(crate) fn plane_patch(
    cx: Ctx<'_>,
    position: &m::Axis2Placement3dRef,
    offset: f64,
    points: &[[f64; 3]],
) -> Option<NurbsSurface> {
    let (origin, x, y, z) = frame_of_3dref(cx, position)?;
    let origin = add(origin, scale(z, offset));
    if points.is_empty() {
        return None;
    }
    let (mut u_lo, mut u_hi, mut v_lo, mut v_hi) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in points {
        let d = sub(*p, origin);
        let (u, v) = (dot(d, x), dot(d, y));
        u_lo = u_lo.min(u);
        u_hi = u_hi.max(u);
        v_lo = v_lo.min(v);
        v_hi = v_hi.max(v);
    }
    if u_hi - u_lo < 1e-12 || v_hi - v_lo < 1e-12 {
        cx.warn("PLANE face.to_nurbs: degenerate (collinear) parameter extent".to_owned());
        return None;
    }
    let corner = |u: f64, v: f64| add(origin, add(scale(x, u), scale(y, v)));
    Some(NurbsSurface {
        degree_u: 1,
        degree_v: 1,
        control_points: vec![
            vec![corner(u_lo, v_lo), corner(u_lo, v_hi)],
            vec![corner(u_hi, v_lo), corner(u_hi, v_hi)],
        ],
        weights: vec![vec![1.0; 2]; 2],
        knots_u: vec![0.0, 0.0, 1.0, 1.0],
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
    })
}

/// A cylinder or cone bounded by a face into a finite ruled patch: the full
/// circle (rational quadratic, u) swept linearly (v) between two axial levels,
/// taken from the axial span of the face's boundary points. `semi_angle`, in the
/// model's plane-angle unit, is `0.0` for a cylinder; for a cone the radius
/// grows `radius + v·tan(semi_angle)`.
///
/// Exact within the axial span (both surfaces are ruled). The full circle
/// over-covers a partial face — the edge loops trim it. A cone face that holds
/// the apex inside its boundary — as `holds` tells of an axis, a point of it
/// and its direction — reaches it. `None` if the axial span is degenerate.
pub(crate) fn cylinder_cone_patch(
    cx: Ctx<'_>,
    position: &m::Axis2Placement3dRef,
    radius: f64,
    semi_angle: f64,
    points: &[[f64; 3]],
    holds: impl Fn([f64; 3], [f64; 3]) -> bool,
) -> Option<NurbsSurface> {
    let (center, x, y, z) = frame_of_3dref(cx, position)?;
    if points.is_empty() {
        return None;
    }
    let (mut v_lo, mut v_hi) = (f64::MAX, f64::MIN);
    // The boundary's radial size, and the coordinates' magnitude, for the
    // rounding noise in `v`.
    let (mut size, mut magnitude) = (0.0_f64, 0.0_f64);
    for p in points {
        let rel = sub(*p, center);
        let v = dot(rel, z);
        v_lo = v_lo.min(v);
        v_hi = v_hi.max(v);
        let radial = sub(rel, scale(z, v));
        size = size.max(dot(radial, radial).sqrt());
        magnitude = magnitude.max(p.iter().fold(0.0, |m, c| m.max(c.abs())));
    }
    // The semi-angle is in the model's plane-angle unit.
    let slope = (semi_angle * cx.angle_to_radians()).tan();
    let noise = 1e-9 * size + 64.0 * f64::EPSILON * magnitude;
    let (v_lo, v_hi) = to_apex((v_lo, v_hi), -radius / slope, noise, || holds(center, z));
    if v_hi - v_lo < 1e-12 {
        cx.warn("CYLINDRICAL/CONICAL face.to_nurbs: degenerate axial extent".to_owned());
        return None;
    }
    let r_lo = radius + v_lo * slope;
    let r_hi = radius + v_hi * slope;
    let w_u = circle_weights();
    let control_points = CIRCLE_U
        .iter()
        .map(|&(ux, uy)| {
            let radial = add(scale(x, ux), scale(y, uy));
            vec![
                add(add(center, scale(z, v_lo)), scale(radial, r_lo)),
                add(add(center, scale(z, v_hi)), scale(radial, r_hi)),
            ]
        })
        .collect();
    let weights = w_u.iter().map(|&w| vec![w, w]).collect();
    Some(NurbsSurface {
        degree_u: 2,
        degree_v: 1,
        control_points,
        weights,
        knots_u: CIRCLE_KNOTS.to_vec(),
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
    })
}

/// The unbounded `LINE` profile of a `SURFACE_OF_LINEAR_EXTRUSION` bounded by
/// a face into a finite degree-1 segment (which [`extrude_patch`] then
/// sweeps): each boundary point lies on the plane the line sweeps, so it pins
/// the line parameter along the extrusion direction.
pub(crate) fn extruded_line_segment(
    cx: Ctx<'_>,
    line: &m::Line,
    axis: &m::VectorRef,
    points: &[[f64; 3]],
) -> Option<NurbsCurve> {
    let base = point_coords(cx, &line.pnt)?;
    let (d, _) = vector_parts(cx, &line.dir, ZERO_LINE)?;
    let (v, _) = vector_parts(cx, axis, ZERO_EXTRUSION)?;
    if points.is_empty() {
        return None;
    }
    // Each boundary point lies on the plane base + s·d + t·v; solve for s.
    let (dd, dv, vv) = (dot(d, d), dot(d, v), dot(v, v));
    let det = dd * vv - dv * dv;
    if det.abs() < 1e-12 {
        cx.warn(
            "SURFACE_OF_LINEAR_EXTRUSION face.to_nurbs: the line runs along the extrusion"
                .to_owned(),
        );
        return None;
    }
    let (mut s_lo, mut s_hi) = (f64::MAX, f64::MIN);
    for p in points {
        let w = sub(*p, base);
        let s = (vv * dot(d, w) - dv * dot(v, w)) / det;
        s_lo = s_lo.min(s);
        s_hi = s_hi.max(s);
    }
    Some(NurbsCurve {
        degree: 1,
        control_points: vec![add(base, scale(d, s_lo)), add(base, scale(d, s_hi))],
        weights: vec![1.0, 1.0],
        knots: vec![0.0, 0.0, 1.0, 1.0],
    })
}

/// A `SURFACE_OF_LINEAR_EXTRUSION` bounded by a face into a finite ruled patch:
/// the profile curve (u, already converted to NURBS) swept linearly (v) along
/// the extrusion direction between two levels taken from the span of the face's
/// boundary points. Only the vector's *direction* is used — its magnitude is a
/// parameter scale, not an extrusion length (the surface is formally unbounded).
///
/// The v-span is widened by the profile's own span along the direction (the
/// control-point hull bounds the curve), so the patch always covers the face —
/// the edge loops trim it. Exact within the span (the surface is ruled).
pub(crate) fn extrude_patch(
    cx: Ctx<'_>,
    profile: &NurbsCurve,
    axis: &m::VectorRef,
    points: &[[f64; 3]],
) -> Option<NurbsSurface> {
    let (d, _) = vector_parts(cx, axis, ZERO_EXTRUSION)?;
    if points.is_empty() {
        return None;
    }
    let span = |ps: &[[f64; 3]]| {
        ps.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            let t = dot(*p, d);
            (lo.min(t), hi.max(t))
        })
    };
    let (pc_lo, pc_hi) = span(&profile.control_points);
    let (b_lo, b_hi) = span(points);
    let (v_lo, v_hi) = (b_lo - pc_hi, b_hi - pc_lo);
    if v_hi - v_lo < 1e-12 {
        cx.warn("SURFACE_OF_LINEAR_EXTRUSION face.to_nurbs: degenerate extent".to_owned());
        return None;
    }
    let control_points = profile
        .control_points
        .iter()
        .map(|&cp| vec![add(cp, scale(d, v_lo)), add(cp, scale(d, v_hi))])
        .collect();
    let weights = profile.weights.iter().map(|&w| vec![w, w]).collect();
    Some(NurbsSurface {
        degree_u: profile.degree,
        degree_v: 1,
        control_points,
        weights,
        knots_u: profile.knots.clone(),
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
    })
}

/// A `LINE` profile of a surface of revolution, bounded by the face into a
/// finite degree-1 segment (which [`revolve_curve`] then sweeps). Height and
/// radius are rotation-invariant, so each boundary point pins the line parameter:
/// via its height along the axis for a slanted line (exact), or via the radius
/// equation for a line (nearly) perpendicular to the axis — all real roots are
/// taken, a safe over-cover. The line vector's magnitude is a parameter scale,
/// not an extent.
pub(crate) fn revolved_line_segment(
    cx: Ctx<'_>,
    line: &m::Line,
    frame: Frame,
    points: &[[f64; 3]],
    holds: impl Fn([f64; 3], [f64; 3]) -> bool,
) -> Option<NurbsCurve> {
    let (center, _, _, z) = frame;
    let base = point_coords(cx, &line.pnt)?;
    let (d, _) = vector_parts(cx, &line.dir, ZERO_LINE)?;
    if points.is_empty() {
        return None;
    }
    let rel = sub(base, center);
    let h_base = dot(rel, z);
    let dz = dot(d, z);
    // Perpendicular components of the line's base and direction.
    let w = sub(rel, scale(z, h_base));
    let u = sub(d, scale(z, dz));
    let (uu, wu, ww) = (dot(u, u), dot(w, u), dot(w, w));
    let (mut t_lo, mut t_hi) = (f64::MAX, f64::MIN);
    if dz.abs() >= 1e-7 {
        for p in points {
            let t = (dot(sub(*p, center), z) - h_base) / dz;
            t_lo = t_lo.min(t);
            t_hi = t_hi.max(t);
        }
        // A line that meets the axis sweeps a cone, whose apex a face may hold.
        let apex = -wu / uu;
        let off = add(w, scale(u, apex));
        let size = 1.0 + points.iter().flatten().fold(0.0_f64, |m, c| m.max(c.abs()));
        if uu >= 1e-12 && dot(off, off).sqrt() <= 1e-9 * size {
            let noise = 1e-9 * size / dz.abs();
            (t_lo, t_hi) = to_apex((t_lo, t_hi), apex, noise, || holds(center, z));
        }
    } else {
        if uu < 1e-12 {
            return None;
        }
        for p in points {
            let pr = sub(*p, center);
            let perp = sub(pr, scale(z, dot(pr, z)));
            // |w + t·u|² = |perp|², a quadratic in t; a vertex off the
            // surface has no real root and is skipped.
            let disc = wu * wu - uu * (ww - dot(perp, perp));
            if disc < 0.0 {
                continue;
            }
            let s = disc.sqrt();
            for t in [(-wu - s) / uu, (-wu + s) / uu] {
                t_lo = t_lo.min(t);
                t_hi = t_hi.max(t);
            }
        }
    }
    if t_hi - t_lo < 1e-12 {
        cx.warn("SURFACE_OF_REVOLUTION face.to_nurbs: degenerate line-profile extent".to_owned());
        return None;
    }
    Some(NurbsCurve {
        degree: 1,
        control_points: vec![add(base, scale(d, t_lo)), add(base, scale(d, t_hi))],
        weights: vec![1.0, 1.0],
        knots: vec![0.0, 0.0, 1.0, 1.0],
    })
}

#[cfg(test)]
mod tests {
    use super::find_span;

    /// The span by its definition, one knot after another.
    fn scanned_span(knots: &[f64], degree: usize, t: f64) -> usize {
        let n = knots.len() - degree - 1;
        if t >= knots[n] {
            return n - 1;
        }
        let mut k = degree;
        while k + 1 < n && knots[k + 1] <= t {
            k += 1;
        }
        k
    }

    /// Clamped and unclamped knots, up to many hundreds, some repeated: at each
    /// knot, close to it, between two and outside the domain.
    #[test]
    fn a_span_is_the_one_a_scan_finds() {
        for degree in 0..=5 {
            for distinct in [2, 3, 9, 400] {
                for end in [1, degree + 1] {
                    let mut knots = Vec::new();
                    for i in 0..distinct {
                        let ends = i == 0 || i == distinct - 1;
                        let times = if ends { end } else { 1 + i % degree.max(1) };
                        let knot = f64::from(u32::try_from(i * i).unwrap()) * 0.1;
                        knots.extend(std::iter::repeat_n(knot, times));
                    }
                    if knots.len() < 2 * (degree + 1) {
                        continue; // fewer control points than the degree needs
                    }
                    let near = |k: &f64| [k - 1.0, k - 1e-9, *k, k + 1e-9, k + 0.04, k + 1.0];
                    for t in knots.iter().flat_map(near) {
                        assert_eq!(
                            find_span(&knots, degree, t),
                            scanned_span(&knots, degree, t),
                            "degree {degree}, {distinct} distinct, ends {end}, t {t}"
                        );
                    }
                }
            }
        }
    }

    /// Knots a file gives in no order find a span of the curve all the same.
    #[test]
    fn a_span_of_unordered_knots_is_in_range() {
        let knots = [1e-17, 0.0, 5.0, 3.0, -2.0, 4.0, 4.0, 0.5];
        for degree in 0..=3 {
            for t in [-3.0, 0.0, 1e-17, 1.0, 3.5, 4.0, 9.0, f64::NAN] {
                let k = find_span(&knots, degree, t);
                assert!(
                    (degree..knots.len() - degree - 1).contains(&k),
                    "{degree} {t}"
                );
            }
        }
    }
}
