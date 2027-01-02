//! Opt-in NURBS conversion (`curve.to_nurbs()`): analytic curves (circle,
//! ellipse) become rational B-splines; a B-spline with knots passes through;
//! unsupported kinds return `None`. Curves are reached through anchored
//! `EDGE_CURVE`s (there is no standalone curve enumerator).

use step_io::model::{BSplineCurveId, EntityKey};
use step_io::read;
use step_io::scene::{Curve, CurveKind};
use step_io::scene::{NurbsCurve, Scene};

const HEADER: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
FILE_NAME('','',(''),(''),'','','');\n\
FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 3 1 4 }'));\n\
ENDSEC;\nDATA;\n";
const FOOTER: &str = "ENDSEC;\nEND-ISO-10303-21;\n";

// Four curves — circle, ellipse, B-spline-with-knots, line — each anchored as an
// EDGE_CURVE in one solid so `all_edges()` reaches them (topology is not
// enforced on read, so the edges may share vertices).
const CURVES: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(5.,0.,0.));\n\
#3=DIRECTION('',(0.,0.,1.));\n\
#4=DIRECTION('',(1.,0.,0.));\n\
#5=AXIS2_PLACEMENT_3D('',#1,#3,#4);\n\
#6=CARTESIAN_POINT('',(2.,0.,0.));\n\
#7=AXIS2_PLACEMENT_3D('',#6,#3,#4);\n\
#10=CIRCLE('',#5,1.0);\n\
#11=ELLIPSE('',#5,2.0,1.0);\n\
#12=CARTESIAN_POINT('',(0.,0.,0.));\n\
#13=CARTESIAN_POINT('',(1.,0.,0.));\n\
#14=CARTESIAN_POINT('',(1.,1.,0.));\n\
#15=B_SPLINE_CURVE_WITH_KNOTS('',1,(#12,#13,#14),.UNSPECIFIED.,.F.,.F.,(2,1,2),(0.,1.,2.),.UNSPECIFIED.);\n\
#16=VECTOR('',#4,1.0);\n\
#17=LINE('',#1,#16);\n\
#18=CIRCLE('',#7,3.0);\n\
#20=VERTEX_POINT('',#1);\n\
#21=VERTEX_POINT('',#2);\n\
#30=EDGE_CURVE('',#20,#21,#10,.T.);\n\
#31=EDGE_CURVE('',#20,#21,#11,.T.);\n\
#32=EDGE_CURVE('',#20,#21,#15,.T.);\n\
#33=EDGE_CURVE('',#20,#21,#17,.T.);\n\
#34=EDGE_CURVE('',#20,#21,#18,.T.);\n\
#60=CARTESIAN_POINT('',(0.,0.,0.));\n\
#61=CARTESIAN_POINT('',(1.,1.,0.));\n\
#62=CARTESIAN_POINT('',(2.,0.,0.));\n\
#63=(BOUNDED_CURVE()B_SPLINE_CURVE(2,(#60,#61,#62),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,0.5,1.))REPRESENTATION_ITEM(''));\n\
#64=EDGE_CURVE('',#20,#21,#63,.T.);\n\
#70=TRIMMED_CURVE('',#17,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(5.)),.T.,.PARAMETER.);\n\
#71=CARTESIAN_POINT('',(1.,0.,0.));\n\
#72=CARTESIAN_POINT('',(0.,1.,0.));\n\
#73=CARTESIAN_POINT('',(0.,-1.,0.));\n\
#74=TRIMMED_CURVE('',#10,(#71),(#72),.T.,.CARTESIAN.);\n\
#75=TRIMMED_CURVE('',#10,(#71),(#73),.T.,.CARTESIAN.);\n\
#76=EDGE_CURVE('',#20,#21,#70,.T.);\n\
#77=EDGE_CURVE('',#20,#21,#74,.T.);\n\
#78=EDGE_CURVE('',#20,#21,#75,.T.);\n\
#83=TRIMMED_CURVE('',#10,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(3.141592653589793)),.T.,.PARAMETER.);\n\
#84=EDGE_CURVE('',#20,#21,#83,.T.);\n\
#40=ORIENTED_EDGE('',*,*,#30,.T.);\n\
#41=ORIENTED_EDGE('',*,*,#31,.T.);\n\
#42=ORIENTED_EDGE('',*,*,#32,.T.);\n\
#43=ORIENTED_EDGE('',*,*,#33,.T.);\n\
#44=ORIENTED_EDGE('',*,*,#34,.T.);\n\
#65=ORIENTED_EDGE('',*,*,#64,.T.);\n\
#80=ORIENTED_EDGE('',*,*,#76,.T.);\n\
#81=ORIENTED_EDGE('',*,*,#77,.T.);\n\
#82=ORIENTED_EDGE('',*,*,#78,.T.);\n\
#85=ORIENTED_EDGE('',*,*,#84,.T.);\n\
#45=EDGE_LOOP('',(#40,#41,#42,#43,#44,#65,#80,#81,#82,#85));\n\
#46=FACE_OUTER_BOUND('',#45,.T.);\n\
#47=PLANE('',#5);\n\
#48=ADVANCED_FACE('',(#46),#47,.T.);\n\
#49=CLOSED_SHELL('',(#48));\n\
#50=MANIFOLD_SOLID_BREP('',#49);\n";

fn approx(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

fn cp_flat(n: &NurbsCurve) -> Vec<f64> {
    n.control_points.iter().flatten().copied().collect()
}

fn find<'m>(scene: &'m Scene<'m>, pred: impl Fn(&Curve<'m>) -> bool) -> Curve<'m> {
    scene
        .all_edges()
        .map(|e| e.curve())
        .find(pred)
        .expect("a matching curve")
}

#[test]
fn circle_becomes_rational_quadratic() {
    let src = format!("{HEADER}{CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    // The unit circle at the origin (radius 1).
    let circle = find(
        &scene,
        |c| matches!(c.kind(), CurveKind::Circle(cc) if (cc.radius - 1.0).abs() < 1e-9),
    );
    let n = circle.to_nurbs().expect("circle → nurbs");

    assert_eq!(n.degree, 2);
    let w = std::f64::consts::FRAC_1_SQRT_2;
    assert!(approx(&n.weights, &[1., w, 1., w, 1., w, 1., w, 1.]));
    assert!(approx(
        &n.knots,
        &[0., 0., 0., 1., 1., 2., 2., 3., 3., 4., 4., 4.]
    ));
    // On-circle points at 0°, 90°, 180°, 270°, plus a 45° corner control point.
    assert!(approx(
        &cp_flat(&n),
        &[
            1., 0., 0., // 0°
            1., 1., 0., // corner
            0., 1., 0., // 90°
            -1., 1., 0., // corner
            -1., 0., 0., // 180°
            -1., -1., 0., //
            0., -1., 0., // 270°
            1., -1., 0., //
            1., 0., 0., // back to 0°
        ]
    ));
}

#[test]
fn circle_scales_and_translates() {
    let src = format!("{HEADER}{CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    // Radius 3, centred at (2,0,0).
    let circle = find(
        &scene,
        |c| matches!(c.kind(), CurveKind::Circle(cc) if (cc.radius - 3.0).abs() < 1e-9),
    );
    let n = circle.to_nurbs().expect("circle → nurbs");
    assert!(approx(&n.control_points[0], &[5., 0., 0.])); // 2 + 3
    assert!(approx(&n.control_points[2], &[2., 3., 0.])); // centre + 3·y
    assert!(approx(&n.control_points[4], &[-1., 0., 0.])); // 2 − 3
}

#[test]
fn ellipse_scales_axes() {
    let src = format!("{HEADER}{CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let ellipse = find(&scene, |c| matches!(c.kind(), CurveKind::Ellipse(_)));
    let n = ellipse.to_nurbs().expect("ellipse → nurbs");
    // semi_axis_1 = 2 (x), semi_axis_2 = 1 (y).
    assert!(approx(&n.control_points[0], &[2., 0., 0.]));
    assert!(approx(&n.control_points[1], &[2., 1., 0.])); // corner: 2·x + 1·y
    assert!(approx(&n.control_points[2], &[0., 1., 0.]));
}

#[test]
fn bspline_with_knots_passes_through() {
    let src = format!("{HEADER}{CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let bs = find(&scene, |c| {
        matches!(c.kind(), CurveKind::BSplineWithKnots(_))
    });
    let n = bs.to_nurbs().expect("bspline → nurbs");
    assert_eq!(n.degree, 1);
    assert!(approx(&n.weights, &[1., 1., 1.]));
    assert!(approx(&n.knots, &[0., 0., 1., 2., 2.])); // expanded from mult (2,1,2)
    assert!(approx(&cp_flat(&n), &[0., 0., 0., 1., 0., 0., 1., 1., 0.]));
}

#[test]
fn complex_rational_bspline_passes_through() {
    let src = format!("{HEADER}{CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    // The rational B-spline arrives as a complex instance (kind() = Other).
    let bs = find(
        &scene,
        |c| matches!(c.kind(), CurveKind::Other(k) if k == "COMPLEX"),
    );
    let n = bs.to_nurbs().expect("complex rational bspline → nurbs");
    assert_eq!(n.degree, 2);
    // Weights come from the RATIONAL_B_SPLINE_CURVE part.
    assert!(approx(&n.weights, &[1., 0.5, 1.]));
    assert!(approx(&n.knots, &[0., 0., 0., 1., 1., 1.])); // mult (3,3)
    assert!(approx(&cp_flat(&n), &[0., 0., 0., 1., 1., 0., 2., 0., 0.]));

    assert!(
        scene.warnings().is_empty(),
        "unexpected warnings: {:?}",
        scene.warnings()
    );
}

#[test]
fn reads_trimmed_curves() {
    let src = format!("{HEADER}{CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let trimmed: Vec<NurbsCurve> = scene
        .all_edges()
        .map(|e| e.curve())
        .filter(|c| matches!(c.kind(), CurveKind::Trimmed(_)))
        .filter_map(|c| c.to_nurbs())
        .collect();

    // Trimmed line → degree-1 segment from param 0 to 5 along +x.
    let seg = trimmed.iter().find(|n| n.degree == 1).expect("segment");
    assert!(approx(&cp_flat(seg), &[0., 0., 0., 5., 0., 0.]));
    assert!(approx(&seg.knots, &[0., 0., 1., 1.]));

    // 90° circle arc → one degree-2 segment (3 control points).
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let a90 = trimmed
        .iter()
        .find(|n| n.degree == 2 && n.control_points.len() == 3)
        .expect("90 arc");
    assert!(approx(&cp_flat(a90), &[1., 0., 0., 1., 1., 0., 0., 1., 0.]));
    assert!(approx(&a90.weights, &[1., w, 1.]));
    assert!(approx(&a90.knots, &[0., 0., 0., 1., 1., 1.]));

    // 270° arc → three segments (7 control points), from (1,0,0) to (0,-1,0).
    let a270 = trimmed
        .iter()
        .find(|n| n.degree == 2 && n.control_points.len() == 7)
        .expect("270 arc");
    assert!(approx(
        &a270.knots,
        &[0., 0., 0., 1., 1., 2., 2., 3., 3., 3.]
    ));
    assert!(approx(&a270.control_points[0], &[1., 0., 0.]));
    assert!(approx(&a270.control_points[6], &[0., -1., 0.]));

    assert!(
        scene.warnings().is_empty(),
        "unexpected warnings: {:?}",
        scene.warnings()
    );
}

#[test]
fn parameter_value_arc_in_radians() {
    let src = format!("{HEADER}{CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    // The 180° arc trimmed by PARAMETER_VALUE (0, π); CURVES has no unit context,
    // so the parameter is read as radians (factor 1.0). Two segments → 5 CP.
    let arc = scene
        .all_edges()
        .map(|e| e.curve())
        .filter(|c| matches!(c.kind(), CurveKind::Trimmed(_)))
        .filter_map(|c| c.to_nurbs())
        .find(|n| n.degree == 2 && n.control_points.len() == 5)
        .expect("180 arc from param trims");
    let w = std::f64::consts::FRAC_1_SQRT_2;
    assert!(approx(&arc.weights, &[1., w, 1., w, 1.]));
    assert!(approx(&arc.knots, &[0., 0., 0., 1., 1., 2., 2., 2.]));
    assert!(approx(&arc.control_points[0], &[1., 0., 0.]));
    assert!(approx(&arc.control_points[2], &[0., 1., 0.]));
    assert!(approx(&arc.control_points[4], &[-1., 0., 0.]));
}

// A degree plane-angle unit context + a circle arc trimmed by PARAMETER_VALUE
// (0, 90) — the parameter is degrees, converted to radians via the unit's factor.
const DEGREE_ARC: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=DIRECTION('',(0.,0.,1.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
#4=AXIS2_PLACEMENT_3D('',#1,#2,#3);\n\
#5=CIRCLE('',#4,1.0);\n\
#6=TRIMMED_CURVE('',#5,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(90.)),.T.,.PARAMETER.);\n\
#7=VERTEX_POINT('',#1);\n\
#8=EDGE_CURVE('',#7,#7,#6,.T.);\n\
#9=ORIENTED_EDGE('',*,*,#8,.T.);\n\
#10=EDGE_LOOP('',(#9));\n\
#11=FACE_OUTER_BOUND('',#10,.T.);\n\
#12=PLANE('',#4);\n\
#13=ADVANCED_FACE('',(#11),#12,.T.);\n\
#14=CLOSED_SHELL('',(#13));\n\
#15=MANIFOLD_SOLID_BREP('',#14);\n\
#20=( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );\n\
#21=PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE(0.017453292519943295),#20);\n\
#22=DIMENSIONAL_EXPONENTS(0.,0.,0.,0.,0.,0.,0.);\n\
#23=( CONVERSION_BASED_UNIT('DEGREE',#21) NAMED_UNIT(#22) PLANE_ANGLE_UNIT() );\n\
#24=( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n\
#25=( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT((#24,#23)) REPRESENTATION_CONTEXT('','') );\n\
#26=SHAPE_REPRESENTATION('',(),#25);\n";

#[test]
fn parameter_value_arc_in_degrees() {
    let src = format!("{HEADER}{DEGREE_ARC}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    // Param (0, 90) in degrees → a 90° arc once converted to radians.
    let arc = scene
        .all_edges()
        .map(|e| e.curve())
        .filter_map(|c| c.to_nurbs())
        .find(|n| n.degree == 2)
        .expect("arc from degree param trims");
    let w = std::f64::consts::FRAC_1_SQRT_2;
    assert_eq!(arc.control_points.len(), 3);
    assert!(approx(&arc.weights, &[1., w, 1.]));
    assert!(approx(
        &cp_flat(&arc),
        &[1., 0., 0., 1., 1., 0., 0., 1., 0.]
    ));

    assert!(
        scene.warnings().is_empty(),
        "unexpected warnings: {:?}",
        scene.warnings()
    );
}

#[test]
fn unsupported_curve_returns_none() {
    let src = format!("{HEADER}{CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let line = find(&scene, |c| matches!(c.kind(), CurveKind::Line(_)));
    assert!(line.to_nurbs().is_none(), "an unbounded line has no NURBS");
    assert!(
        scene.warnings().is_empty(),
        "unsupported kind is silent: {:?}",
        scene.warnings()
    );
}

/// A bare `B_SPLINE_CURVE` or `B_SPLINE_SURFACE` has no knots: no NURBS, and
/// a warning that says so.
#[test]
fn a_bare_bspline_has_no_knots_to_convert() {
    let curves = CURVES
        .replace(
            "#15=B_SPLINE_CURVE_WITH_KNOTS('',1,(#12,#13,#14),.UNSPECIFIED.,.F.,.F.,(2,1,2),(0.,1.,2.),.UNSPECIFIED.);",
            "#15=B_SPLINE_CURVE('',1,(#12,#13,#14),.UNSPECIFIED.,.F.,.F.);",
        )
        .replace(
            "#47=PLANE('',#5);",
            "#47=B_SPLINE_SURFACE('',1,1,((#12,#13),(#14,#1)),.UNSPECIFIED.,.F.,.F.,.F.);",
        );
    let src = format!("{HEADER}{curves}{FOOTER}");
    let (model, rep) = read(src.as_bytes()).expect("read");
    assert!(rep.dropped.is_empty(), "dropped: {:?}", rep.dropped);
    let scene = model.scene();
    let curve = find(&scene, |c| {
        c.key() == EntityKey::BSplineCurve(BSplineCurveId(0))
    });
    assert!(curve.to_nurbs().is_none());
    let surface = scene.all_faces().next().expect("the face").surface();
    assert!(surface.to_nurbs().is_none());
    let warnings = scene.warnings();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    for (w, kw) in warnings.iter().zip(["B_SPLINE_CURVE", "B_SPLINE_SURFACE"]) {
        assert_eq!(
            w.message,
            format!("{kw}.to_nurbs: a bare {kw} has no knots to convert")
        );
    }
}

// The uniform-knot family — subtypes that store no knots (a standard rule
// derives them) — plus a polyline, each anchored as an EDGE_CURVE. #90 is the
// form real files give a rational quasi-uniform complex instance (no WITH_KNOTS
// part; the QUASI_UNIFORM_CURVE marker implies the knots).
const UNIFORM_FAMILY: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,2.,0.));\n\
#3=CARTESIAN_POINT('',(2.,2.,0.));\n\
#4=CARTESIAN_POINT('',(3.,0.,0.));\n\
#5=CARTESIAN_POINT('',(4.,1.,0.));\n\
#10=QUASI_UNIFORM_CURVE('',2,(#1,#2,#3,#4),.UNSPECIFIED.,.F.,.F.);\n\
#11=UNIFORM_CURVE('',2,(#1,#2,#3,#4),.UNSPECIFIED.,.F.,.F.);\n\
#12=BEZIER_CURVE('',2,(#1,#2,#3,#4,#5),.UNSPECIFIED.,.F.,.F.);\n\
#13=BEZIER_CURVE('',2,(#1,#2,#3,#4),.UNSPECIFIED.,.F.,.F.);\n\
#14=POLYLINE('',(#1,#2,#3));\n\
#90=(BOUNDED_CURVE()B_SPLINE_CURVE(3,(#1,#2,#3,#4),.UNSPECIFIED.,.F.,.U.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()QUASI_UNIFORM_CURVE()RATIONAL_B_SPLINE_CURVE((1.,0.9,1.1,1.))REPRESENTATION_ITEM(''));\n\
#20=VERTEX_POINT('',#1);\n\
#21=VERTEX_POINT('',#4);\n\
#30=EDGE_CURVE('',#20,#21,#10,.T.);\n\
#31=EDGE_CURVE('',#20,#21,#11,.T.);\n\
#32=EDGE_CURVE('',#20,#21,#12,.T.);\n\
#33=EDGE_CURVE('',#20,#21,#13,.T.);\n\
#34=EDGE_CURVE('',#20,#21,#14,.T.);\n\
#35=EDGE_CURVE('',#20,#21,#90,.T.);\n\
#40=ORIENTED_EDGE('',*,*,#30,.T.);\n\
#41=ORIENTED_EDGE('',*,*,#31,.T.);\n\
#42=ORIENTED_EDGE('',*,*,#32,.T.);\n\
#43=ORIENTED_EDGE('',*,*,#33,.T.);\n\
#44=ORIENTED_EDGE('',*,*,#34,.T.);\n\
#45=ORIENTED_EDGE('',*,*,#35,.T.);\n\
#46=EDGE_LOOP('',(#40,#41,#42,#43,#44,#45));\n\
#47=FACE_OUTER_BOUND('',#46,.T.);\n\
#50=DIRECTION('',(0.,0.,1.));\n\
#51=DIRECTION('',(1.,0.,0.));\n\
#52=AXIS2_PLACEMENT_3D('',#1,#50,#51);\n\
#53=PLANE('',#52);\n\
#54=ADVANCED_FACE('',(#47),#53,.T.);\n\
#55=CLOSED_SHELL('',(#54));\n\
#56=MANIFOLD_SOLID_BREP('',#55);\n";

#[test]
fn uniform_family_curves_derive_their_knots() {
    let src = format!("{HEADER}{UNIFORM_FAMILY}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let quasi = find(&scene, |c| matches!(c.kind(), CurveKind::QuasiUniform(_)));
    let n = quasi.to_nurbs().expect("quasi-uniform → nurbs");
    assert_eq!(n.degree, 2);
    assert!(approx(&n.knots, &[0., 0., 0., 1., 2., 2., 2.])); // clamped
    assert!(approx(&n.control_points[0], &[0., 0., 0.]));
    assert!(approx(&n.weights, &[1.; 4]));

    let uniform = find(&scene, |c| matches!(c.kind(), CurveKind::Uniform(_)));
    let n = uniform.to_nurbs().expect("uniform → nurbs");
    assert!(approx(&n.knots, &[0., 1., 2., 3., 4., 5., 6.])); // unclamped

    // Two Bézier curves: 5 CPs (two exact segments) converts, 4 CPs violates
    // n = k·degree + 1 and is refused with a warning.
    let beziers: Vec<Option<NurbsCurve>> = scene
        .all_edges()
        .map(|e| e.curve())
        .filter(|c| matches!(c.kind(), CurveKind::Bezier(_)))
        .map(|c| c.to_nurbs())
        .collect();
    assert_eq!(beziers.len(), 2);
    let converted: Vec<&NurbsCurve> = beziers.iter().flatten().collect();
    assert_eq!(converted.len(), 1);
    assert!(approx(
        &converted[0].knots,
        &[0., 0., 0., 1., 1., 2., 2., 2.]
    ));
    assert_eq!(converted[0].control_points.len(), 5);
    assert_eq!(scene.warnings().len(), 1, "one bezier violation warning");
    assert!(scene.warnings()[0].message.contains("knot family"));
}

#[test]
fn polyline_becomes_degree_one_bspline() {
    let src = format!("{HEADER}{UNIFORM_FAMILY}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let poly = find(
        &scene,
        |c| matches!(c.kind(), CurveKind::Polyline(p) if p.points.len() == 3),
    );
    let n = poly.to_nurbs().expect("polyline → nurbs");
    assert_eq!(n.degree, 1);
    assert!(approx(&n.knots, &[0., 0., 1., 2., 2.]));
    assert!(approx(&cp_flat(&n), &[0., 0., 0., 1., 2., 0., 2., 2., 0.]));
    assert!(approx(&n.weights, &[1.; 3]));
    assert!(
        scene.warnings().is_empty(),
        "warnings: {:?}",
        scene.warnings()
    );
}

#[test]
fn complex_quasi_uniform_marker_implies_knots() {
    let src = format!("{HEADER}{UNIFORM_FAMILY}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    // The form real files use: rational + QUASI_UNIFORM_CURVE marker, no WITH_KNOTS.
    let complex = find(&scene, |c| matches!(c.kind(), CurveKind::Other("COMPLEX")));
    let n = complex.to_nurbs().expect("complex quasi-uniform → nurbs");
    assert_eq!(n.degree, 3);
    // degree 3 with 4 CPs → a single clamped span.
    assert!(approx(&n.knots, &[0., 0., 0., 0., 1., 1., 1., 1.]));
    assert!(approx(&n.weights, &[1., 0.9, 1.1, 1.]));
    assert!(
        scene.warnings().is_empty(),
        "warnings: {:?}",
        scene.warnings()
    );
}

// Trimmed curves over B-spline bases. #110 is the full unit circle written as
// a complex rational B-spline (the 9-control-point form); trimming it between
// two CARTESIAN_POINTs must reproduce the analytic 90° arc — one oracle for
// the whole path (complex basis + rational point inversion + knot insertion).
const TRIMMED_BSPLINE: &str = "\
#1=CARTESIAN_POINT('',(1.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,1.,0.));\n\
#3=CARTESIAN_POINT('',(0.,1.,0.));\n\
#4=CARTESIAN_POINT('',(-1.,1.,0.));\n\
#5=CARTESIAN_POINT('',(-1.,0.,0.));\n\
#6=CARTESIAN_POINT('',(-1.,-1.,0.));\n\
#7=CARTESIAN_POINT('',(0.,-1.,0.));\n\
#8=CARTESIAN_POINT('',(1.,-1.,0.));\n\
#110=(BOUNDED_CURVE()B_SPLINE_CURVE(2,(#1,#2,#3,#4,#5,#6,#7,#8,#1),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,2,2,2,3),(0.,1.,2.,3.,4.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,0.70710678118654757,1.,0.70710678118654757,1.,0.70710678118654757,1.,0.70710678118654757,1.))REPRESENTATION_ITEM(''));\n\
#111=TRIMMED_CURVE('',#110,(#1),(#3),.T.,.CARTESIAN.);\n\
#120=CARTESIAN_POINT('',(0.,0.,0.));\n\
#121=CARTESIAN_POINT('',(1.,1.,0.));\n\
#122=CARTESIAN_POINT('',(2.,0.,0.));\n\
#123=B_SPLINE_CURVE_WITH_KNOTS('',1,(#120,#121,#122),.UNSPECIFIED.,.F.,.F.,(2,1,2),(0.,1.,2.),.UNSPECIFIED.);\n\
#124=CARTESIAN_POINT('',(0.5,0.5,0.));\n\
#125=CARTESIAN_POINT('',(1.5,0.5,0.));\n\
#126=TRIMMED_CURVE('',#123,(#124),(#125),.T.,.CARTESIAN.);\n\
#127=TRIMMED_CURVE('',#123,(#125),(#124),.F.,.CARTESIAN.);\n\
#128=TRIMMED_CURVE('',#123,(PARAMETER_VALUE(0.5)),(PARAMETER_VALUE(1.5)),.T.,.PARAMETER.);\n\
#20=VERTEX_POINT('',#1);\n\
#21=VERTEX_POINT('',#3);\n\
#30=EDGE_CURVE('',#20,#21,#111,.T.);\n\
#31=EDGE_CURVE('',#20,#21,#126,.T.);\n\
#32=EDGE_CURVE('',#20,#21,#127,.T.);\n\
#33=EDGE_CURVE('',#20,#21,#128,.T.);\n\
#40=ORIENTED_EDGE('',*,*,#30,.T.);\n\
#41=ORIENTED_EDGE('',*,*,#31,.T.);\n\
#42=ORIENTED_EDGE('',*,*,#32,.T.);\n\
#43=ORIENTED_EDGE('',*,*,#33,.T.);\n\
#44=EDGE_LOOP('',(#40,#41,#42,#43));\n\
#45=FACE_OUTER_BOUND('',#44,.T.);\n\
#50=DIRECTION('',(0.,0.,1.));\n\
#51=DIRECTION('',(1.,0.,0.));\n\
#52=AXIS2_PLACEMENT_3D('',#120,#50,#51);\n\
#53=PLANE('',#52);\n\
#54=ADVANCED_FACE('',(#45),#53,.T.);\n\
#55=CLOSED_SHELL('',(#54));\n\
#56=MANIFOLD_SOLID_BREP('',#55);\n";

#[test]
fn trimmed_bspline_bases_extract_exact_segments() {
    let src = format!("{HEADER}{TRIMMED_BSPLINE}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let trimmed: Vec<NurbsCurve> = scene
        .all_edges()
        .map(|e| e.curve())
        .filter(|c| matches!(c.kind(), CurveKind::Trimmed(_)))
        .filter_map(|c| c.to_nurbs())
        .collect();
    assert_eq!(trimmed.len(), 4);

    // Oracle: the complex rational circle trimmed (1,0,0) → (0,1,0) must
    // reproduce the analytic 90° arc (rational inversion + knot insertion).
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let arc = trimmed.iter().find(|n| n.degree == 2).expect("the arc");
    assert_eq!(arc.control_points.len(), 3);
    assert!(approx(&cp_flat(arc), &[1., 0., 0., 1., 1., 0., 0., 1., 0.]));
    assert!(approx(&arc.weights, &[1., w, 1.]));
    assert!(approx(&arc.knots, &[0., 0., 0., 1., 1., 1.]));

    // The degree-1 basis cut mid-span on both sides: CARTESIAN trims and
    // PARAMETER trims give the same segment; the .F. one is reversed.
    let segs: Vec<&NurbsCurve> = trimmed.iter().filter(|n| n.degree == 1).collect();
    assert_eq!(segs.len(), 3);
    let forward: Vec<_> = segs
        .iter()
        .filter(|n| approx(&n.control_points[0], &[0.5, 0.5, 0.]))
        .collect();
    assert_eq!(forward.len(), 2, "cartesian + parameter trims agree");
    assert!(approx(
        &cp_flat(forward[0]),
        &[0.5, 0.5, 0., 1., 1., 0., 1.5, 0.5, 0.]
    ));
    assert!(approx(&forward[0].knots, &[0.5, 0.5, 1., 1.5, 1.5]));
    let reversed = segs
        .iter()
        .find(|n| approx(&n.control_points[0], &[1.5, 0.5, 0.]))
        .expect("the .F. trim runs from trim_1 backwards");
    assert!(approx(
        &cp_flat(reversed),
        &[1.5, 0.5, 0., 1., 1., 0., 0.5, 0.5, 0.]
    ));
    assert!(approx(&reversed.knots, &[0.5, 0.5, 1., 1.5, 1.5]));

    assert!(
        scene.warnings().is_empty(),
        "unexpected warnings: {:?}",
        scene.warnings()
    );
}

// A trimmed B-spline with empty trim lists (a nonstandard form seen in
// real files) — no usable trim, so the conversion refuses with a warning.
const TRIMMED_EMPTY: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,1.,0.));\n\
#3=CARTESIAN_POINT('',(2.,0.,0.));\n\
#4=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.,(2,1,2),(0.,1.,2.),.UNSPECIFIED.);\n\
#5=TRIMMED_CURVE('',#4,(),(),.T.,.UNSPECIFIED.);\n\
#20=VERTEX_POINT('',#1);\n\
#21=VERTEX_POINT('',#3);\n\
#30=EDGE_CURVE('',#20,#21,#5,.T.);\n\
#40=ORIENTED_EDGE('',*,*,#30,.T.);\n\
#44=EDGE_LOOP('',(#40));\n\
#45=FACE_OUTER_BOUND('',#44,.T.);\n\
#50=DIRECTION('',(0.,0.,1.));\n\
#51=DIRECTION('',(1.,0.,0.));\n\
#52=AXIS2_PLACEMENT_3D('',#1,#50,#51);\n\
#53=PLANE('',#52);\n\
#54=ADVANCED_FACE('',(#45),#53,.T.);\n\
#55=CLOSED_SHELL('',(#54));\n\
#56=MANIFOLD_SOLID_BREP('',#55);\n";

#[test]
fn trimmed_bspline_with_empty_trims_warns() {
    let src = format!("{HEADER}{TRIMMED_EMPTY}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let trimmed = find(&scene, |c| matches!(c.kind(), CurveKind::Trimmed(_)));
    assert!(trimmed.to_nurbs().is_none());
    assert_eq!(scene.warnings().len(), 1);
    assert!(scene.warnings()[0].message.contains("no usable trim"));
}

// Composite curves: a line chain, a mixed arc+line chain (degree elevation),
// a reversed segment, and a disjoint (non-joining) chain. The last segment's
// .DISCONTINUOUS. transition just marks the curve open.
const COMPOSITES: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=DIRECTION('',(1.,0.,0.));\n\
#3=DIRECTION('',(0.,1.,0.));\n\
#4=DIRECTION('',(0.,0.,1.));\n\
#5=VECTOR('',#2,1.0);\n\
#6=VECTOR('',#3,1.0);\n\
#7=VECTOR('',#4,1.0);\n\
#10=LINE('',#1,#5);\n\
#11=CARTESIAN_POINT('',(1.,0.,0.));\n\
#12=LINE('',#11,#6);\n\
#13=TRIMMED_CURVE('',#10,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(1.)),.T.,.PARAMETER.);\n\
#14=TRIMMED_CURVE('',#12,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(1.)),.T.,.PARAMETER.);\n\
#15=COMPOSITE_CURVE_SEGMENT(.CONTINUOUS.,.T.,#13);\n\
#16=COMPOSITE_CURVE_SEGMENT(.DISCONTINUOUS.,.T.,#14);\n\
#17=COMPOSITE_CURVE('',(#15,#16),.F.);\n\
#20=AXIS2_PLACEMENT_3D('',#1,#4,#2);\n\
#21=CIRCLE('',#20,1.0);\n\
#22=CARTESIAN_POINT('',(0.,1.,0.));\n\
#23=TRIMMED_CURVE('',#21,(#11),(#22),.T.,.CARTESIAN.);\n\
#24=LINE('',#22,#7);\n\
#25=TRIMMED_CURVE('',#24,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(2.)),.T.,.PARAMETER.);\n\
#26=COMPOSITE_CURVE_SEGMENT(.CONTINUOUS.,.T.,#23);\n\
#27=COMPOSITE_CURVE_SEGMENT(.DISCONTINUOUS.,.T.,#25);\n\
#28=COMPOSITE_CURVE('',(#26,#27),.F.);\n\
#30=CARTESIAN_POINT('',(1.,1.,0.));\n\
#31=LINE('',#30,#6);\n\
#32=TRIMMED_CURVE('',#31,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(-1.)),.F.,.PARAMETER.);\n\
#33=COMPOSITE_CURVE_SEGMENT(.CONTINUOUS.,.T.,#13);\n\
#34=COMPOSITE_CURVE_SEGMENT(.DISCONTINUOUS.,.F.,#32);\n\
#35=COMPOSITE_CURVE('',(#33,#34),.F.);\n\
#40=CARTESIAN_POINT('',(5.,5.,5.));\n\
#41=LINE('',#40,#5);\n\
#42=TRIMMED_CURVE('',#41,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(1.)),.T.,.PARAMETER.);\n\
#43=COMPOSITE_CURVE_SEGMENT(.CONTINUOUS.,.T.,#13);\n\
#44=COMPOSITE_CURVE_SEGMENT(.DISCONTINUOUS.,.T.,#42);\n\
#45=COMPOSITE_CURVE('',(#43,#44),.F.);\n\
#50=VERTEX_POINT('',#1);\n\
#51=VERTEX_POINT('',#30);\n\
#60=EDGE_CURVE('',#50,#51,#17,.T.);\n\
#61=EDGE_CURVE('',#50,#51,#28,.T.);\n\
#62=EDGE_CURVE('',#50,#51,#35,.T.);\n\
#63=EDGE_CURVE('',#50,#51,#45,.T.);\n\
#70=ORIENTED_EDGE('',*,*,#60,.T.);\n\
#71=ORIENTED_EDGE('',*,*,#61,.T.);\n\
#72=ORIENTED_EDGE('',*,*,#62,.T.);\n\
#73=ORIENTED_EDGE('',*,*,#63,.T.);\n\
#74=EDGE_LOOP('',(#70,#71,#72,#73));\n\
#75=FACE_OUTER_BOUND('',#74,.T.);\n\
#76=PLANE('',#20);\n\
#77=ADVANCED_FACE('',(#75),#76,.T.);\n\
#78=CLOSED_SHELL('',(#77));\n\
#79=MANIFOLD_SOLID_BREP('',#78);\n";

#[test]
fn composite_curves_join_into_one_nurbs() {
    let src = format!("{HEADER}{COMPOSITES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let composites: Vec<Option<NurbsCurve>> = scene
        .all_edges()
        .map(|e| e.curve())
        .filter(|c| matches!(c.kind(), CurveKind::Composite(_)))
        .map(|c| c.to_nurbs())
        .collect();
    assert_eq!(composites.len(), 4);
    let joined: Vec<&NurbsCurve> = composites.iter().flatten().collect();
    assert_eq!(joined.len(), 3, "the disjoint chain refuses");
    assert_eq!(scene.warnings().len(), 1);
    assert!(scene.warnings()[0].message.contains("do not join"));

    // Two line chains (one with a reversed .F. segment) meet at (1,0,0) and
    // end at (1,1,0): degree 1, knots over two unit intervals.
    let chains: Vec<&&NurbsCurve> = joined.iter().filter(|n| n.degree == 1).collect();
    assert_eq!(chains.len(), 2);
    for chain in chains {
        assert!(approx(
            &cp_flat(chain),
            &[0., 0., 0., 1., 0., 0., 1., 1., 0.]
        ));
        assert!(approx(&chain.knots, &[0., 0., 1., 2., 2.]));
        assert!(approx(&chain.weights, &[1., 1., 1.]));
    }

    // The mixed chain: a 90° arc then a line, elevated to degree 2. The line
    // gains its midpoint as a control point; the arc weights survive.
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let mixed = joined.iter().find(|n| n.degree == 2).expect("mixed chain");
    assert_eq!(mixed.control_points.len(), 5);
    assert!(approx(
        &cp_flat(mixed),
        &[
            1., 0., 0., // arc start
            1., 1., 0., // arc corner
            0., 1., 0., // junction
            0., 1., 1., // elevated line midpoint
            0., 1., 2., // line end
        ]
    ));
    assert!(approx(&mixed.weights, &[1., w, 1., 1., 1.]));
    assert!(approx(&mixed.knots, &[0., 0., 0., 1., 1., 2., 2., 2.]));
}

// Surface-curve containers (a 3D curve paired with its on-surface pcurve
// representations): to_nurbs() delegates to the 3D curve. A bare-LINE
// curve_3d stays unbounded → None, without a warning.
const SURFACE_CURVES: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=DIRECTION('',(0.,0.,1.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
#4=AXIS2_PLACEMENT_3D('',#1,#2,#3);\n\
#5=PLANE('',#4);\n\
#6=CIRCLE('',#4,1.0);\n\
#7=VECTOR('',#3,1.0);\n\
#8=LINE('',#1,#7);\n\
#9=TRIMMED_CURVE('',#8,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(5.)),.T.,.PARAMETER.);\n\
#10=CARTESIAN_POINT('',(0.,1.,0.));\n\
#11=CARTESIAN_POINT('',(1.,1.,0.));\n\
#12=B_SPLINE_CURVE_WITH_KNOTS('',1,(#10,#11),.UNSPECIFIED.,.F.,.F.,(2,2),(0.,1.),.UNSPECIFIED.);\n\
#20=SURFACE_CURVE('',#6,(#5),.CURVE_3D.);\n\
#21=SEAM_CURVE('',#9,(#5),.CURVE_3D.);\n\
#22=INTERSECTION_CURVE('',#12,(#5),.CURVE_3D.);\n\
#23=SURFACE_CURVE('',#8,(#5),.CURVE_3D.);\n\
#30=VERTEX_POINT('',#1);\n\
#31=VERTEX_POINT('',#10);\n\
#40=EDGE_CURVE('',#30,#31,#20,.T.);\n\
#41=EDGE_CURVE('',#30,#31,#21,.T.);\n\
#42=EDGE_CURVE('',#30,#31,#22,.T.);\n\
#43=EDGE_CURVE('',#30,#31,#23,.T.);\n\
#50=ORIENTED_EDGE('',*,*,#40,.T.);\n\
#51=ORIENTED_EDGE('',*,*,#41,.T.);\n\
#52=ORIENTED_EDGE('',*,*,#42,.T.);\n\
#53=ORIENTED_EDGE('',*,*,#43,.T.);\n\
#54=EDGE_LOOP('',(#50,#51,#52,#53));\n\
#55=FACE_OUTER_BOUND('',#54,.T.);\n\
#56=ADVANCED_FACE('',(#55),#5,.T.);\n\
#57=CLOSED_SHELL('',(#56));\n\
#58=MANIFOLD_SOLID_BREP('',#57);\n";

#[test]
fn surface_curves_delegate_to_their_3d_curve() {
    let src = format!("{HEADER}{SURFACE_CURVES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    // SURFACE_CURVE over a full circle → the whole rational circle.
    let sc = find(&scene, |c| matches!(c.kind(), CurveKind::SurfaceCurve(_)));
    let n = sc.to_nurbs().expect("surface curve → nurbs");
    assert_eq!(n.degree, 2);
    assert_eq!(n.control_points.len(), 9);
    let w = std::f64::consts::FRAC_1_SQRT_2;
    assert!((n.weights[1] - w).abs() < 1e-9);

    // SEAM_CURVE over a trimmed line → a degree-1 segment.
    let seam = find(&scene, |c| matches!(c.kind(), CurveKind::SeamCurve(_)));
    let n = seam.to_nurbs().expect("seam curve → nurbs");
    assert_eq!(n.degree, 1);
    assert!(approx(&cp_flat(&n), &[0., 0., 0., 5., 0., 0.]));

    // INTERSECTION_CURVE over a B-spline → the passthrough.
    let ic = find(&scene, |c| {
        matches!(c.kind(), CurveKind::IntersectionCurve(_))
    });
    let n = ic.to_nurbs().expect("intersection curve → nurbs");
    assert!(approx(&cp_flat(&n), &[0., 1., 0., 1., 1., 0.]));

    // A bare-LINE curve_3d is unbounded: None, silently.
    let line_wrapped: Vec<Option<NurbsCurve>> = scene
        .all_edges()
        .map(|e| e.curve())
        .filter(|c| matches!(c.kind(), CurveKind::SurfaceCurve(_)))
        .map(|c| c.to_nurbs())
        .collect();
    assert_eq!(line_wrapped.len(), 2);
    assert_eq!(line_wrapped.iter().flatten().count(), 1);

    assert!(
        scene.warnings().is_empty(),
        "warnings: {:?}",
        scene.warnings()
    );
}

// Edge-level conversion: the geometry bounded between the edge's two vertex
// points, in the edge's direction. #40 line edge, #41/#42 the two arcs of one
// circle (same_sense picks which), #43 a closed edge (whole circle), #44 a
// SURFACE_CURVE-wrapped line, #45 a partial edge over a B-spline.
const EDGES: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=DIRECTION('',(0.,0.,1.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
#4=AXIS2_PLACEMENT_3D('',#1,#2,#3);\n\
#5=PLANE('',#4);\n\
#6=VECTOR('',#3,1.0);\n\
#7=LINE('',#1,#6);\n\
#8=CIRCLE('',#4,1.0);\n\
#9=CARTESIAN_POINT('',(3.,4.,0.));\n\
#10=CARTESIAN_POINT('',(1.,0.,0.));\n\
#11=CARTESIAN_POINT('',(0.,1.,0.));\n\
#12=SURFACE_CURVE('',#7,(#5),.CURVE_3D.);\n\
#13=CARTESIAN_POINT('',(0.,0.,0.));\n\
#14=CARTESIAN_POINT('',(1.,1.,0.));\n\
#15=CARTESIAN_POINT('',(2.,0.,0.));\n\
#16=B_SPLINE_CURVE_WITH_KNOTS('',1,(#13,#14,#15),.UNSPECIFIED.,.F.,.F.,(2,1,2),(0.,1.,2.),.UNSPECIFIED.);\n\
#17=CARTESIAN_POINT('',(0.5,0.5,0.));\n\
#18=CARTESIAN_POINT('',(1.5,0.5,0.));\n\
#20=VERTEX_POINT('',#1);\n\
#21=VERTEX_POINT('',#9);\n\
#22=VERTEX_POINT('',#10);\n\
#23=VERTEX_POINT('',#11);\n\
#24=VERTEX_POINT('',#17);\n\
#25=VERTEX_POINT('',#18);\n\
#40=EDGE_CURVE('',#20,#21,#7,.T.);\n\
#41=EDGE_CURVE('',#22,#23,#8,.T.);\n\
#42=EDGE_CURVE('',#22,#23,#8,.F.);\n\
#43=EDGE_CURVE('',#22,#22,#8,.T.);\n\
#44=EDGE_CURVE('',#20,#21,#12,.T.);\n\
#45=EDGE_CURVE('',#24,#25,#16,.T.);\n\
#50=ORIENTED_EDGE('',*,*,#40,.T.);\n\
#51=ORIENTED_EDGE('',*,*,#41,.T.);\n\
#52=ORIENTED_EDGE('',*,*,#42,.T.);\n\
#53=ORIENTED_EDGE('',*,*,#43,.T.);\n\
#54=ORIENTED_EDGE('',*,*,#44,.T.);\n\
#55=ORIENTED_EDGE('',*,*,#45,.T.);\n\
#56=EDGE_LOOP('',(#50,#51,#52,#53,#54,#55));\n\
#57=FACE_OUTER_BOUND('',#56,.T.);\n\
#58=ADVANCED_FACE('',(#57),#5,.T.);\n\
#59=CLOSED_SHELL('',(#58));\n\
#60=MANIFOLD_SOLID_BREP('',#59);\n";

/// A circle on a 2D placement has no 3D frame; converting it says why.
#[test]
fn a_circle_on_a_2d_placement_is_reported() {
    let edges = EDGES.replace("#8=CIRCLE('',#4,1.0);", "#8=CIRCLE('',#92,1.0);")
        + "#92=AXIS2_PLACEMENT_2D('',#93,$);\n#93=CARTESIAN_POINT('',(0.,0.));\n";
    let src = format!("{HEADER}{edges}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let circle = find(&scene, |c| matches!(c.kind(), CurveKind::Circle(_)));
    assert!(circle.to_nurbs().is_none());
    assert!(
        scene
            .warnings()
            .iter()
            .any(|w| w.entity == Some(circle.key()) && w.message.contains("AXIS2_PLACEMENT_2D")),
        "{:?}",
        scene.warnings()
    );
}

/// A placement whose axis is X and whose reference direction is omitted takes
/// STEP's default for that case, Y, so a circle on it still converts.
#[test]
fn an_x_axis_placement_without_a_reference_direction_takes_y() {
    let edges = EDGES.replace("#8=CIRCLE('',#4,1.0);", "#8=CIRCLE('',#90,1.0);")
        + "#90=AXIS2_PLACEMENT_3D('',#1,#91,$);\n#91=DIRECTION('',(2.,0.,0.));\n";
    let src = format!("{HEADER}{edges}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let circle = find(&scene, |c| matches!(c.kind(), CurveKind::Circle(_)));
    let nurbs = circle.to_nurbs().expect("the circle converts");
    assert!(approx(&nurbs.control_points[0], &[0., 1., 0.]));
    assert!(scene.warnings().is_empty(), "{:?}", scene.warnings());
}

/// An axis off X by floating-point noise alone, as NIST's test files write
/// it, still takes STEP's `[1, 0, 0]` as the reference direction; projected
/// from the values as written it keeps the noise's direction, so the frame
/// comes out (from an axis of any length) instead of degenerating.
#[test]
fn a_noisy_x_axis_projects_the_default_reference_direction() {
    for (axis, x) in [
        ("(-1.,-6.12323399574E-17,-0.)", [0., -1., 0.]),
        ("(-1.,6.12323399574E-17,0.)", [0., 1., 0.]),
        ("(1.,-0.,3.99680288865E-16)", [0., 0., -1.]),
        ("(-49.,-3.E-15,0.)", [0., -1., 0.]),
    ] {
        let edges = EDGES.replace("#8=CIRCLE('',#4,1.0);", "#8=CIRCLE('',#90,1.0);")
            + &format!("#90=AXIS2_PLACEMENT_3D('',#1,#91,$);\n#91=DIRECTION('',{axis});\n");
        let src = format!("{HEADER}{edges}{FOOTER}");
        let (model, _rep) = read(src.as_bytes()).expect("read");
        let scene = model.scene();
        let circle = find(&scene, |c| matches!(c.kind(), CurveKind::Circle(_)));
        let nurbs = circle.to_nurbs().expect("the circle converts");
        assert!(approx(&nurbs.control_points[0], &x), "{axis}");
        assert!(
            scene.warnings().is_empty(),
            "{axis}: {:?}",
            scene.warnings()
        );
    }
}

/// A very long axis does not overflow the frame: the circle's quarter point
/// lies on its y axis, not at its centre.
#[test]
fn a_long_axis_keeps_its_frame() {
    let edges = EDGES.replace("#8=CIRCLE('',#4,1.0);", "#8=CIRCLE('',#90,1.0);")
        + "#90=AXIS2_PLACEMENT_3D('',#1,#91,$);\n#91=DIRECTION('',(0.,0.,1.E200));\n";
    let src = format!("{HEADER}{edges}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let circle = find(&scene, |c| matches!(c.kind(), CurveKind::Circle(_)));
    let nurbs = circle.to_nurbs().expect("the circle converts");
    assert!(approx(&nurbs.control_points[0], &[1., 0., 0.]));
    assert!(approx(&nurbs.control_points[2], &[0., 1., 0.]));
}

/// A reference direction written the same as the axis is parallel to it: the
/// placement is degenerate, and the conversion says so.
#[test]
fn a_reference_direction_along_the_axis_is_degenerate() {
    let edges = EDGES.replace("#8=CIRCLE('',#4,1.0);", "#8=CIRCLE('',#90,1.0);")
        + "#90=AXIS2_PLACEMENT_3D('',#1,#91,#91);\n#91=DIRECTION('',(0.6,0.8,0.));\n";
    let src = format!("{HEADER}{edges}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let circle = find(&scene, |c| matches!(c.kind(), CurveKind::Circle(_)));
    assert!(circle.to_nurbs().is_none());
    let warnings = scene.warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0]
            .message
            .contains("AXIS2_PLACEMENT_3D is degenerate")
    );
}

/// A closed edge against its curve's direction (`same_sense` false) gives the
/// whole circle the other way round, still from the curve's origin.
#[test]
fn a_closed_edge_against_its_curve_runs_backwards() {
    for (sense, second) in [(".T.", [1., 1., 0.]), (".F.", [1., -1., 0.])] {
        let edges = EDGES.replace(
            "#43=EDGE_CURVE('',#22,#22,#8,.T.);",
            &format!("#43=EDGE_CURVE('',#22,#22,#8,{sense});"),
        );
        let src = format!("{HEADER}{edges}{FOOTER}");
        let (model, _rep) = read(src.as_bytes()).expect("read");
        let scene = model.scene();
        let full = scene
            .all_edges()
            .filter_map(|e| e.to_nurbs())
            .find(|n| n.degree == 2 && n.control_points.len() == 9)
            .expect("full circle");
        assert!(approx(&full.control_points[0], &[1., 0., 0.]), "{sense}");
        assert!(approx(&full.control_points[8], &[1., 0., 0.]), "{sense}");
        assert!(approx(&full.control_points[1], &second), "{sense}");
    }
}

#[test]
fn edges_convert_to_bounded_nurbs() {
    let src = format!("{HEADER}{EDGES}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let results: Vec<NurbsCurve> = scene.all_edges().filter_map(|e| e.to_nurbs()).collect();
    assert_eq!(results.len(), 6, "all six edges convert");

    // The bare-LINE edge (whole-curve semantics would refuse it) becomes the
    // segment between its vertices; the wrapped one likewise.
    let segments: Vec<&NurbsCurve> = results
        .iter()
        .filter(|n| n.degree == 1 && n.control_points.len() == 2)
        .collect();
    assert_eq!(segments.len(), 2, "bare line + surface-curve line");
    for seg in segments {
        assert!(approx(&cp_flat(seg), &[0., 0., 0., 3., 4., 0.]));
    }

    let w = std::f64::consts::FRAC_1_SQRT_2;
    // same_sense=.T.: the 90° arc (1,0,0) → (0,1,0).
    let a90 = results
        .iter()
        .find(|n| n.degree == 2 && n.control_points.len() == 3)
        .expect("90 arc");
    assert!(approx(&cp_flat(a90), &[1., 0., 0., 1., 1., 0., 0., 1., 0.]));
    assert!((a90.weights[1] - w).abs() < 1e-9);
    // same_sense=.F.: the other way round — 270°, still start → end.
    let a270 = results
        .iter()
        .find(|n| n.degree == 2 && n.control_points.len() == 7)
        .expect("270 arc");
    assert!(approx(&a270.control_points[0], &[1., 0., 0.]));
    assert!(approx(&a270.control_points[6], &[0., 1., 0.]));
    assert!(approx(&a270.control_points[2], &[0., -1., 0.]));
    // The closed edge: the whole circle.
    let full = results
        .iter()
        .find(|n| n.degree == 2 && n.control_points.len() == 9)
        .expect("full circle");
    assert!(approx(&full.control_points[0], &[1., 0., 0.]));
    // The partial B-spline edge: the interior span between the two vertices.
    let partial = results
        .iter()
        .find(|n| n.degree == 1 && n.control_points.len() == 3)
        .expect("partial bspline");
    assert!(approx(
        &cp_flat(partial),
        &[0.5, 0.5, 0., 1., 1., 0., 1.5, 0.5, 0.]
    ));
    assert!(approx(&partial.knots, &[0.5, 0.5, 1., 1.5, 1.5]));

    assert!(
        scene.warnings().is_empty(),
        "warnings: {:?}",
        scene.warnings()
    );
}

// One edge over the curve `#9` that `defs` defines, anchored in a solid.
fn one_edge(defs: &str) -> String {
    format!(
        "{HEADER}{defs}\
#90=CARTESIAN_POINT('',(0.,0.,0.));\n\
#91=CARTESIAN_POINT('',(1.,0.,0.));\n\
#92=VERTEX_POINT('',#90);\n\
#93=VERTEX_POINT('',#91);\n\
#94=EDGE_CURVE('',#92,#93,#9,.T.);\n\
#95=ORIENTED_EDGE('',*,*,#94,.T.);\n\
#96=EDGE_LOOP('',(#95));\n\
#97=FACE_OUTER_BOUND('',#96,.T.);\n\
#98=DIRECTION('',(0.,0.,1.));\n\
#99=DIRECTION('',(1.,0.,0.));\n\
#100=AXIS2_PLACEMENT_3D('',#90,#98,#99);\n\
#101=PLANE('',#100);\n\
#102=ADVANCED_FACE('',(#97),#101,.T.);\n\
#103=CLOSED_SHELL('',(#102));\n\
#104=MANIFOLD_SOLID_BREP('',#103);\n{FOOTER}"
    )
}

// Neither the edge nor its curve converts, and the scene says why.
fn refused(defs: &str, why: &str) {
    let src = one_edge(defs);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let edge = scene.all_edges().next().expect("the edge");
    assert!(edge.to_nurbs().is_none());
    assert!(edge.curve().to_nurbs().is_none());
    let warnings = scene.warnings();
    assert!(
        warnings.iter().any(|w| w.message.contains(why)),
        "warnings: {warnings:?}"
    );
}

const THREE_POINTS: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,1.,0.));\n\
#3=CARTESIAN_POINT('',(2.,0.,0.));\n";

#[test]
fn bspline_of_degree_zero_is_refused() {
    refused(
        &format!(
            "{THREE_POINTS}#9=B_SPLINE_CURVE_WITH_KNOTS('',0,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.,(1,1,2),(0.,1.,2.),.UNSPECIFIED.);\n"
        ),
        "degree out of range",
    );
}

#[test]
fn bspline_without_control_points_is_refused() {
    refused(
        "#9=B_SPLINE_CURVE_WITH_KNOTS('',1,(),.UNSPECIFIED.,.F.,.F.,(1,1),(0.,1.),.UNSPECIFIED.);\n",
        "too few control points",
    );
}

#[test]
fn bspline_with_a_huge_multiplicity_is_refused() {
    refused(
        &format!(
            "{THREE_POINTS}#9=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.,(1000000000000000,1,2),(0.,1.,2.),.UNSPECIFIED.);\n"
        ),
        "inconsistent weight/knot count",
    );
}

// A one-span B-spline of `degree` along the x axis from 0 to 1, as `#9`.
fn straight_bspline(degree: u32) -> String {
    let points: Vec<String> = (0..=degree)
        .map(|i| {
            let x = f64::from(i) / f64::from(degree);
            format!("#{}=CARTESIAN_POINT('',({x:?},0.,0.));\n", 200 + i)
        })
        .collect();
    let ids: Vec<String> = (0..=degree).map(|i| format!("#{}", 200 + i)).collect();
    let ends = degree + 1;
    format!(
        "{}#9=B_SPLINE_CURVE_WITH_KNOTS('',{degree},({}),.UNSPECIFIED.,.F.,.F.,({ends},{ends}),(0.,1.),.UNSPECIFIED.);\n",
        points.concat(),
        ids.join(",")
    )
}

#[test]
fn bspline_of_degree_60_converts() {
    let src = one_edge(&straight_bspline(60));
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let edge = scene.all_edges().next().expect("the edge");
    let curve = edge.to_nurbs().expect("the edge converts");
    assert_eq!((curve.degree, curve.control_points.len()), (60, 61));
    assert_eq!(edge.curve().to_nurbs(), Some(curve));
    assert!(scene.warnings().is_empty(), "{:?}", scene.warnings());
}

#[test]
fn bspline_above_degree_60_is_refused() {
    // Consistent counts: only the degree bound refuses it.
    refused(&straight_bspline(61), "degree out of range");
}

#[test]
fn bspline_trimmed_off_its_domain_is_refused() {
    refused(
        &format!(
            "{THREE_POINTS}#8=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.,(2,1,2),(0.,1.,2.),.UNSPECIFIED.);\n\
#9=TRIMMED_CURVE('',#8,(PARAMETER_VALUE(0.5)),(PARAMETER_VALUE(5.)),.T.,.PARAMETER.);\n"
        ),
        "no usable trim",
    );
}

// A unit circle `#8` trimmed into `#9` by two radian parameters (the file
// has no angle unit).
fn trimmed_circle(t1: &str, t2: &str, sense: &str) -> String {
    format!(
        "#4=CARTESIAN_POINT('',(0.,0.,0.));\n\
#5=DIRECTION('',(0.,0.,1.));\n\
#6=DIRECTION('',(1.,0.,0.));\n\
#7=AXIS2_PLACEMENT_3D('',#4,#5,#6);\n\
#8=CIRCLE('',#7,1.0);\n\
#9=TRIMMED_CURVE('',#8,(PARAMETER_VALUE({t1})),(PARAMETER_VALUE({t2})),{sense},.PARAMETER.);\n"
    )
}

fn trimmed_circle_nurbs(t1: &str, t2: &str, sense: &str) -> NurbsCurve {
    let src = one_edge(&trimmed_circle(t1, t2, sense));
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let curve = scene.all_edges().next().expect("the edge").curve();
    let arc = curve.to_nurbs().expect("an arc");
    assert!(
        scene.warnings().is_empty(),
        "warnings: {:?}",
        scene.warnings()
    );
    arc
}

#[test]
fn conic_trims_beyond_a_turn_wind_within_one() {
    // 1e17 rad: within one turn of 0, not 1.6e16 turns.
    let arc = trimmed_circle_nurbs("0.", "1.E17", ".T.");
    assert!(arc.control_points.len() <= 9);
    assert!(arc.control_points.iter().flatten().all(|v| v.is_finite()));

    // 3π the way it winds: the half turn π.
    let arc = trimmed_circle_nurbs("0.", "9.42477796076938", ".T.");
    assert_eq!(arc.control_points.len(), 5);
    assert!(approx(&arc.control_points[4], &[-1., 0., 0.]));

    // Just over a full turn (a rounding residue): the whole circle, not a sliver.
    let arc = trimmed_circle_nurbs("0.", "6.2831853072", ".T.");
    assert_eq!(arc.control_points.len(), 9);
    assert!(approx(&arc.control_points[0], &arc.control_points[8]));
}

#[test]
fn conic_trims_whose_span_overflows_are_refused() {
    refused(
        &trimmed_circle("-1.E308", "1.E308", ".T."),
        "non-finite conic trim angle",
    );
}

// A parabola (focal distance 2) and a hyperbola (semi-axes 3 and 1.5) in the
// frame at (1,2,3). The parabola `#9` is an edge's curve directly; the
// hyperbola sits under a `SURFACE_CURVE` on the plane there, the shape Open
// CASCADE writes conics in.
const CONICS: &str = "\
#1=CARTESIAN_POINT('',(1.,2.,3.));\n\
#2=DIRECTION('',(0.,0.,1.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
#4=AXIS2_PLACEMENT_3D('',#1,#2,#3);\n\
#5=PLANE('',#4);\n\
#7=HYPERBOLA('',#4,3.,1.5);\n\
#9=PARABOLA('',#4,2.);\n\
#10=SURFACE_CURVE('',#7,(#5),.CURVE_3D.);\n\
#11=CARTESIAN_POINT('',(4.,2.,3.));\n\
#12=CARTESIAN_POINT('',(6.,5.,3.));\n\
#13=VERTEX_POINT('',#11);\n\
#14=VERTEX_POINT('',#12);\n\
#15=EDGE_CURVE('',#13,#14,#10,.T.);\n\
#16=ORIENTED_EDGE('',*,*,#15,.T.);\n\
#17=EDGE_LOOP('',(#16));\n\
#18=FACE_OUTER_BOUND('',#17,.T.);\n\
#19=ADVANCED_FACE('',(#18),#5,.T.);\n\
#20=CLOSED_SHELL('',(#19));\n\
#21=MANIFOLD_SOLID_BREP('',#20);\n";

#[test]
fn parabolas_and_hyperbolas_are_read_and_typed() {
    let src = one_edge(CONICS);
    let (model, report) = read(src.as_bytes()).expect("read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    let scene = model.scene();

    let kinds: Vec<String> = scene
        .all_edges()
        .map(|e| match e.curve().kind() {
            CurveKind::Parabola(p) => format!("parabola {}", p.focal_dist),
            CurveKind::SurfaceCurve(sc) => match &sc.curve_3d {
                step_io::model::CurveRef::Hyperbola(id) => {
                    let h = &model[*id];
                    format!("hyperbola {} {}", h.semi_axis, h.semi_imag_axis)
                }
                other => format!("{other:?}"),
            },
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(kinds, ["hyperbola 3 1.5", "parabola 2"]);
    assert_eq!(model.all::<step_io::model::Hyperbola>().len(), 1);
}

// The parabola `C + F(u² x + 2u y)` with F = 2 in the frame at (1,2,3) and the
// hyperbola `C + 3 cosh(u) x + 1.5 sinh(u) y` there, for the conversions.
const OPEN_CONIC_FRAME: &str = "\
#1=CARTESIAN_POINT('',(1.,2.,3.));\n\
#2=DIRECTION('',(0.,0.,1.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
#4=AXIS2_PLACEMENT_3D('',#1,#2,#3);\n\
#5=PARABOLA('',#4,2.);\n\
#6=HYPERBOLA('',#4,3.,1.5);\n";

// One edge from `from` to `to` over the curve `#9` that `defs` defines.
fn edge_between(defs: &str, from: [f64; 3], to: [f64; 3], same_sense: bool) -> String {
    let p = |v: [f64; 3]| format!("({:?},{:?},{:?})", v[0], v[1], v[2]);
    let sense = if same_sense { ".T." } else { ".F." };
    format!(
        "{HEADER}{defs}\
#90=CARTESIAN_POINT('',{});\n\
#91=CARTESIAN_POINT('',{});\n\
#92=VERTEX_POINT('',#90);\n\
#93=VERTEX_POINT('',#91);\n\
#94=EDGE_CURVE('',#92,#93,#9,{sense});\n\
#95=ORIENTED_EDGE('',*,*,#94,.T.);\n\
#96=EDGE_LOOP('',(#95));\n\
#97=FACE_OUTER_BOUND('',#96,.T.);\n\
#100=AXIS2_PLACEMENT_3D('',#1,#2,#3);\n\
#101=PLANE('',#100);\n\
#102=ADVANCED_FACE('',(#97),#101,.T.);\n\
#103=CLOSED_SHELL('',(#102));\n\
#104=MANIFOLD_SOLID_BREP('',#103);\n{FOOTER}",
        p(from),
        p(to)
    )
}

// Points along a degree-2 NURBS whose interior knots are all double — the
// conic arcs `to_nurbs` makes — as rational quadratic Bézier pieces.
fn quadratic_pieces(curve: &NurbsCurve, per_piece: usize) -> Vec<[f64; 3]> {
    assert_eq!(curve.degree, 2);
    let mut out = Vec::new();
    for piece in 0..(curve.control_points.len() - 1) / 2 {
        let points = &curve.control_points[2 * piece..=2 * piece + 2];
        let weights = &curve.weights[2 * piece..=2 * piece + 2];
        for step in 0..=per_piece {
            #[allow(clippy::cast_precision_loss)]
            let t = step as f64 / per_piece as f64;
            let basis = [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t];
            let den: f64 = (0..3).map(|j| basis[j] * weights[j]).sum();
            out.push(std::array::from_fn(|axis| {
                (0..3)
                    .map(|j| basis[j] * weights[j] * points[j][axis])
                    .sum::<f64>()
                    / den
            }));
        }
    }
    out
}

fn parabola_at(u: f64) -> [f64; 3] {
    [1.0 + 2.0 * u * u, 2.0 + 4.0 * u, 3.0]
}

fn hyperbola_at(u: f64) -> [f64; 3] {
    [1.0 + 3.0 * u.cosh(), 2.0 + 1.5 * u.sinh(), 3.0]
}

#[test]
fn parabola_edges_convert_exactly() {
    let defs = format!("{OPEN_CONIC_FRAME}#9=SURFACE_CURVE('',#5,(#101),.CURVE_3D.);\n");
    for (from, to, same_sense) in [(-1.0, 2.0, true), (2.0, -1.0, false)] {
        let src = edge_between(&defs, parabola_at(from), parabola_at(to), same_sense);
        let (model, _rep) = read(src.as_bytes()).expect("read");
        let scene = model.scene();
        let edge = scene.all_edges().next().expect("the edge");
        let n = edge.to_nurbs().expect("a parabola edge converts");
        // The quadratic Bézier from λ(from) to λ(to) through the tangents'
        // crossing, C + F(u0·u1 x + (u0+u1) y).
        let middle = [1.0 + 2.0 * from * to, 2.0 + 2.0 * (from + to), 3.0];
        assert!(approx(
            &cp_flat(&n),
            &[parabola_at(from), middle, parabola_at(to)].concat()
        ));
        assert_eq!(n.weights, vec![1.0; 3]);
        assert!(scene.warnings().is_empty(), "{:?}", scene.warnings());
    }
}

#[test]
fn hyperbola_edges_convert_exactly() {
    let defs = format!("{OPEN_CONIC_FRAME}#9=SURFACE_CURVE('',#6,(#101),.CURVE_3D.);\n");
    let (from, to) = (-0.5, 2.5);
    let src = edge_between(&defs, hyperbola_at(from), hyperbola_at(to), true);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let n = scene
        .all_edges()
        .next()
        .expect("the edge")
        .to_nurbs()
        .expect("converts");
    // Three pieces of width 1, each weight cosh(1/2).
    assert_eq!(n.control_points.len(), 7);
    let pts = quadratic_pieces(&n, 50);
    assert!(approx(&pts[0], &hyperbola_at(from)));
    assert!(approx(pts.last().unwrap(), &hyperbola_at(to)));
    for p in pts {
        let (lx, ly) = ((p[0] - 1.0) / 3.0, (p[1] - 2.0) / 1.5);
        assert!(lx > 0.0, "on the x branch");
        assert!((lx * lx - ly * ly - 1.0).abs() < 1e-12 * (lx * lx + ly * ly));
    }
}

#[test]
fn trimmed_parabolas_follow_their_points() {
    // As Open CASCADE writes them: each trim a point plus its own parameter
    // `2F·u` (here -4 and 6 for u = -1 and 1.5), parameter preferred. The
    // points place the segment.
    let defs = format!(
        "{OPEN_CONIC_FRAME}#7=CARTESIAN_POINT('',(3.,-2.,3.));\n\
#8=CARTESIAN_POINT('',(5.5,8.,3.));\n\
#9=TRIMMED_CURVE('',#5,(#7,PARAMETER_VALUE(-4.)),(#8,PARAMETER_VALUE(6.)),.T.,.PARAMETER.);\n"
    );
    let src = one_edge(&defs);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let n = scene
        .all_edges()
        .next()
        .unwrap()
        .curve()
        .to_nurbs()
        .expect("converts");
    assert!(approx(&n.control_points[0], &parabola_at(-1.0)));
    assert!(approx(&n.control_points[2], &parabola_at(1.5)));

    // A trim by parameter alone is read as the standard's u.
    let defs = format!(
        "{OPEN_CONIC_FRAME}#9=TRIMMED_CURVE('',#5,(PARAMETER_VALUE(-1.)),(PARAMETER_VALUE(1.5)),.T.,.PARAMETER.);\n"
    );
    let src = one_edge(&defs);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let n = scene
        .all_edges()
        .next()
        .unwrap()
        .curve()
        .to_nurbs()
        .expect("converts");
    assert!(approx(&n.control_points[0], &parabola_at(-1.0)));
    assert!(approx(&n.control_points[2], &parabola_at(1.5)));
}

#[test]
fn open_conics_alone_or_closed_do_not_convert() {
    // The whole curve is unbounded, like a line.
    let defs = format!("{OPEN_CONIC_FRAME}#9=PARABOLA('',#4,2.);\n");
    let src = edge_between(&defs, parabola_at(1.0), parabola_at(1.0), true);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let edge = scene.all_edges().next().unwrap();
    assert!(edge.curve().to_nurbs().is_none());
    assert!(edge.to_nurbs().is_none(), "a closed edge on an open curve");
    assert!(
        scene
            .warnings()
            .iter()
            .any(|w| w.message.contains("closed edge on a parabola")),
        "{:?}",
        scene.warnings()
    );
}

#[test]
fn trimmed_hyperbolas_and_flipped_parabolas_convert_exactly() {
    // A hyperbola trimmed by parameter alone: the standard's u, which Open
    // CASCADE shares for a hyperbola.
    let defs = format!(
        "{OPEN_CONIC_FRAME}#9=TRIMMED_CURVE('',#6,(PARAMETER_VALUE(-1.)),(PARAMETER_VALUE(2.)),.T.,.PARAMETER.);\n"
    );
    let src = one_edge(&defs);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let n = scene
        .all_edges()
        .next()
        .unwrap()
        .curve()
        .to_nurbs()
        .expect("converts");
    assert_eq!(n.control_points.len(), 7, "three pieces of width 1");
    let pts = quadratic_pieces(&n, 50);
    assert!(approx(&pts[0], &hyperbola_at(-1.0)));
    assert!(approx(pts.last().unwrap(), &hyperbola_at(2.0)));

    // A negative focal distance opens the parabola along -x: C + F(u² x + 2u y)
    // with F = -2.
    let flipped_at = |u: f64| [1.0 - 2.0 * u * u, 2.0 - 4.0 * u, 3.0];
    let defs = format!(
        "{OPEN_CONIC_FRAME}#8=PARABOLA('',#4,-2.);\n#9=SURFACE_CURVE('',#8,(#101),.CURVE_3D.);\n"
    );
    let src = edge_between(&defs, flipped_at(-1.0), flipped_at(2.0), true);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let n = scene
        .all_edges()
        .next()
        .unwrap()
        .to_nurbs()
        .expect("converts");
    // C + F(u0·u1 x + (u0+u1) y) with u0 = -1, u1 = 2.
    let (u0, u1) = (-1.0, 2.0);
    let middle = [1.0 - 2.0 * (u0 * u1), 2.0 - 2.0 * (u0 + u1), 3.0];
    assert!(approx(
        &cp_flat(&n),
        &[flipped_at(-1.0), middle, flipped_at(2.0)].concat()
    ));
}

#[test]
fn a_surface_curve_leads_to_its_3d_curve() {
    let defs = format!("{OPEN_CONIC_FRAME}#9=SURFACE_CURVE('',#5,(#101),.CURVE_3D.);\n");
    let src = edge_between(&defs, parabola_at(-1.0), parabola_at(2.0), true);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let curve = scene.all_edges().next().expect("the edge").curve();
    assert!(matches!(curve.kind(), CurveKind::SurfaceCurve(_)));
    let basis = curve.curve_3d().expect("a surface curve has a 3D curve");
    let CurveKind::Parabola(p) = basis.kind() else {
        panic!("the PARABOLA, got {:?}", basis.kind())
    };
    assert_eq!(p.focal_dist, 2.0);
    assert!(basis.curve_3d().is_none(), "a parabola is not on a surface");
}

// Edges on B-splines whose ends give no segment. #4 is open, along x from 0
// to 2; #9 is a closed square from (0,0) round to (0,0), its two vertices
// beside one place on it, the second a hair before the first; the weights of #10
// are all zero, so it has no points. A vertex off its curve is taken at the
// curve point nearest to it.
const NO_SEGMENT: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,0.,0.));\n\
#3=CARTESIAN_POINT('',(2.,0.,0.));\n\
#4=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.,(2,1,2),(0.,1.,2.),.UNSPECIFIED.);\n\
#5=CARTESIAN_POINT('',(1.,1.,0.));\n\
#6=CARTESIAN_POINT('',(0.,1.,0.));\n\
#7=CARTESIAN_POINT('',(2.5,0.,0.));\n\
#8=CARTESIAN_POINT('',(0.5,0.,0.));\n\
#9=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2,#5,#6,#1),.UNSPECIFIED.,.T.,.F.,(2,1,1,1,2),(0.,1.,2.,3.,4.),.UNSPECIFIED.);\n\
#10=(BOUNDED_CURVE()B_SPLINE_CURVE(1,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((2,1,2),(0.,1.,2.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((0.,0.,0.))REPRESENTATION_ITEM(''));\n\
#11=TRIMMED_CURVE('',#4,(PARAMETER_VALUE(1.5)),(PARAMETER_VALUE(0.5)),.T.,.PARAMETER.);\n\
#12=TRIMMED_CURVE('',#4,(PARAMETER_VALUE(0.5)),(PARAMETER_VALUE(0.5)),.F.,.PARAMETER.);\n\
#13=CARTESIAN_POINT('',(1.9999999999,0.,0.));\n\
#14=CARTESIAN_POINT('',(1.5,0.5,0.));\n\
#15=CARTESIAN_POINT('',(1.25,0.4999998,0.));\n\
#20=VERTEX_POINT('',#3);\n\
#21=VERTEX_POINT('',#7);\n\
#22=VERTEX_POINT('',#8);\n\
#24=VERTEX_POINT('',#13);\n\
#25=VERTEX_POINT('',#14);\n\
#26=VERTEX_POINT('',#15);\n\
#30=EDGE_CURVE('',#21,#20,#4,.T.);\n\
#31=EDGE_CURVE('',#21,#24,#4,.T.);\n\
#32=EDGE_CURVE('',#20,#22,#4,.T.);\n\
#33=EDGE_CURVE('',#22,#21,#4,.F.);\n\
#34=EDGE_CURVE('',#25,#26,#9,.T.);\n\
#35=EDGE_CURVE('',#22,#20,#10,.T.);\n\
#36=EDGE_CURVE('',#22,#20,#11,.T.);\n\
#37=EDGE_CURVE('',#22,#20,#12,.T.);\n\
#40=ORIENTED_EDGE('',*,*,#30,.T.);\n\
#41=ORIENTED_EDGE('',*,*,#31,.T.);\n\
#42=ORIENTED_EDGE('',*,*,#32,.T.);\n\
#43=ORIENTED_EDGE('',*,*,#33,.T.);\n\
#44=ORIENTED_EDGE('',*,*,#34,.T.);\n\
#45=ORIENTED_EDGE('',*,*,#35,.T.);\n\
#46=ORIENTED_EDGE('',*,*,#36,.T.);\n\
#47=ORIENTED_EDGE('',*,*,#37,.T.);\n\
#50=EDGE_LOOP('',(#40,#41,#42,#43,#44,#45,#46,#47));\n\
#51=FACE_OUTER_BOUND('',#50,.T.);\n\
#52=DIRECTION('',(0.,0.,1.));\n\
#53=DIRECTION('',(1.,0.,0.));\n\
#54=AXIS2_PLACEMENT_3D('',#1,#52,#53);\n\
#55=PLANE('',#54);\n\
#56=ADVANCED_FACE('',(#51),#55,.T.);\n\
#57=CLOSED_SHELL('',(#56));\n\
#58=MANIFOLD_SOLID_BREP('',#57);\n";

#[test]
fn an_edge_without_a_segment_says_how_its_ends_lie() {
    let src = format!("{HEADER}{NO_SEGMENT}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();

    let same = "both ends fall on the same point of the B-spline curve";
    let against = "the ends lie against the given direction on an open B-spline curve";
    let expected = [
        format!(
            "EDGE_CURVE.to_nurbs: {same} (start vertex 5.0e-1 off the curve, end vertex 0.0e0)"
        ),
        // Not quite one parameter, but one point.
        format!(
            "EDGE_CURVE.to_nurbs: {same} (start vertex 5.0e-1 off the curve, end vertex 1.0e-10)"
        ),
        format!(
            "EDGE_CURVE.to_nurbs: {against} (start vertex 0.0e0 off the curve, end vertex 0.0e0)"
        ),
        format!(
            "EDGE_CURVE.to_nurbs: {against} (start vertex 0.0e0 off the curve, end vertex 5.0e-1)"
        ),
        // Not the whole of the closed curve.
        format!(
            "EDGE_CURVE.to_nurbs: {same} (start vertex 5.0e-1 off the curve, end vertex 2.5e-1)"
        ),
        "EDGE_CURVE.to_nurbs: no position on the B-spline curve computed for a vertex".to_owned(),
        format!("TRIMMED_CURVE.to_nurbs: {against}"),
        format!("TRIMMED_CURVE.to_nurbs: {same}"),
    ];
    let edges: Vec<_> = scene.all_edges().collect();
    assert_eq!(edges.len(), expected.len());
    for (edge, expected) in edges.iter().zip(&expected) {
        let before = scene.warnings().len();
        let converted = edge.to_nurbs();
        let warnings = scene.warnings();
        assert!(converted.is_none(), "{expected}");
        assert_eq!(warnings.len(), before + 1, "{expected}");
        assert_eq!(&warnings[before].message, expected);
    }
}

// One span of degree 10 turning nine times between its ends: the Chebyshev
// polynomial `y = T10(2x - 1)`, whose Bézier coefficients are
// `(-1)^(10-i) C(20,2i) / C(10,i)`.
#[test]
fn an_edge_on_a_winding_bspline_ends_at_its_vertices() {
    let choose = |n: u32, k: u32| (0..k).fold(1.0, |c, j| c * f64::from(n - j) / f64::from(j + 1));
    let points: Vec<String> = (0..=10_u32)
        .map(|i| {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let (x, y) = (f64::from(i) / 10.0, choose(20, 2 * i) / choose(10, i));
            format!(
                "#{}=CARTESIAN_POINT('',({x:?},{:?},0.));\n",
                10 + i,
                sign * y
            )
        })
        .collect();
    let ids: Vec<String> = (10..=20).map(|i| format!("#{i}")).collect();
    let defs = format!(
        "#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=DIRECTION('',(0.,0.,1.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
{}#9=B_SPLINE_CURVE_WITH_KNOTS('',10,({}),.UNSPECIFIED.,.F.,.F.,(11,11),(0.,1.),.UNSPECIFIED.);\n",
        points.concat(),
        ids.join(",")
    );
    let at = |x: f64| [x, (10.0 * (2.0 * x - 1.0).acos()).cos(), 0.0];
    for i in 1..25 {
        let (from, to) = (at(f64::from(i) / 50.0), at(f64::from(50 - i) / 50.0));
        let src = edge_between(&defs, from, to, true);
        let (model, _rep) = read(src.as_bytes()).expect("read");
        let scene = model.scene();
        let edge = scene.all_edges().next().expect("the edge");
        let curve = edge.to_nurbs().expect("a segment");
        let ends = [curve.control_points[0], curve.control_points[10]];
        for (end, vertex) in ends.iter().zip([from, to]) {
            let off = (0..3).fold(0.0_f64, |m, k| m.max((end[k] - vertex[k]).abs()));
            assert!(off < 1e-9, "{off:.1e} from the vertex at {vertex:?}");
        }
    }
}

// A closed square from (0,0) round to (0,0), one side per unit of its parameter.
const SQUARE: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=DIRECTION('',(0.,0.,1.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
#4=CARTESIAN_POINT('',(1.,0.,0.));\n\
#5=CARTESIAN_POINT('',(1.,1.,0.));\n\
#6=CARTESIAN_POINT('',(0.,1.,0.));\n\
#9=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#4,#5,#6,#1),.UNSPECIFIED.,.T.,.F.,(2,1,1,1,2),(0.,1.,2.,3.,4.),.UNSPECIFIED.);\n";

#[test]
fn an_edge_converts_across_the_seam_of_a_closed_bspline() {
    // Over the seam at (0,0), or the other way round between the same vertices;
    // each both ways along.
    let over = [
        [0.5, 1., 0.],
        [0., 1., 0.],
        [0., 0., 0.],
        [1., 0., 0.],
        [1., 0.25, 0.],
    ];
    let short = [[0.5, 1., 0.], [1., 1., 0.], [1., 0.25, 0.]];
    let cases: [(_, _, &[[f64; 3]], &[f64]); 4] = [
        (false, true, &over, &[2.5, 2.5, 3., 4., 5., 5.25, 5.25]),
        (
            true,
            false,
            &over,
            &[2.5, 2.5, 2.75, 3.75, 4.75, 5.25, 5.25],
        ),
        (false, false, &short, &[1.25, 1.25, 1.75, 2.5, 2.5]),
        (true, true, &short, &[1.25, 1.25, 2., 2.5, 2.5]),
    ];
    for (back, sense, points, knots) in cases {
        let mut points = points.to_vec();
        if back {
            points.reverse();
        }
        let src = edge_between(SQUARE, points[0], points[points.len() - 1], sense);
        let (model, _rep) = read(src.as_bytes()).expect("read");
        let scene = model.scene();
        let edge = scene.all_edges().next().expect("the edge");
        let curve = edge.to_nurbs().expect("a segment");
        assert!(approx(&cp_flat(&curve), &points.concat()), "{curve:?}");
        assert!(approx(&curve.knots, knots), "{curve:?}");
        assert!(approx(&curve.weights, &vec![1.0; points.len()]));
        // The face's patch reaches as far as its boundary.
        let least = |points: &[[f64; 3]]| points.iter().fold(f64::MAX, |m, p| m.min(p[0]));
        let face = scene.all_faces().next().expect("the face");
        let patch = face.to_nurbs().expect("a patch").control_points.concat();
        assert!(least(&patch) <= least(&points) + 1e-12, "{patch:?}");
        assert!(scene.warnings().is_empty(), "{:?}", scene.warnings());
    }
}

/// The curve a trimmed curve over `#8` gives between two parameters, or why none.
fn trimmed_over(basis: &str, t1: f64, t2: f64, sense: &str) -> Result<NurbsCurve, String> {
    let src = one_edge(&format!(
        "{basis}#9=TRIMMED_CURVE('',#8,(PARAMETER_VALUE({t1:?})),(PARAMETER_VALUE({t2:?})),{sense},.PARAMETER.);\n"
    ));
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let curve = scene.all_edges().next().expect("the edge").curve();
    curve
        .to_nurbs()
        .ok_or_else(|| scene.warnings()[0].message.clone())
}

// A closed cubic loop whose weights at its two ends differ: the weights after
// the seam are scaled to the one the part before it ends with.
#[test]
fn a_rational_bspline_is_trimmed_across_its_seam() {
    let points = [[0., 0., 0.], [3., 0., 0.], [0., 3., 1.], [0., 0., 0.]];
    let weights = [1., 2., 1., 4.];
    let basis = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(3.,0.,0.));\n\
#3=CARTESIAN_POINT('',(0.,3.,1.));\n\
#8=(BOUNDED_CURVE()B_SPLINE_CURVE(3,(#1,#2,#3,#1),.UNSPECIFIED.,.T.,.F.)B_SPLINE_CURVE_WITH_KNOTS((4,4),(0.,1.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,2.,1.,4.))REPRESENTATION_ITEM(''));\n";
    // A rational cubic Bezier piece at `s` of its length.
    let bezier = |p: &[[f64; 3]], w: &[f64], s: f64| -> [f64; 3] {
        let r = 1.0 - s;
        let b = [r * r * r, 3.0 * r * r * s, 3.0 * r * s * s, s * s * s];
        let whole: f64 = (0..4).map(|i| b[i] * w[i]).sum();
        [0, 1, 2].map(|k| (0..4).map(|i| b[i] * w[i] * p[i][k]).sum::<f64>() / whole)
    };
    let forward = trimmed_over(basis, 0.75, 0.125, ".T.").expect("a segment");
    let backward = trimmed_over(basis, 0.125, 0.75, ".F.").expect("a segment");
    for (curve, seam, turned) in [(forward, 1.0, false), (backward, 0.875, true)] {
        let knots = [[0.75; 4].as_slice(), &[seam; 3], &[1.125; 4]].concat();
        assert!(approx(&curve.knots, &knots), "{curve:?}");
        assert_eq!(curve.control_points.len(), 7);
        for (piece, start, end) in [(0, 0.75, seam), (3, seam, 1.125)] {
            for i in 0..=8 {
                let s = f64::from(i) / 8.0;
                let at = bezier(&curve.control_points[piece..], &curve.weights[piece..], s);
                let t = start + (end - start) * s;
                let t = if turned { 1.875 - t } else { t };
                let t = if t > 1.0 { t - 1.0 } else { t };
                assert!(approx(&at, &bezier(&points, &weights, t)), "at {t}: {at:?}");
            }
        }
    }
}

const SQUARE_POINTS: &str = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(2.,0.,0.));\n\
#3=CARTESIAN_POINT('',(2.,2.,0.));\n\
#4=CARTESIAN_POINT('',(0.,2.,0.));\n";

// Round the corners of a square, periodic: its knots run on past both ends of
// its domain, 2 to 6, and it is as smooth at its seam, at (1,0), as at any knot.
// The first and the last knot do not repeat, as in real files; no point of the
// curve depends on them.
#[test]
fn a_periodic_bspline_stays_smooth_across_its_seam() {
    let basis = format!(
        "{SQUARE_POINTS}#8=B_SPLINE_CURVE_WITH_KNOTS('',2,(#1,#2,#3,#4,#1,#2),.UNSPECIFIED.,.T.,.F.,(1,1,1,1,1,1,1,1,1),(0.5,1.,2.,3.,4.,5.,6.,7.,7.25),.UNSPECIFIED.);\n"
    );
    let mut points = [
        [0.25, 0.25, 0.],
        [0.5, 0., 0.],
        [2., 0., 0.],
        [2., 2., 0.],
        [1., 2., 0.],
    ];
    let curve = trimmed_over(&basis, 5.5, 4.0, ".T.").expect("a segment");
    assert!(approx(&cp_flat(&curve), &points.concat()), "{curve:?}");
    assert!(approx(&curve.knots, &[5.5, 5.5, 5.5, 6., 7., 8., 8., 8.]));
    assert!(approx(&curve.weights, &[1.0; 5]));

    let curve = trimmed_over(&basis, 4.0, 5.5, ".F.").expect("a segment");
    points.reverse();
    assert!(approx(&cp_flat(&curve), &points.concat()), "{curve:?}");
    assert!(approx(&curve.knots, &[5.5, 5.5, 5.5, 6.5, 7.5, 8., 8., 8.]));
}

// A periodic cubic of double knots, domain 0 to 3: two of its control points
// repeat, with twice the weight. The knots repeat but for a rounding, which
// must not put one before another.
#[test]
fn a_periodic_bspline_keeps_a_double_knot_at_its_seam() {
    let basis = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(2.,0.,0.));\n\
#3=CARTESIAN_POINT('',(4.,2.,0.));\n\
#4=CARTESIAN_POINT('',(4.,4.,0.));\n\
#5=CARTESIAN_POINT('',(2.,4.,0.));\n\
#6=CARTESIAN_POINT('',(0.,2.,0.));\n\
#8=(BOUNDED_CURVE()B_SPLINE_CURVE(3,(#1,#2,#3,#4,#5,#6,#1,#2),.UNSPECIFIED.,.T.,.F.)B_SPLINE_CURVE_WITH_KNOTS((2,2,2,2,2,2),(-1.0000000001,0.,1.,2.,3.,4.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,1.,2.,2.,2.,2.,2.,2.))REPRESENTATION_ITEM(''));\n";
    let curve = trimmed_over(basis, 2.0, 1.0, ".T.").expect("a segment");
    assert!(approx(
        &cp_flat(&curve),
        &[
            1., 3., 0., 0., 2., 0., 0., 0., 0., 2., 0., 0., 4., 2., 0., 4., 3., 0.
        ]
    ));
    assert!(approx(
        &curve.knots,
        &[2., 2., 2., 2., 3., 3., 4., 4., 4., 4.]
    ));
    assert!(approx(&curve.weights, &[2., 2., 2., 2., 4., 4.]));
    let curve = trimmed_over(basis, 1.5, 1.0, ".T.").expect("a segment");
    assert!(curve.knots.is_sorted(), "{:?}", curve.knots);
}

// The same control points as the periodic one, but other knots beside its ends:
// the curve ends where it starts, at (1.6,0), and does not repeat.
#[test]
fn an_unclamped_bspline_that_does_not_repeat_is_trimmed_across_its_seam() {
    let basis = format!(
        "{SQUARE_POINTS}#8=B_SPLINE_CURVE_WITH_KNOTS('',2,(#1,#2,#3,#4,#1,#2),.UNSPECIFIED.,.T.,.F.,(2,1,1,1,1,1,1,1),(-2.,2.,3.,4.,5.,6.,6.25,8.),.UNSPECIFIED.);\n"
    );
    let curve = trimmed_over(&basis, 5.0, 4.0, ".T.").expect("a segment");
    assert!(approx(
        &cp_flat(&curve),
        &[
            0., 1., 0., 0., 0., 0., 1.6, 0., 0., 2., 0., 0., 2., 2., 0., 1., 2., 0.
        ]
    ));
    assert!(approx(&curve.knots, &[5., 5., 5., 6., 6., 7., 8., 8., 8.]));
}

// The knots of a periodic curve, but the last control points, or only their
// weights, are not the first: the seam, where both end, is a corner.
#[test]
fn a_bspline_whose_knots_alone_repeat_is_trimmed_across_its_seam() {
    let points = format!(
        "{SQUARE_POINTS}#5=CARTESIAN_POINT('',(0.,-1.,0.));\n\
#6=CARTESIAN_POINT('',(2.,1.,0.));\n\
#8=UNIFORM_CURVE('',2,(#1,#2,#3,#4,#5,#6),.UNSPECIFIED.,.T.,.F.);\n"
    );
    let curve = trimmed_over(&points, 5.0, 4.0, ".T.").expect("a segment");
    assert!(approx(
        &cp_flat(&curve),
        &[
            0., 0.5, 0., 0., -1., 0., 1., 0., 0., 2., 0., 0., 2., 2., 0., 1., 2., 0.
        ]
    ));
    assert!(approx(&curve.knots, &[5., 5., 5., 6., 6., 7., 8., 8., 8.]));

    let weights = format!(
        "{SQUARE_POINTS}#8=(BOUNDED_CURVE()B_SPLINE_CURVE(3,(#1,#2,#1,#3,#4,#1,#2,#1),.UNSPECIFIED.,.T.,.F.)B_SPLINE_CURVE_WITH_KNOTS((1,1,1,1,1,1,1,1,1,1,1,1),(0.,1.,2.,3.,4.,5.,6.,7.,8.,9.,10.,11.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,1.,3.,1.,1.,6.,2.,2.))REPRESENTATION_ITEM(''));\n"
    );
    let curve = trimmed_over(&weights, 7.0, 4.0, ".T.").expect("a segment");
    assert!(approx(
        &curve.knots,
        &[7., 7., 7., 7., 8., 8., 8., 9., 9., 9., 9.]
    ));
    let [x, y] = [0, 1].map(|k| {
        curve
            .control_points
            .iter()
            .map(|p| p[k])
            .collect::<Vec<_>>()
    });
    let (a, b) = (2. / 27., 2. / 7.);
    assert!(approx(&x, &[2. * a, b, 0.8, 1., 0.8, b, b]), "{x:?}");
    assert!(approx(&y, &[a, 0., 0., 0., 0., 0., b / 2.]), "{y:?}");
    let thirds = [13.5, 14., 10., 8., 10., 14., 14.].map(|w| w / 3.0);
    assert!(approx(&curve.weights, &thirds), "{:?}", curve.weights);
}

// Knots pile up at an end of the domain, 0 to 3: beyond a full end, where the
// last control point, of no weight, shapes nothing; or a rounding apart, each
// end its own way.
#[test]
fn a_bspline_with_an_empty_span_at_its_seam_is_trimmed_across_it() {
    let weightless = format!(
        "{SQUARE_POINTS}#8=(BOUNDED_CURVE()B_SPLINE_CURVE(2,(#1,#2,#3,#4,#1,#1),.UNSPECIFIED.,.T.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,1,1,4),(0.,1.,2.,3.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,1.,1.,1.,1.,0.))REPRESENTATION_ITEM(''));\n"
    );
    let curve = trimmed_over(&weightless, 2.5, 0.5, ".T.").expect("a segment");
    let points = [
        [0.25, 1.5, 0.],
        [0., 1., 0.],
        [0., 0., 0.],
        [1., 0., 0.],
        [1.5, 0.25, 0.],
    ];
    assert!(approx(&cp_flat(&curve), &points.concat()), "{curve:?}");
    assert!(approx(
        &curve.knots,
        &[2.5, 2.5, 2.5, 3., 3., 3.5, 3.5, 3.5]
    ));
    assert!(approx(&curve.weights, &[1.0; 5]));

    let rounded = format!(
        "{SQUARE_POINTS}#8=B_SPLINE_CURVE_WITH_KNOTS('',2,(#1,#2,#3,#4,#1),.UNSPECIFIED.,.T.,.F.,(3,1,1,1,2),(0.,1.E-10,2.,3.,3.0000000002),.UNSPECIFIED.);\n"
    );
    let curve = trimmed_over(&rounded, 2.5, 1.0, ".T.").expect("a segment");
    assert!(curve.knots.is_sorted(), "{:?}", curve.knots);
}

// Both trims are at (1,1), where the curve crosses itself, but not at one place
// on it: the closed curve has a part between them, the open one none this way.
#[test]
fn trims_where_a_bspline_crosses_itself_are_two_places() {
    let points = "\
#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(2.,2.,0.));\n\
#3=CARTESIAN_POINT('',(2.,0.,0.));\n\
#4=CARTESIAN_POINT('',(0.,2.,0.));\n";
    let closed = format!(
        "{points}#8=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2,#3,#4,#1),.UNSPECIFIED.,.T.,.F.,(2,1,1,1,2),(0.,1.,2.,3.,4.),.UNSPECIFIED.);\n"
    );
    let curve = trimmed_over(&closed, 2.5, 0.5, ".T.").expect("a segment");
    assert!(approx(
        &cp_flat(&curve),
        &[1., 1., 0., 0., 2., 0., 0., 0., 0., 1., 1., 0.]
    ));
    let open = format!(
        "{points}#8=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2,#3,#4),.UNSPECIFIED.,.F.,.F.,(2,1,1,2),(0.,1.,2.,3.),.UNSPECIFIED.);\n"
    );
    let why = trimmed_over(&open, 2.5, 0.5, ".T.").expect_err("no segment");
    assert!(why.contains("against the given direction"), "{why}");
}

// A line through the origin along `direction`, trimmed by `t1` and `t2`.
fn trimmed_line(direction: &str, magnitude: &str, t1: &str, t2: &str, master: &str) -> String {
    format!(
        "#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=DIRECTION('',({direction}));\n\
#3=VECTOR('',#2,{magnitude});\n\
#4=LINE('',#1,#3);\n\
#5=CARTESIAN_POINT('',(1.,0.,0.));\n\
#6=CARTESIAN_POINT('',(7.,0.,0.));\n\
#9=TRIMMED_CURVE('',#4,({t1}),({t2}),.T.,{master});\n"
    )
}

fn only_curve(defs: &str) -> NurbsCurve {
    let src = one_edge(defs);
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    let curve = scene.all_edges().next().expect("the edge").curve();
    let n = curve.to_nurbs();
    assert!(
        scene.warnings().is_empty(),
        "warnings: {:?}",
        scene.warnings()
    );
    n.expect("the curve converts")
}

/// A `DIRECTION` gives a direction only: the parameter of a line runs by the
/// vector's magnitude, whatever the length of the ratios.
#[test]
fn a_line_runs_by_its_magnitude_not_its_direction_ratios() {
    let (t1, t2) = ("PARAMETER_VALUE(0.)", "PARAMETER_VALUE(5.)");
    for (magnitude, end) in [("1.", [3., 4., 0.]), ("2.", [6., 8., 0.])] {
        let n = only_curve(&trimmed_line("3.,4.,0.", magnitude, t1, t2, ".PARAMETER."));
        assert!(approx(&n.control_points[0], &[0., 0., 0.]));
        assert!(approx(&n.control_points[1], &end), "{n:?}");
    }
    refused(
        &trimmed_line("0.,0.,0.", "1.", t1, t2, ".PARAMETER."),
        "LINE direction is a zero vector",
    );
}

#[test]
fn line_trims_follow_their_master_representation() {
    // The parameters say 2 to 5 and the points 1 to 7, in either order.
    let by = |t1, t2, master| {
        let n = only_curve(&trimmed_line("1.,0.,0.", "1.", t1, t2, master));
        [n.control_points[0][0], n.control_points[1][0]]
    };
    let (p1, p2) = ("PARAMETER_VALUE(2.),#5", "#6,PARAMETER_VALUE(5.)");
    assert!(approx(&by(p1, p2, ".PARAMETER."), &[2., 5.]));
    assert!(approx(&by(p1, p2, ".CARTESIAN."), &[1., 7.]));
    assert!(approx(&by(p1, p2, ".UNSPECIFIED."), &[1., 7.]));
}

/// A full turn whose angles do not add up to one exactly is the whole circle,
/// not the sliver left over; a short arc stays one.
#[test]
fn a_rounded_full_turn_is_the_whole_circle() {
    const DEGREES: &str = "\
#60=( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );\n\
#61=PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE(0.0174533),#60);\n\
#62=DIMENSIONAL_EXPONENTS(0.,0.,0.,0.,0.,0.,0.);\n\
#63=( CONVERSION_BASED_UNIT('DEGREE',#61) NAMED_UNIT(#62) PLANE_ANGLE_UNIT() );\n\
#64=( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT((#63)) REPRESENTATION_CONTEXT('','') );\n";
    let whole = |defs: &str| {
        let n = only_curve(defs);
        assert_eq!(n.control_points.len(), 9, "{n:?}");
        let (a, b) = (n.control_points[0], n.control_points[8]);
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-14), "{a:?} {b:?}");
        n
    };
    // A unit that leaves the turn over, and one that leaves it short, run
    // either way in either sense.
    for unit in ["0.0174533", "0.01745329"] {
        for (from, to) in [("0.", "360."), ("360.", "0.")] {
            for (sense, y) in [(".T.", 1.0), (".F.", -1.0)] {
                let defs = trimmed_circle(from, to, sense) + DEGREES;
                let n = whole(&defs.replace("0.0174533", unit));
                assert!((n.control_points[2][1] - y).abs() < 1e-5, "{n:?}");
            }
        }
    }

    // Two points a rounding error apart, on either side of each other.
    let points = |y1: &str, y2: &str| {
        trimmed_circle("0.", "1.", ".T.")
            .replace("PARAMETER_VALUE(0.)", "#10")
            .replace("PARAMETER_VALUE(1.)", "#11")
            .replace(".PARAMETER.", ".CARTESIAN.")
            + &format!(
                "#10=CARTESIAN_POINT('',(1.,{y1},0.));\n#11=CARTESIAN_POINT('',(1.,{y2},0.));\n"
            )
    };
    whole(&points("0.", "1.E-12"));
    whole(&points("1.E-12", "0."));
    whole(&points("0.", "0."));

    // A short arc between points is one wherever on the circle it is, as is
    // one that leaves as short a gap.
    for x in ["1.", "-1."] {
        for (y1, y2, sense) in [("-4.E-6", "4.E-6", ".T."), ("4.E-6", "-4.E-6", ".F.")] {
            let arc = |sense: &str| {
                let defs =
                    points(y1, y2).replace(",.T.,.CARTESIAN.", &format!(",{sense},.CARTESIAN."));
                only_curve(&defs.replace("(1.,", &format!("({x},")))
            };
            let other = if sense == ".T." { ".F." } else { ".T." };
            let (near, far) = if x == "1." {
                (sense, other)
            } else {
                (other, sense)
            };
            assert_eq!(arc(near).control_points.len(), 3, "{x} {y1}");
            let n = arc(far);
            assert_eq!(n.control_points.len(), 9);
            assert!((n.control_points[0][1] - n.control_points[8][1]).abs() > 7e-6);
        }
    }

    // The shortest arcs of real files are 2.5e-4 of a radian.
    for end in ["2.5E-4", "1.E-6"] {
        let n = only_curve(&trimmed_circle("0.", end, ".T."));
        assert_eq!(n.control_points.len(), 3, "{end}");
    }
}

fn cubic(knots: &str, mults: &str, points: &str) -> String {
    format!(
        "#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,1.,0.));\n\
#3=CARTESIAN_POINT('',(2.,0.,0.));\n\
#9=B_SPLINE_CURVE_WITH_KNOTS('',1,({points}),.UNSPECIFIED.,.F.,.F.,({mults}),({knots}),.UNSPECIFIED.);\n"
    )
}

#[test]
fn knots_out_of_order_are_refused_but_a_rounding_step_is_evened_out() {
    let order = "the knots are not in increasing order";
    refused(&cubic("0.,2.,1.", "2,1,2", "#1,#2,#3"), order);
    refused(&cubic("1.,0.", "2,2", "#1,#2"), order);
    refused(&cubic("1.,1.", "2,2", "#1,#2"), "the knots span nothing");
    // Rounding is measured against the domain: knots far outside it excuse
    // nothing. One past the range of a real is refused.
    let outside = "-1.E10,0.,2.,1.,1.E10";
    refused(&cubic(outside, "1,1,1,1,1", "#1,#2,#3"), order);
    let wide = "-1.E308,0.,1.E308";
    refused(&cubic(wide, "2,1,2", "#1,#2,#3"), "no finite range");

    // Real files step back by 1e-10 of the range at most.
    let n = only_curve(&cubic("0.,1.,0.9999999999,2.", "2,1,1,2", "#1,#2,#2,#3"));
    assert_eq!(n.knots, [0., 0., 1., 1., 2., 2.]);
}

/// Weights pass as written, a negative one too; a cut at a control point of
/// weight zero has no end point and is refused.
#[test]
fn a_form_with_a_number_that_is_not_finite_is_refused() {
    let rational = |weights: &str| {
        format!(
            "#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,1.,0.));\n\
#3=CARTESIAN_POINT('',(2.,0.,0.));\n\
#8=(BOUNDED_CURVE()B_SPLINE_CURVE(1,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((2,1,2),(0.,1.,2.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({weights}))REPRESENTATION_ITEM(''));\n\
#9=TRIMMED_CURVE('',#8,(PARAMETER_VALUE(0.5)),(PARAMETER_VALUE(1.)),.T.,.PARAMETER.);\n"
        )
    };
    let why = "a number that is not finite";
    refused(&rational("1.,0.,1."), why);
    only_curve(&rational("1.,2.,1."));
    let whole = rational("1.,-0.5,1.")
        .replace("#9=", "#10=")
        .replace("#8=", "#9=");
    assert!(approx(&only_curve(&whole).weights, &[1., -0.5, 1.]));

    // A closed edge has no start on a curve whose end has weight zero.
    let src = edge_between(
        &rational("0.,1.,1.")
            .replace("#9=", "#10=")
            .replace("#8=", "#9=")
            .replace("#1=", "#21=")
            .replace("#2=", "#22=")
            .replace("#3=", "#23=")
            .replace("(#1,#2,#3)", "(#21,#22,#23)"),
        [0.; 3],
        [0.; 3],
        true,
    );
    let (model, _rep) = read(src.as_bytes()).expect("read");
    let scene = model.scene();
    assert!(
        scene
            .all_edges()
            .next()
            .expect("the edge")
            .to_nurbs()
            .is_none()
    );
    let messages: Vec<_> = scene.warnings().into_iter().map(|w| w.message).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("closed edge on a curve whose ends")),
        "{messages:?}"
    );
}

/// A radius is greater than zero: of a whole circle, of one trimmed and of one
/// an edge takes part of.
#[test]
fn a_circle_without_a_positive_radius_is_refused() {
    let why = "without a positive radius";
    for radius in ["0.0", "-1.0"] {
        let trimmed = trimmed_circle("0.", "1.", ".T.")
            .replace("CIRCLE('',#7,1.0)", &format!("CIRCLE('',#7,{radius})"));
        refused(&trimmed, why);
        let circle = trimmed.replace("#9=", "#10=").replace("#8=", "#9=");
        refused(&circle, why);
        for axes in [format!("{radius},1.0"), format!("1.0,{radius}")] {
            let ellipse = format!("ELLIPSE('',#7,{axes})");
            let whole = circle.replace(&format!("CIRCLE('',#7,{radius})"), &ellipse);
            refused(&whole, why);
        }
        let src = edge_between(&circle, [1., 1., 0.], [-1., 1., 0.], true);
        let (model, _rep) = read(src.as_bytes()).expect("read");
        let scene = model.scene();
        assert!(
            scene
                .all_edges()
                .next()
                .expect("the edge")
                .to_nurbs()
                .is_none()
        );
        assert!(scene.warnings().iter().any(|w| w.message.contains(why)));
    }
}

/// A composite curve with a segment that cannot be raised to the others'
/// degree (it breaks at a knot of its degree plus one) says so.
#[test]
fn a_composite_curve_that_cannot_be_joined_is_reported() {
    let defs = cubic("0.,1.,2.", "2,2,2", "#1,#2,#2,#3").replace("#9=", "#4=")
        + "#5=CARTESIAN_POINT('',(3.,1.,0.));\n\
#6=CARTESIAN_POINT('',(4.,0.,0.));\n\
#7=B_SPLINE_CURVE_WITH_KNOTS('',2,(#3,#5,#6),.UNSPECIFIED.,.F.,.F.,(3,3),(0.,1.),.UNSPECIFIED.);\n\
#8=COMPOSITE_CURVE_SEGMENT(.CONTINUOUS.,.T.,#4);\n\
#10=COMPOSITE_CURVE_SEGMENT(.DISCONTINUOUS.,.T.,#7);\n\
#9=COMPOSITE_CURVE('',(#8,#10),.F.);\n";
    refused(&defs, "a segment cannot be joined");
}

/// A closed edge takes the whole of its curve only where that closes: not
/// exactly, as files leave it, but not open either.
#[test]
fn a_closed_edge_on_an_open_curve_is_refused() {
    // A square of side 10 back to the start, or to 1e-3 or 5 from it.
    let square = |last: &str| {
        format!(
            "#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=DIRECTION('',(0.,0.,1.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
#4=CARTESIAN_POINT('',(10.,0.,0.));\n\
#5=CARTESIAN_POINT('',(10.,10.,0.));\n\
#6=CARTESIAN_POINT('',(0.,10.,0.));\n\
#7=CARTESIAN_POINT('',(0.,{last},0.));\n\
#9=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#4,#5,#6,#7),.UNSPECIFIED.,.F.,.F.,(2,1,1,1,2),(0.,1.,2.,3.,4.),.UNSPECIFIED.);\n"
        )
    };
    for (last, converts) in [("0.", true), ("1.E-3", true), ("5.", false)] {
        let src = edge_between(&square(last), [0.; 3], [0.; 3], true);
        let (model, _rep) = read(src.as_bytes()).expect("read");
        let scene = model.scene();
        let edge = scene.all_edges().next().expect("the edge");
        assert_eq!(edge.to_nurbs().is_some(), converts, "{last}");
        let expected = ["EDGE_CURVE.to_nurbs: closed edge on a curve whose ends are 5.0e0 apart"];
        let messages: Vec<_> = scene.warnings().iter().map(|w| w.message.clone()).collect();
        assert_eq!(messages, expected[usize::from(converts)..]);

        // The face it bounds is still sized to the curve.
        let face = scene.all_faces().next().expect("the face");
        let patch = face.to_nurbs().expect("a plane patch");
        assert!(
            approx(&patch.control_points[1][1], &[10., 10., 0.]),
            "{last}"
        );
    }
}
