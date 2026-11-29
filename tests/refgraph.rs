//! `RefGraph` (reverse-reference index) spike: a `CARTESIAN_POINT` referenced by a
//! `LINE` (via `pnt`) and a `VERTEX_POINT` (via `vertex_geometry`) should report
//! both as its referrers — built mechanically over every entity type.

use step_io::EntityKey;
use step_io::model::{CartesianPointId, LineId, PolylineId};
use step_io::read;

const HEADER: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
FILE_NAME('','',(''),(''),'','','');\n\
FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 3 1 4 }'));\n\
ENDSEC;\nDATA;\n";
const FOOTER: &str = "ENDSEC;\nEND-ISO-10303-21;\n";

const BODY: &str = "\
#1=CARTESIAN_POINT('',(0.0,0.0,0.0));\n\
#2=DIRECTION('',(1.0,0.0,0.0));\n\
#3=VECTOR('',#2,1.0);\n\
#4=LINE('',#1,#3);\n\
#5=VERTEX_POINT('',#1);\n";

#[test]
fn reverse_index_reports_referrers() {
    let src = format!("{HEADER}{BODY}{FOOTER}");
    let (model, _rep) = read(src.as_bytes()).expect("read");

    // The lone cartesian point is arena index 0.
    let cp = EntityKey::CartesianPoint(CartesianPointId(0));
    let graph = model.ref_graph();
    let refs = graph.referrers(cp);

    assert!(
        refs.iter().any(|a| matches!(a, EntityKey::Line(_))),
        "LINE.pnt references the point: {refs:?}"
    );
    assert!(
        refs.iter().any(|a| matches!(a, EntityKey::VertexPoint(_))),
        "VERTEX_POINT.vertex_geometry references the point: {refs:?}"
    );

    // An unreferenced entity has no referrers (the line is a leaf here).
    // (Sanity: a target with no referrers returns an empty slice.)
    assert!(
        graph
            .referrers(EntityKey::CartesianPoint(CartesianPointId(999)))
            .is_empty(),
        "out-of-range / unreferenced target yields empty"
    );
}

#[test]
fn referrers_come_in_keys_order_with_repeats() {
    let body = "\
#1=CARTESIAN_POINT('',(0.0,0.0,0.0));\n\
#2=CARTESIAN_POINT('',(1.0,0.0,0.0));\n\
#3=DIRECTION('',(1.0,0.0,0.0));\n\
#4=VECTOR('',#3,1.0);\n\
#5=VERTEX_POINT('',#1);\n\
#6=LINE('',#1,#4);\n\
#7=POLYLINE('',(#1,#2,#1));\n";
    let src = format!("{HEADER}{body}{FOOTER}");
    let (model, rep) = read(src.as_bytes()).expect("read");
    assert!(rep.dropped.is_empty(), "{:?}", rep.dropped);
    let graph = model.ref_graph();

    // In `keys()` order: kind by kind (LINE, POLYLINE, VERTEX_POINT), each in
    // file order; a polyline that lists the point twice references it twice.
    let first = EntityKey::CartesianPoint(CartesianPointId(0));
    let names: Vec<String> = graph
        .referrers(first)
        .iter()
        .map(|k| format!("{k:?}"))
        .collect();
    assert_eq!(
        names,
        [
            "Line(LineId(0))",
            "Polyline(PolylineId(0))",
            "Polyline(PolylineId(0))",
            "VertexPoint(VertexPointId(0))"
        ]
    );

    // Referenced by nobody, though in range: the line and the polyline.
    assert_eq!(graph.referrers(EntityKey::Line(LineId(0))), []);
    assert_eq!(graph.referrers(EntityKey::Polyline(PolylineId(0))), []);
}

/// Every kind of reference a model holds: plain, repeated, in a nested list,
/// through a SELECT and a named aggregate in one, beside a derived and an
/// unset attribute, and in the parts of a complex instance.
const MIXED: &str = "\
#1=CARTESIAN_POINT('',(0.0,0.0,0.0));\n\
#2=CARTESIAN_POINT('',(1.0,0.0,0.0));\n\
#3=DIRECTION('',(0.0,0.0,1.0));\n\
#4=VECTOR('',#3,1.0);\n\
#5=LINE('',#1,#4);\n\
#6=POLYLINE('',(#1,#2,#1));\n\
#7=AXIS2_PLACEMENT_3D('',#1,#3,$);\n\
#8=VERTEX_POINT('',#1);\n\
#9=VERTEX_POINT('',#2);\n\
#10=EDGE_CURVE('',#8,#9,#5,.T.);\n\
#11=ORIENTED_EDGE('',*,*,#10,.T.);\n\
#12=COMPOUND_REPRESENTATION_ITEM('c',SET_REPRESENTATION_ITEM((#1,#2)));\n\
#13=B_SPLINE_SURFACE_WITH_KNOTS('',1,1,((#1,#2),(#2,#1)),.UNSPECIFIED.,.F.,.F.,.F.,(2,2),(2,2),(0.0,1.0),(0.0,1.0),.UNSPECIFIED.);\n\
#20=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
#21=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\n\
#22=(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT());\n\
#23=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#20,'distance_accuracy_value','');\n\
#24=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#23))GLOBAL_UNIT_ASSIGNED_CONTEXT((#20,#21,#22))REPRESENTATION_CONTEXT('',''));\n";

fn read_mixed() -> step_io::StepModel {
    let src = format!("{HEADER}{MIXED}{FOOTER}");
    let (model, rep) = read(src.as_bytes()).expect("read");
    assert!(rep.dropped.is_empty(), "{:?}", rep.dropped);
    model
}

fn debug(keys: &[EntityKey]) -> Vec<String> {
    keys.iter().map(|k| format!("{k:?}")).collect()
}

#[test]
fn keys_list_every_entity_kind_by_kind() {
    let body = "\
#1=CARTESIAN_POINT('',(0.0,0.0,0.0));\n\
#2=CARTESIAN_POINT('',(1.0,0.0,0.0));\n\
#3=DIRECTION('',(1.0,0.0,0.0));\n\
#4=VECTOR('',#3,1.0);\n\
#5=LINE('',#1,#4);\n\
#6=POLYLINE('',(#1,#2,#1));\n\
#7=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n";
    let src = format!("{HEADER}{body}{FOOTER}");
    let (model, rep) = read(src.as_bytes()).expect("read");
    assert!(rep.dropped.is_empty(), "{:?}", rep.dropped);

    let keys: Vec<EntityKey> = model.keys().collect();
    assert_eq!(
        debug(&keys),
        [
            "CartesianPoint(CartesianPointId(0))",
            "CartesianPoint(CartesianPointId(1))",
            "Direction(DirectionId(0))",
            "Line(LineId(0))",
            "Polyline(PolylineId(0))",
            "Vector(VectorId(0))",
            "ComplexEntity(ComplexEntityId(0))",
        ]
    );

    let mut it = model.keys();
    assert_eq!(it.len(), 7);
    it.next();
    assert_eq!(it.len(), 6);
    it.by_ref().for_each(drop);
    assert_eq!(it.len(), 0);
    assert_eq!(it.next(), None);
    assert_eq!(it.next(), None);

    assert_eq!(step_io::StepModel::default().keys().len(), 0);
}

#[test]
fn references_follow_attribute_order() {
    use step_io::model::{
        Axis2Placement3dId, BSplineSurfaceWithKnotsId, CompoundRepresentationItemId,
        OrientedEdgeId, UncertaintyMeasureWithUnitId,
    };
    let model = read_mixed();
    let refs = |key| debug(&model.references(key));

    assert_eq!(
        refs(EntityKey::Line(LineId(0))),
        ["CartesianPoint(CartesianPointId(0))", "Vector(VectorId(0))"]
    );
    assert_eq!(
        refs(EntityKey::Polyline(PolylineId(0))),
        [
            "CartesianPoint(CartesianPointId(0))",
            "CartesianPoint(CartesianPointId(1))",
            "CartesianPoint(CartesianPointId(0))"
        ]
    );
    // The unset ref_direction references nothing.
    assert_eq!(
        refs(EntityKey::Axis2Placement3d(Axis2Placement3dId(0))),
        [
            "CartesianPoint(CartesianPointId(0))",
            "Direction(DirectionId(0))"
        ]
    );
    // The derived edge_start and edge_end are not held.
    assert_eq!(
        refs(EntityKey::OrientedEdge(OrientedEdgeId(0))),
        ["EdgeCurve(EdgeCurveId(0))"]
    );
    // Through a SELECT holding a named aggregate.
    assert_eq!(
        refs(EntityKey::CompoundRepresentationItem(
            CompoundRepresentationItemId(0)
        )),
        [
            "CartesianPoint(CartesianPointId(0))",
            "CartesianPoint(CartesianPointId(1))"
        ]
    );
    // A list of lists, row by row.
    assert_eq!(
        refs(EntityKey::BSplineSurfaceWithKnots(
            BSplineSurfaceWithKnotsId(0)
        )),
        [
            "CartesianPoint(CartesianPointId(0))",
            "CartesianPoint(CartesianPointId(1))",
            "CartesianPoint(CartesianPointId(1))",
            "CartesianPoint(CartesianPointId(0))"
        ]
    );
    assert_eq!(
        refs(EntityKey::UncertaintyMeasureWithUnit(
            UncertaintyMeasureWithUnitId(0)
        )),
        ["ComplexEntity(ComplexEntityId(0))"]
    );
    // A complex instance, part by part: the uncertainty, then the units.
    assert_eq!(
        refs(EntityKey::ComplexEntity(step_io::model::ComplexEntityId(3))),
        [
            "UncertaintyMeasureWithUnit(UncertaintyMeasureWithUnitId(0))",
            "ComplexEntity(ComplexEntityId(0))",
            "ComplexEntity(ComplexEntityId(1))",
            "ComplexEntity(ComplexEntityId(2))"
        ]
    );
    // A unit references nothing.
    assert_eq!(
        refs(EntityKey::ComplexEntity(step_io::model::ComplexEntityId(0))),
        [] as [&str; 0]
    );
}

#[test]
fn references_out_of_range_are_empty() {
    let model = read_mixed();
    assert_eq!(model.references(EntityKey::Line(LineId(1))), []);
    assert_eq!(
        step_io::StepModel::default().references(EntityKey::Line(LineId(0))),
        []
    );
}

#[test]
fn keys_and_references_agree_with_referrers() {
    let model = read_mixed();
    let graph = model.ref_graph();
    let keys: Vec<EntityKey> = model.keys().collect();
    assert_eq!(keys.len(), 18);
    for &target in &keys {
        let expected: Vec<EntityKey> = keys
            .iter()
            .flat_map(|&k| {
                let n = model.references(k).iter().filter(|&&t| t == target).count();
                std::iter::repeat_n(k, n)
            })
            .collect();
        assert_eq!(graph.referrers(target), expected, "{target:?}");
    }
}

#[test]
fn partial_entity_names_its_type() {
    use step_io::model::ComplexEntity;
    let model = read_mixed();
    let names: Vec<Vec<&str>> = model
        .all::<ComplexEntity>()
        .map(|(_, c)| {
            c.parts
                .iter()
                .map(step_io::model::PartialEntity::keyword)
                .collect()
        })
        .collect();
    assert_eq!(
        names,
        [
            vec!["LENGTH_UNIT", "NAMED_UNIT", "SI_UNIT"],
            vec!["NAMED_UNIT", "PLANE_ANGLE_UNIT", "SI_UNIT"],
            vec!["NAMED_UNIT", "SI_UNIT", "SOLID_ANGLE_UNIT"],
            vec![
                "GEOMETRIC_REPRESENTATION_CONTEXT",
                "GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT",
                "GLOBAL_UNIT_ASSIGNED_CONTEXT",
                "REPRESENTATION_CONTEXT"
            ],
        ]
    );
}
