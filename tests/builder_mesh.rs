//! Display-mesh authoring through `StepBuilder::mesh`: a plain vertex array
//! with index triangles round-trips exactly through the read side's
//! Mesh/MeshGroup (including the 1-based strip winding encoding), with the
//! group linked back to the b-rep solid it tessellates. Beside a solid, the
//! meshes' representation is marked as an alternative shape representation.

mod common;

use step_io::build::{
    CurveInput, FaceBoundInput, Frame, MeshInput, MeshNormalsInput, SurfaceInput, VoidShellNormals,
};
use step_io::model as m;
use step_io::model::{NameAttribute, NameAttributeSelectRef, RepresentationRef};
use step_io::scene::MeshNormals;
use step_io::{Orientation, StepBuilder, StepModel, read};

fn frame(origin: [f64; 3], axis: [f64; 3], ref_dir: [f64; 3]) -> Frame {
    Frame {
        origin,
        axis,
        ref_dir,
    }
}

/// How many `NAME_ATTRIBUTE`s the model holds, after checking that each marks
/// the binding of a tessellated representation as an alternative shape
/// representation.
fn alternative_marks(model: &StepModel) -> usize {
    let marks = model.all::<NameAttribute>();
    let n = marks.len();
    for (_, mark) in marks {
        assert_eq!(
            model.text(mark.attribute_value),
            "alternative shape representation"
        );
        let NameAttributeSelectRef::ShapeDefinitionRepresentation(binding) = mark.named_item else {
            panic!("mark names {:?}", mark.named_item);
        };
        assert!(matches!(
            model[binding].used_representation,
            RepresentationRef::TessellatedShapeRepresentation(_)
        ));
    }
    n
}

/// A quad split into two triangles, as a kernel tessellation would hand it
/// over: vertex array + 0-based index triangles + per-vertex normals.
fn quad_mesh() -> MeshInput {
    MeshInput {
        points: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        normals: MeshNormalsInput::PerVertex(vec![[0.0, 0.0, 1.0]; 4]),
    }
}

#[test]
fn mesh_round_trips_with_solid_back_link() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");

    // A minimal b-rep solid (single planar face) for the mesh to link to.
    let v0 = b.vertex([0.0, 0.0, 0.0]).expect("v0");
    let v1 = b.vertex([1.0, 0.0, 0.0]).expect("v1");
    let v2 = b.vertex([1.0, 1.0, 0.0]).expect("v2");
    let e0 = b.edge(v0, v1, CurveInput::Line).expect("e0");
    let e1 = b.edge(v1, v2, CurveInput::Line).expect("e1");
    let e2 = b.edge(v2, v0, CurveInput::Line).expect("e2");
    let face = b
        .face(
            SurfaceInput::Plane(frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])),
            Orientation::Forward,
            vec![FaceBoundInput::outer(vec![
                (e0, Orientation::Forward),
                (e1, Orientation::Forward),
                (e2, Orientation::Forward),
            ])],
        )
        .expect("face");
    let body = b.solid(part, "plate body", vec![face]).expect("solid");

    let input = quad_mesh();
    b.mesh(part, "plate mesh", &input, Some(body.into()))
        .expect("mesh");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    assert_eq!(
        model
            .all::<step_io::model::TessellatedShapeRepresentation>()
            .len(),
        1
    );
    assert_eq!(
        model
            .all::<step_io::model::ShapeDefinitionRepresentation>()
            .len(),
        2,
        "shape SDR + mesh SDR"
    );
    assert_eq!(alternative_marks(&model), 1);

    let scene = model.scene();
    let groups: Vec<_> = scene.all_mesh_groups().collect();
    assert_eq!(groups.len(), 1);
    let meshes: Vec<_> = groups[0].meshes().collect();
    assert_eq!(meshes.len(), 1);

    // Exact symmetry: points and 0-based triangles come back as fed, which
    // also pins the 1-based strip winding encoding.
    assert_eq!(meshes[0].points(), input.points);
    assert_eq!(meshes[0].triangles(), input.triangles);
    match meshes[0].normals() {
        MeshNormals::PerVertex(rows) => assert_eq!(rows, vec![[0.0, 0.0, 1.0]; 4]),
        other => panic!("expected per-vertex normals, got {other:?}"),
    }

    // The group links back to the b-rep solid it tessellates.
    let linked = groups[0].solid().expect("solid back-link");
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids.len(), 1);
    assert_eq!(linked.key(), solids[0].key());
}

#[test]
fn mesh_links_back_to_void_solid() {
    let mut b = StepBuilder::new();
    let part = b.part("hollow");

    // Minimal void solid: one-face outer shell + one-face void shell.
    let mut tri = |z: f64| {
        let v0 = b.vertex([0.0, 0.0, z]).expect("v0");
        let v1 = b.vertex([1.0, 0.0, z]).expect("v1");
        let v2 = b.vertex([1.0, 1.0, z]).expect("v2");
        let e0 = b.edge(v0, v1, CurveInput::Line).expect("e0");
        let e1 = b.edge(v1, v2, CurveInput::Line).expect("e1");
        let e2 = b.edge(v2, v0, CurveInput::Line).expect("e2");
        b.face(
            SurfaceInput::Plane(frame([0.0, 0.0, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])),
            Orientation::Forward,
            vec![FaceBoundInput::outer(vec![
                (e0, Orientation::Forward),
                (e1, Orientation::Forward),
                (e2, Orientation::Forward),
            ])],
        )
        .expect("face")
    };
    let outer = tri(0.0);
    let cavity = tri(0.5);
    let body = b
        .solid_with_voids(
            part,
            "hollow body",
            vec![outer],
            vec![vec![cavity]],
            VoidShellNormals::AwayFromMaterial,
        )
        .expect("void solid");

    b.mesh(part, "hollow mesh", &quad_mesh(), Some(body.into()))
        .expect("mesh");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    assert_eq!(alternative_marks(&model), 1);

    let scene = model.scene();
    let groups: Vec<_> = scene.all_mesh_groups().collect();
    assert_eq!(groups.len(), 1);
    let linked = groups[0].solid().expect("solid back-link");
    assert!(matches!(linked.key(), step_io::EntityKey::BrepWithVoids(_)));
}

#[test]
fn standalone_mesh_with_uniform_normals() {
    let mut b = StepBuilder::new();
    let part = b.part("panel");
    b.mesh(
        part,
        "panel mesh",
        &MeshInput {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            normals: MeshNormalsInput::Uniform([0.0, 0.0, 1.0]),
        },
        None,
    )
    .expect("mesh");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    // Without a solid the meshes are the part's only shape, not an alternative.
    assert_eq!(alternative_marks(&model), 0);

    let scene = model.scene();
    let groups: Vec<_> = scene.all_mesh_groups().collect();
    assert_eq!(groups.len(), 1);
    assert!(groups[0].solid().is_none(), "no b-rep link");
    let meshes: Vec<_> = groups[0].meshes().collect();
    assert_eq!(meshes[0].triangles(), vec![[0, 1, 2]]);
    assert!(matches!(
        meshes[0].normals(),
        MeshNormals::Uniform([0.0, 0.0, 1.0])
    ));
}

#[test]
fn meshes_that_break_the_standard_are_rejected() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let past_points = MeshInput {
        triangles: vec![[0, 1, 4]],
        ..quad_mesh()
    };
    let no_triangles = MeshInput {
        triangles: vec![],
        ..quad_mesh()
    };
    let short_normals = MeshInput {
        normals: MeshNormalsInput::PerVertex(vec![[0.0, 0.0, 1.0]; 3]),
        ..quad_mesh()
    };
    for (what, mesh) in [
        ("an index past the points", past_points),
        ("no triangles", no_triangles),
        ("too few normals", short_normals),
    ] {
        let err = b.mesh(part, "m", &mesh, None).expect_err(what);
        assert!(
            matches!(err, step_io::AuthorError::InvalidInput { .. }),
            "{what}: {err}"
        );
    }
}

/// The items of a shape representation a placement relates.
fn items(
    model: &m::StepModel,
    rep: &m::RepresentationOrRepresentationReferenceRef,
) -> Vec<m::RepresentationItemRef> {
    use m::RepresentationOrRepresentationReferenceRef as Rep;
    match rep {
        Rep::TessellatedShapeRepresentation(i) => model[*i].items.clone(),
        Rep::ShapeRepresentation(i) => model[*i].items.clone(),
        other => panic!("{other:?}"),
    }
}

/// A part with meshes only has its tessellated representation for its one
/// shape, and is placed, and has parts placed in it, through that. A part
/// without a shape keeps the plain representation.
#[test]
fn a_mesh_only_part_is_placed_through_its_tessellated_representation() {
    let mut b = StepBuilder::new();
    let [assembly, holder, pin] = ["assembly", "holder", "pin"].map(|n| b.part(n));
    for part in [holder, pin] {
        b.mesh(part, "mesh", &quad_mesh(), None).expect("mesh");
    }
    let at = |x: f64| frame([x, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    b.place(assembly, holder, at(3.0)).expect("place");
    b.place(holder, pin, at(5.0)).expect("place");
    let written = b.finish();
    let model = written.model();
    assert_eq!(model.all::<m::ShapeDefinitionRepresentation>().len(), 3);
    assert_eq!(model.all::<m::TessellatedShapeRepresentation>().len(), 2);
    assert_eq!(model.all::<m::ShapeRepresentation>().len(), 1);
    assert_eq!(alternative_marks(model), 0);

    // Each placement: its child and parent representation, each holding the
    // item the transformation names of it.
    let mut parents = Vec::new();
    for (_, c) in model.all::<m::ComplexEntity>() {
        let (mut reps, mut operator) = (None, None);
        for p in &c.parts {
            match p {
                m::PartialEntity::RepresentationRelationship { rep_1, rep_2, .. } => {
                    reps = Some((rep_1, rep_2));
                }
                m::PartialEntity::RepresentationRelationshipWithTransformation {
                    transformation_operator: m::TransformationRef::ItemDefinedTransformation(t),
                } => operator = Some(&model[*t]),
                _ => {}
            }
        }
        let Some((child, parent)) = reps else {
            continue;
        };
        let t = operator.expect("a transformation");
        assert!(items(model, child).contains(&t.transform_item_1));
        assert!(items(model, parent).contains(&t.transform_item_2));
        assert!(matches!(
            child,
            m::RepresentationOrRepresentationReferenceRef::TessellatedShapeRepresentation(_)
        ));
        parents.push(parent.clone());
    }
    parents.sort_by_key(|p| {
        matches!(
            p,
            m::RepresentationOrRepresentationReferenceRef::TessellatedShapeRepresentation(_)
        )
    });
    assert!(
        matches!(
            parents[..],
            [
                m::RepresentationOrRepresentationReferenceRef::ShapeRepresentation(_),
                m::RepresentationOrRepresentationReferenceRef::TessellatedShapeRepresentation(_)
            ]
        ),
        "{parents:?}"
    );

    let (model, report) = read(common::text(&written).as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    let scene = model.scene();
    assert_eq!(scene.all_mesh_groups().count(), 2);
    let mut def = scene.root_definitions().next().expect("a root");
    for x in [3.0, 5.0] {
        let placed = def.occurrences().next().expect("an occurrence");
        let matrix = placed.transform().and_then(|t| t.matrix()).expect("matrix");
        assert_eq!(matrix[0], [1.0, 0.0, 0.0, x]);
        def = placed.definition().expect("a definition");
    }
}
