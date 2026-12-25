//! B-rep authoring through `StepBuilder`: cube (planes + lines) and
//! cylinder (circles + cylindrical surface, shared/reused edges), read back
//! through the Scene.

mod common;

use step_io::build::{
    CurveInput, FaceBoundInput, Frame, ProfileInput, SurfaceInput, VoidShellNormals,
};
use step_io::model::{AdvancedFaceId, EdgeCurveId};
use step_io::scene::{CurveKind, SurfaceKind};
use step_io::{EntityKey, Orientation, StepBuilder, read};

fn frame(origin: [f64; 3], axis: [f64; 3], ref_dir: [f64; 3]) -> Frame {
    Frame {
        origin,
        axis,
        ref_dir,
    }
}

/// The 6 planar faces of an axis-aligned box (min corner + edge length),
/// closed into a shell by the caller. Corner index = x + 2y + 4z. With
/// `inward`, the normals point toward the box centre (a reversed shell, as a
/// kernel would hand back a cavity): each plane axis is negated and its loop
/// winding reversed to match.
fn box_faces(b: &mut StepBuilder, min: [f64; 3], size: f64, inward: bool) -> Vec<AdvancedFaceId> {
    let mut v = Vec::new();
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                v.push(
                    b.vertex([
                        min[0] + f64::from(x) * size,
                        min[1] + f64::from(y) * size,
                        min[2] + f64::from(z) * size,
                    ])
                    .expect("vertex"),
                );
            }
        }
    }
    let pairs = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let mut e = std::collections::HashMap::new();
    for (a_ix, b_ix) in pairs {
        let id = b.edge(v[a_ix], v[b_ix], CurveInput::Line).expect("edge");
        e.insert((a_ix, b_ix), id);
    }
    let edge = |a_ix: usize, b_ix: usize| {
        e.get(&(a_ix, b_ix))
            .map(|id| (*id, Orientation::Forward))
            .or_else(|| e.get(&(b_ix, a_ix)).map(|id| (*id, Orientation::Reversed)))
            .expect("edge exists")
    };
    let [x0, y0, z0] = min;
    let faces_spec: [([usize; 4], Frame); 6] = [
        (
            [0, 2, 3, 1],
            frame([x0, y0, z0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
        ),
        (
            [4, 5, 7, 6],
            frame([x0, y0, z0 + size], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ),
        (
            [0, 1, 5, 4],
            frame([x0, y0, z0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
        ),
        (
            [2, 6, 7, 3],
            frame([x0, y0 + size, z0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        ),
        (
            [0, 4, 6, 2],
            frame([x0, y0, z0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ),
        (
            [1, 3, 7, 5],
            frame([x0 + size, y0, z0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ),
    ];
    let mut faces = Vec::new();
    for (loop_ixs, f) in faces_spec {
        let f = if inward {
            frame(f.origin, [-f.axis[0], -f.axis[1], -f.axis[2]], f.ref_dir)
        } else {
            f
        };
        let order = if inward {
            [loop_ixs[3], loop_ixs[2], loop_ixs[1], loop_ixs[0]]
        } else {
            loop_ixs
        };
        let edges = (0..4).map(|i| edge(order[i], order[(i + 1) % 4])).collect();
        faces.push(
            b.face(
                SurfaceInput::Plane(f),
                Orientation::Forward,
                vec![FaceBoundInput::outer(edges)],
            )
            .expect("face"),
        );
    }
    faces
}

#[test]
#[allow(clippy::too_many_lines)]
fn cube_round_trips_and_reads_back() {
    let mut b = StepBuilder::new();
    let part = b.part("cube");

    // 8 corners of the unit cube: index = x + 2y + 4z.
    let mut v = Vec::new();
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                v.push(
                    b.vertex([f64::from(x), f64::from(y), f64::from(z)])
                        .expect("vertex"),
                );
            }
        }
    }

    // 12 edges, keyed by their corner index pair (shared between faces).
    let pairs = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7), // along X
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7), // along Y
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7), // along Z
    ];
    let mut e = std::collections::HashMap::new();
    for (a_ix, b_ix) in pairs {
        let id = b.edge(v[a_ix], v[b_ix], CurveInput::Line).expect("edge");
        e.insert((a_ix, b_ix), id);
    }
    let edge = |a_ix: usize, b_ix: usize| {
        e.get(&(a_ix, b_ix))
            .map(|id| (*id, Orientation::Forward))
            .or_else(|| e.get(&(b_ix, a_ix)).map(|id| (*id, Orientation::Reversed)))
            .expect("edge exists")
    };

    // 6 faces: corner loop (counter-clockwise seen from outside) + plane.
    let faces_spec: [([usize; 4], Frame); 6] = [
        (
            [0, 2, 3, 1],
            frame([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
        ), // bottom
        (
            [4, 5, 7, 6],
            frame([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ), // top
        (
            [0, 1, 5, 4],
            frame([0.0, 0.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
        ), // front
        (
            [2, 6, 7, 3],
            frame([0.0, 1.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        ), // back
        (
            [0, 4, 6, 2],
            frame([0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ), // left
        (
            [1, 3, 7, 5],
            frame([1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ), // right
    ];
    let mut faces = Vec::new();
    for (loop_ixs, f) in faces_spec {
        let edges = (0..4)
            .map(|i| edge(loop_ixs[i], loop_ixs[(i + 1) % 4]))
            .collect();
        faces.push(
            b.face(
                SurfaceInput::Plane(f),
                Orientation::Forward,
                vec![FaceBoundInput::outer(edges)],
            )
            .expect("face"),
        );
    }
    b.solid(part, "cube body", faces).expect("solid");

    let text = common::text(&b.finish());
    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    // Promotion: the solid-bearing part writes an ABSR, not a plain SR.
    assert_eq!(
        model
            .all::<step_io::model::AdvancedBrepShapeRepresentation>()
            .len(),
        1
    );
    assert_eq!(model.all::<step_io::model::ShapeRepresentation>().len(), 0);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids.len(), 1);
    let faces: Vec<_> = solids[0].faces().collect();
    assert_eq!(faces.len(), 6);
    for face in &faces {
        assert!(matches!(face.surface().kind(), SurfaceKind::Plane(_)));
        let bounds: Vec<_> = face.bounds().collect();
        assert_eq!(bounds.len(), 1);
        assert!(bounds[0].is_outer());
        let edges: Vec<_> = bounds[0].oriented_edges().collect();
        assert_eq!(edges.len(), 4);
        for (edge, _orientation) in edges {
            assert!(matches!(edge.curve().kind(), CurveKind::Line(_)));
        }
    }
}

#[test]
fn cylinder_round_trips_and_reads_back() {
    let mut b = StepBuilder::new();
    let part = b.part("pin");

    let (radius, height) = (2.0, 5.0);
    let z_dir = [0.0, 0.0, 1.0];
    let x_dir = [1.0, 0.0, 0.0];

    // Seam vertices on the bottom and top circles.
    let v_bot = b.vertex([radius, 0.0, 0.0]).expect("v bot");
    let v_top = b.vertex([radius, 0.0, height]).expect("v top");

    // Full-circle edges (from == to) and the straight seam edge.
    let bottom = b
        .edge(
            v_bot,
            v_bot,
            CurveInput::Circle(frame([0.0; 3], z_dir, x_dir), radius),
        )
        .expect("bottom circle");
    let top = b
        .edge(
            v_top,
            v_top,
            CurveInput::Circle(frame([0.0, 0.0, height], z_dir, x_dir), radius),
        )
        .expect("top circle");
    let seam = b.edge(v_bot, v_top, CurveInput::Line).expect("seam");

    // Lateral face: the seam edge is used twice, in opposite directions.
    let lateral = b
        .face(
            SurfaceInput::Cylinder(frame([0.0; 3], z_dir, x_dir), radius),
            Orientation::Forward,
            vec![FaceBoundInput::outer(vec![
                (bottom, Orientation::Forward),
                (seam, Orientation::Forward),
                (top, Orientation::Reversed),
                (seam, Orientation::Reversed),
            ])],
        )
        .expect("lateral face");
    let bottom_cap = b
        .face(
            SurfaceInput::Plane(frame([0.0; 3], [0.0, 0.0, -1.0], x_dir)),
            Orientation::Forward,
            vec![FaceBoundInput::outer(vec![(bottom, Orientation::Reversed)])],
        )
        .expect("bottom cap");
    let top_cap = b
        .face(
            SurfaceInput::Plane(frame([0.0, 0.0, height], z_dir, x_dir)),
            Orientation::Forward,
            vec![FaceBoundInput::outer(vec![(top, Orientation::Forward)])],
        )
        .expect("top cap");
    b.solid(part, "pin body", vec![lateral, bottom_cap, top_cap])
        .expect("solid");

    let text = common::text(&b.finish());
    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids.len(), 1);
    let faces: Vec<_> = solids[0].faces().collect();
    assert_eq!(faces.len(), 3);

    let mut cylindrical = 0;
    let mut planes = 0;
    for face in &faces {
        match face.surface().kind() {
            SurfaceKind::Cylindrical(_) => cylindrical += 1,
            SurfaceKind::Plane(_) => planes += 1,
            other => panic!("unexpected surface kind: {other:?}"),
        }
        for bound in face.bounds() {
            for (edge, _orientation) in bound.oriented_edges() {
                assert!(matches!(
                    edge.curve().kind(),
                    CurveKind::Line(_) | CurveKind::Circle(_)
                ));
            }
        }
    }
    assert_eq!((cylindrical, planes), (1, 2));

    // The lateral loop reuses the seam edge twice: 4 oriented edges.
    let lateral_face = faces
        .iter()
        .find(|f| matches!(f.surface().kind(), SurfaceKind::Cylindrical(_)))
        .unwrap();
    let lateral_edges: Vec<_> = lateral_face
        .bounds()
        .next()
        .unwrap()
        .oriented_edges()
        .collect();
    assert_eq!(lateral_edges.len(), 4);
}

#[test]
fn orientations_read_back_as_authored() {
    use Orientation::{Forward, Reversed};

    let mut b = StepBuilder::new();
    let part = b.part("plate");
    // A square plate with a square hole. Some edges are drawn against their
    // loop's direction, so the loop runs along them reversed.
    let outer = [
        ([0.0, 0.0], [10.0, 0.0], Forward),
        ([10.0, 10.0], [10.0, 0.0], Reversed),
        ([10.0, 10.0], [0.0, 10.0], Forward),
        ([0.0, 0.0], [0.0, 10.0], Reversed),
    ];
    let hole = [
        ([3.0, 3.0], [7.0, 3.0], Forward),
        ([7.0, 3.0], [7.0, 7.0], Forward),
        ([3.0, 7.0], [7.0, 7.0], Reversed),
        ([3.0, 3.0], [3.0, 7.0], Reversed),
    ];
    let mut vertices = std::collections::HashMap::new();
    let mut author = |edges: &[([f64; 2], [f64; 2], Orientation)]| {
        edges
            .iter()
            .map(|&(from, to, orientation)| {
                let mut vertex = |[x, y]: [f64; 2]| {
                    *vertices
                        .entry((x.to_bits(), y.to_bits()))
                        .or_insert_with(|| b.vertex([x, y, 0.0]).expect("vertex"))
                };
                let (from, to) = (vertex(from), vertex(to));
                let edge = b.edge(from, to, CurveInput::Line).expect("edge");
                (edge, orientation)
            })
            .collect::<Vec<_>>()
    };
    let outer_bound = FaceBoundInput::outer(author(&outer));
    let mut inner_bound = FaceBoundInput::inner(author(&hole));
    inner_bound.orientation = Reversed;
    let face = b
        .face(
            SurfaceInput::Plane(frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])),
            Reversed,
            vec![outer_bound, inner_bound],
        )
        .expect("face");
    b.solid(part, "plate", vec![face]).expect("solid");

    let text = common::text(&b.finish());
    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let scene = model.scene();
    let solid = scene.all_solids().next().expect("solid");
    let face = solid.faces().next().expect("face");
    assert_eq!(face.orientation(), Reversed);
    let bounds: Vec<_> = face.bounds().collect();
    assert_eq!(bounds.len(), 2);
    let (outer_read, inner_read) = if bounds[0].is_outer() {
        (bounds[0], bounds[1])
    } else {
        (bounds[1], bounds[0])
    };
    assert_eq!(outer_read.orientation(), Forward);
    assert_eq!(inner_read.orientation(), Reversed);
    // Each edge read back: its two end points (in its own start → end
    // direction) and the orientation the loop runs along it.
    let as_read = |bound: step_io::scene::Bound<'_>| {
        bound
            .oriented_edges()
            .map(|(edge, orientation)| {
                let xy = |v: Option<step_io::scene::Vertex<'_>>| {
                    let [x, y, _] = v.expect("vertex").point().expect("point").xyz();
                    [x, y]
                };
                (xy(edge.start()), xy(edge.end()), orientation)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(as_read(outer_read), outer);
    assert_eq!(as_read(inner_read), hole);
}

/// A cylinder of radius 2 between z = 0 and z = 5 without a seam edge: its
/// two rims, and the surface.
fn rims(b: &mut StepBuilder) -> ([EdgeCurveId; 2], SurfaceInput) {
    let at = |z| frame([0.0, 0.0, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let rim = [0.0, 5.0].map(|z| {
        let v = b.vertex([2.0, 0.0, z]).expect("vertex");
        b.edge(v, v, CurveInput::Circle(at(z), 2.0)).expect("rim")
    });
    (rim, SurfaceInput::Cylinder(at(0.0), 2.0))
}

/// A bound over one closed edge, told to be the outer one or not.
fn ring(edge: EdgeCurveId, outer: bool) -> FaceBoundInput {
    FaceBoundInput {
        outer,
        ..FaceBoundInput::inner(vec![(edge, Orientation::Forward)])
    }
}

#[test]
fn more_than_one_outer_bound_is_rejected() {
    let mut b = StepBuilder::new();
    let ([low, high], side) = rims(&mut b);
    for outer in [
        &[true, true][..],
        &[true, false, true],
        &[false, true, true],
        &[true, true, true],
    ] {
        let bounds = outer.iter().zip([low, high, low]);
        let err = b
            .face(
                side.clone(),
                Orientation::Forward,
                bounds.map(|(&o, e)| ring(e, o)).collect(),
            )
            .expect_err("several outer bounds");
        assert!(
            matches!(
                err,
                step_io::AuthorError::InvalidInput {
                    reason: "face with more than one outer bound"
                }
            ),
            "{outer:?}: {err}"
        );
    }
}

#[test]
fn a_face_may_have_no_outer_bound() {
    let mut b = StepBuilder::new();
    let part = b.part("tube");
    let ([low, high], side) = rims(&mut b);
    let face = b
        .face(
            side,
            Orientation::Forward,
            vec![ring(low, false), ring(high, false)],
        )
        .expect("face");
    b.solid(part, "tube", vec![face]).expect("solid");
    let (model, report) = read(common::text(&b.finish()).as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    let scene = model.scene();
    let face = scene.all_faces().next().expect("the face");
    let outer: Vec<bool> = face.bounds().map(|bound| bound.is_outer()).collect();
    assert_eq!(outer, [false, false]);
}

/// Each loop has one fault, but for the first, which has none.
#[test]
fn a_loop_that_does_not_close_is_rejected() {
    use Orientation::{Forward, Reversed};
    let mut b = StepBuilder::new();
    let corners = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let v = corners.map(|p| b.vertex(p).expect("vertex"));
    let beside = b.vertex(corners[1]).expect("a second vertex at a corner");
    let [ab, bc, cd, ac, ad, bc_beside] = [
        (v[0], v[1]),
        (v[1], v[2]),
        (v[2], v[3]),
        (v[0], v[2]),
        (v[0], v[3]),
        (beside, v[2]),
    ]
    .map(|(from, to)| b.edge(from, to, CurveInput::Line).expect("edge"));
    let mut face = |bounds| {
        let plane = frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        b.face(SurfaceInput::Plane(plane), Forward, bounds)
    };

    let closed = vec![(ab, Forward), (bc, Forward), (ac, Reversed)];
    face(vec![FaceBoundInput::outer(closed.clone())]).expect("a closed loop");

    let open = |what, edges| (what, vec![FaceBoundInput::outer(edges)]);
    for (what, bounds) in [
        open(
            "an edge left out",
            vec![(ab, Forward), (cd, Forward), (ad, Reversed)],
        ),
        open("no way back", vec![(ab, Forward), (bc, Forward)]),
        open(
            "one edge the other way",
            vec![(ab, Forward), (bc, Reversed), (ac, Reversed)],
        ),
        open(
            "two edges in the wrong order",
            vec![(ab, Forward), (cd, Forward), (bc, Forward), (ad, Reversed)],
        ),
        open(
            "two vertices at one place",
            vec![(ab, Forward), (bc_beside, Forward), (ac, Reversed)],
        ),
        open("one open edge", vec![(ab, Forward)]),
        (
            "an open loop after a closed one",
            vec![
                FaceBoundInput::outer(closed),
                FaceBoundInput::inner(vec![(cd, Forward)]),
            ],
        ),
    ] {
        let err = face(bounds).expect_err(what);
        assert!(
            matches!(
                err,
                step_io::AuthorError::InvalidInput {
                    reason: "loop whose edges do not meet at shared vertices"
                }
            ),
            "{what}: {err}"
        );
    }
}

/// The id of an edge no builder with fewer than eight edges holds.
fn edge_out_of_range() -> EdgeCurveId {
    let mut b = StepBuilder::new();
    let v = b.vertex([0.0; 3]).expect("vertex");
    let at = frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    (0..8)
        .map(|_| b.edge(v, v, CurveInput::Circle(at, 1.0)).expect("edge"))
        .last()
        .expect("eight edges")
}

#[test]
fn an_edge_out_of_range_in_a_loop_is_dangling() {
    let mut b = StepBuilder::new();
    let ([low, high], side) = rims(&mut b);
    let gone = edge_out_of_range();
    for edges in [&[gone][..], &[low, gone], &[low, high, gone]] {
        let edges = edges.iter().map(|&e| (e, Orientation::Forward)).collect();
        let bounds = vec![FaceBoundInput::outer(edges)];
        let err = b
            .face(side.clone(), Orientation::Forward, bounds)
            .expect_err("no such edge");
        assert_eq!(
            err,
            step_io::AuthorError::DanglingRef {
                entity: "EDGE_CURVE"
            }
        );
    }
}

/// Inputs refused as [`InvalidInput`](step_io::AuthorError::InvalidInput), and
/// a loop naming an edge that is not there, leave nothing in the file: it is
/// written as if they were never given.
#[test]
fn refused_faces_and_edges_leave_nothing_behind() {
    let write = |refuse: bool| {
        let mut b = StepBuilder::new();
        b.header_mut().time_stamp = "2026-01-01T00:00:00Z".to_owned();
        let part = b.part("tube");
        let ([low, high], side) = rims(&mut b);
        let v = b.vertex([2.0, 0.0, 9.0]).expect("vertex");
        if refuse {
            let at = frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let refused = |err: step_io::AuthorError| {
                assert!(
                    matches!(err, step_io::AuthorError::InvalidInput { .. }),
                    "{err}"
                );
            };
            // One fault to a call, so none hides another.
            let two = vec![ring(low, true), ring(high, true)];
            refused(b.face(side.clone(), Orientation::Forward, two).unwrap_err());
            let loop_of = |e| {
                let edges = vec![(low, Orientation::Forward), (e, Orientation::Forward)];
                vec![FaceBoundInput::outer(edges)]
            };
            let gap = loop_of(high);
            refused(b.face(side.clone(), Orientation::Forward, gap).unwrap_err());
            let gone = loop_of(edge_out_of_range());
            let err = b.face(side.clone(), Orientation::Forward, gone);
            assert!(matches!(err, Err(step_io::AuthorError::DanglingRef { .. })));
            let up = [0.0, 0.0, 1.0];
            for surface in [
                SurfaceInput::Cylinder(at, -1.0),
                SurfaceInput::Sphere(at, -1.0),
                SurfaceInput::Torus(at, -1.0, 2.0),
                SurfaceInput::Torus(at, 2.0, -1.0),
                SurfaceInput::Cone(at, -1.0, 0.5),
                SurfaceInput::LinearExtrusion(ProfileInput::Circle(at, -1.0), up),
                SurfaceInput::LinearExtrusion(ProfileInput::Ellipse(at, 1.0, -1.0), up),
                SurfaceInput::Revolution(ProfileInput::Circle(at, -1.0), [0.0; 3], up),
                SurfaceInput::Revolution(ProfileInput::Ellipse(at, -1.0, 1.0), [0.0; 3], up),
            ] {
                let one = vec![ring(low, true)];
                refused(b.face(surface, Orientation::Forward, one).unwrap_err());
            }
            for curve in [
                CurveInput::Circle(at, -1.0),
                CurveInput::Ellipse(at, -1.0, 1.0),
                CurveInput::Ellipse(at, 1.0, -1.0),
            ] {
                refused(b.edge(v, v, curve).unwrap_err());
            }
        }
        let bounds = vec![ring(low, false), ring(high, false)];
        let face = b.face(side, Orientation::Forward, bounds).expect("face");
        b.solid(part, "tube", vec![face]).expect("solid");
        common::text(&b.finish())
    };
    assert_eq!(write(true), write(false));
}

#[test]
fn empty_bounds_and_faces_are_rejected() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");

    let err = b
        .face(
            SurfaceInput::Plane(frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])),
            Orientation::Forward,
            vec![],
        )
        .expect_err("a face without bounds is schema-invalid");
    assert!(matches!(
        err,
        step_io::AuthorError::Cardinality {
            entity: "ADVANCED_FACE",
            attribute: "bounds",
            ..
        }
    ));

    let err = b
        .face(
            SurfaceInput::Plane(frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])),
            Orientation::Forward,
            vec![FaceBoundInput::outer(vec![])],
        )
        .expect_err("a loop without edges is schema-invalid");
    assert!(matches!(
        err,
        step_io::AuthorError::Cardinality {
            entity: "EDGE_LOOP",
            attribute: "edge_list",
            ..
        }
    ));

    let err = b
        .solid(part, "empty", vec![])
        .expect_err("a shell without faces is schema-invalid");
    assert!(matches!(
        err,
        step_io::AuthorError::Cardinality {
            entity: "CLOSED_SHELL",
            attribute: "cfs_faces",
            ..
        }
    ));
}

#[test]
fn a_face_given_twice_to_a_solid_is_refused() {
    let mut b = StepBuilder::new();
    let part = b.part("cube");
    let mut faces = box_faces(&mut b, [0.0; 3], 1.0, false);
    faces.push(faces[0]);
    assert_eq!(
        b.solid(part, "cube body", faces),
        Err(step_io::AuthorError::RepeatedElement {
            entity: "CLOSED_SHELL",
            attribute: "cfs_faces",
        })
    );
}

#[test]
fn void_solid_round_trips_and_reads_back() {
    let mut b = StepBuilder::new();
    let part = b.part("hollow block");

    // Outer 10-unit box with a 4-unit cubic cavity centred inside it. The
    // cavity is built as an ordinary outward box (normals toward the
    // surrounding material), so it is declared `TowardMaterial` and step-io
    // reverses it into the void.
    let outer = box_faces(&mut b, [0.0, 0.0, 0.0], 10.0, false);
    let cavity = box_faces(&mut b, [3.0, 3.0, 3.0], 4.0, false);
    b.solid_with_voids(
        part,
        "hollow body",
        outer,
        vec![cavity],
        VoidShellNormals::TowardMaterial,
    )
    .expect("void solid");

    let text = common::text(&b.finish());
    assert!(
        text.contains("BREP_WITH_VOIDS"),
        "output should carry a BREP_WITH_VOIDS"
    );
    // TowardMaterial faces are reversed into the void: the oriented shell is `.F.`.
    assert!(
        text.lines()
            .any(|l| l.contains("ORIENTED_CLOSED_SHELL") && l.contains(".F.")),
        "TowardMaterial should reverse the void shell (.F.)"
    );

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    // Promotion: a void solid still writes an ABSR, not a plain SR.
    assert_eq!(
        model
            .all::<step_io::model::AdvancedBrepShapeRepresentation>()
            .len(),
        1
    );
    assert_eq!(model.all::<step_io::model::ShapeRepresentation>().len(), 0);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids.len(), 1, "the void solid surfaces in all_solids");
    let solid = solids[0];
    assert!(matches!(solid.key(), EntityKey::BrepWithVoids(_)));

    // Outer shell = 6 faces, used as it is; one cavity, also 6 faces, which the
    // solid uses reversed (the `.F.` written above).
    assert_eq!(solid.faces().count(), 6);
    let (outer, outer_use) = solid.outer().expect("the outer shell");
    assert_eq!(outer_use, Orientation::Forward);
    assert_eq!(outer.faces().count(), 6);
    let voids: Vec<_> = solid.voids().collect();
    assert_eq!(voids.len(), 1);
    let (cavity, cavity_use) = voids[0];
    assert_eq!(cavity_use, Orientation::Reversed);
    assert_eq!(cavity.faces().count(), 6);
    assert_ne!(cavity.key(), outer.key());

    // Every face round-trips back to this solid.
    for face in solid.faces() {
        assert_eq!(face.solid().expect("owning solid").key(), solid.key());
    }
    for face in cavity.faces() {
        assert_eq!(face.solid().expect("owning solid").key(), solid.key());
    }

    // The part's definition surfaces the void solid too.
    let def = scene
        .all_product_definitions()
        .next()
        .expect("a product definition");
    let product_solids: Vec<_> = def.solids().collect();
    assert_eq!(product_solids.len(), 1);
    assert!(matches!(
        product_solids[0].key(),
        EntityKey::BrepWithVoids(_)
    ));
}

#[test]
fn void_shell_away_from_material_emits_t() {
    let mut b = StepBuilder::new();
    let part = b.part("hollow block");

    // The cavity is authored the way a kernel hands one back: a reversed shell
    // whose normals point into the void (away from the material), so it is
    // declared `AwayFromMaterial` and step-io keeps it as authored.
    let outer = box_faces(&mut b, [0.0, 0.0, 0.0], 10.0, false);
    let cavity = box_faces(&mut b, [3.0, 3.0, 3.0], 4.0, true);
    b.solid_with_voids(
        part,
        "hollow body",
        outer,
        vec![cavity],
        VoidShellNormals::AwayFromMaterial,
    )
    .expect("void solid");

    let text = common::text(&b.finish());
    // As-authored: the oriented shell is `.T.`, and no void shell is reversed.
    assert!(
        text.lines()
            .any(|l| l.contains("ORIENTED_CLOSED_SHELL") && l.contains(".T.")),
        "AwayFromMaterial should keep the void shell as authored (.T.)"
    );
    assert!(
        !text
            .lines()
            .any(|l| l.contains("ORIENTED_CLOSED_SHELL") && l.contains(".F.")),
        "no void shell should be reversed"
    );

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    let scene = model.scene();
    let solid = scene.all_solids().next().expect("the void solid");
    assert!(matches!(solid.key(), EntityKey::BrepWithVoids(_)));
    let voids: Vec<_> = solid.voids().collect();
    assert_eq!(voids.len(), 1);
    let (cavity, cavity_use) = voids[0];
    assert_eq!(cavity_use, Orientation::Forward, "kept as authored");
    assert_eq!(cavity.faces().count(), 6);
}

#[test]
fn manifold_and_void_solids_coexist_in_all_solids() {
    let mut b = StepBuilder::new();
    let solid_part = b.part("solid block");
    let plain = box_faces(&mut b, [0.0, 0.0, 0.0], 5.0, false);
    b.solid(solid_part, "plain body", plain).expect("solid");

    let void_part = b.part("hollow block");
    let outer = box_faces(&mut b, [0.0, 0.0, 0.0], 10.0, false);
    let cavity = box_faces(&mut b, [3.0, 3.0, 3.0], 4.0, false);
    b.solid_with_voids(
        void_part,
        "hollow body",
        outer,
        vec![cavity],
        VoidShellNormals::TowardMaterial,
    )
    .expect("void solid");

    let text = common::text(&b.finish());
    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids.len(), 2, "both solids surface");
    assert_eq!(
        solids
            .iter()
            .filter(|s| matches!(s.key(), EntityKey::ManifoldSolidBrep(_)))
            .count(),
        1
    );
    assert_eq!(
        solids
            .iter()
            .filter(|s| matches!(s.key(), EntityKey::BrepWithVoids(_)))
            .count(),
        1
    );
}

#[test]
fn non_finite_coordinates_are_rejected() {
    let mut b = StepBuilder::new();
    let err = b
        .vertex([f64::NAN, f64::INFINITY, 1.0])
        .expect_err("Part 21 cannot write NaN");
    assert!(matches!(
        err,
        step_io::AuthorError::NonFiniteReal {
            entity: "CARTESIAN_POINT",
            ..
        }
    ));
}

/// A part's box written as a solid, then re-labelled as a surface model: its
/// closed shell under a `SHELL_BASED_SURFACE_MODEL` in a manifold surface
/// representation — or the same faces in an open shell.
fn surface_model_text(open: bool) -> String {
    let mut b = StepBuilder::new();
    let part = b.part("skin");
    let faces = box_faces(&mut b, [0.0, 0.0, 0.0], 2.0, false);
    b.solid(part, "sheet body", faces).expect("solid");
    let text = common::text(&b.finish());
    let line = text
        .lines()
        .find(|l| l.contains(" = MANIFOLD_SOLID_BREP("))
        .expect("the solid")
        .to_owned();
    let (head, shell) = line.rsplit_once(',').expect("outer shell ref");
    let model = format!(
        "{},({}));",
        head.replace("MANIFOLD_SOLID_BREP", "SHELL_BASED_SURFACE_MODEL"),
        shell.trim_end_matches(");")
    );
    let text = text.replace(&line, &model).replace(
        "ADVANCED_BREP_SHAPE_REPRESENTATION(",
        "MANIFOLD_SURFACE_SHAPE_REPRESENTATION(",
    );
    if open {
        text.replace(" = CLOSED_SHELL(", " = OPEN_SHELL(")
    } else {
        text
    }
}

#[test]
fn a_surface_model_lists_its_shells_and_reaches_its_part() {
    for open in [false, true] {
        let text = surface_model_text(open);
        let (model, report) = read(text.as_bytes()).expect("re-read");
        assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
        let scene = model.scene();
        assert_eq!(scene.all_solids().count(), 0);

        let models: Vec<_> = scene.all_surface_models().collect();
        assert_eq!(models.len(), 1);
        let sm = models[0];
        assert_eq!(sm.name(), "sheet body");
        let shells: Vec<_> = sm.shells().collect();
        assert_eq!(shells.len(), 1);
        let (shell, shell_use) = shells[0];
        assert_eq!(shell_use, Orientation::Forward);
        assert_eq!(shell.is_closed(), !open);
        assert_eq!(sm.faces().count(), 6);

        // Back from a face to its shell and surface model; no solid.
        let face = sm.faces().next().expect("a face");
        assert_eq!(face.shell().expect("its shell").key(), shell.key());
        assert_eq!(
            shell.surface_model().expect("its surface model").key(),
            sm.key()
        );
        assert!(shell.solid().is_none());
        assert!(face.solid().is_none());

        // The part reaches it through its manifold surface representation.
        let def = scene.all_product_definitions().next().expect("the part");
        let reached: Vec<_> = def.surface_models().map(|s| s.key()).collect();
        assert_eq!(reached, [sm.key()]);
        assert_eq!(def.solids().count(), 0);
        assert!(sm.color().is_none() && shell.color().is_none());
        assert!(scene.warnings().is_empty(), "{:?}", scene.warnings());
    }
}

/// A closed shell used reversed by a surface model, through an
/// `ORIENTED_CLOSED_SHELL(.F.)`.
#[test]
fn a_surface_model_reports_a_reversed_shell() {
    let text = surface_model_text(false);
    let shell_line = text
        .lines()
        .find(|l| l.contains(" = CLOSED_SHELL("))
        .expect("the shell")
        .to_owned();
    let shell_id = shell_line.split(' ').next().expect("its id").to_owned();
    let wrapped = text.replacen(&format!("({shell_id}))"), "(#999999))", 1);
    let wrapped = wrapped.replace(
        &shell_line,
        &format!("{shell_line}\n#999999 = ORIENTED_CLOSED_SHELL('',*,{shell_id},.F.);"),
    );
    let (model, report) = read(wrapped.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    let scene = model.scene();
    let sm = scene
        .all_surface_models()
        .next()
        .expect("the surface model");
    let (shell, shell_use) = sm.shells().next().expect("its shell");
    assert_eq!(shell_use, Orientation::Reversed);
    assert!(shell.is_closed());
    assert_eq!(
        shell.surface_model().expect("through the wrapper").key(),
        sm.key()
    );
}
