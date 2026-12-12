//! `StepModel::attributes`: each entity's attributes by declaring entity and
//! name, with values as the record holds them.

use step_io::model::{
    self as m, Axis2Placement3dId, BSplineCurveForm, CartesianPointId, CircleId, ComplexEntityId,
    Logical, Value,
};
use step_io::{Ap242Author, EntityKey, StepModel, read};

const HEADER: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
FILE_NAME('','',(''),(''),'','','');\n\
FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 3 1 4 }'));\n\
ENDSEC;\nDATA;\n";
const FOOTER: &str = "ENDSEC;\nEND-ISO-10303-21;\n";

fn model(body: &str) -> StepModel {
    let src = format!("{HEADER}{body}{FOOTER}");
    let (model, rep) = read(src.as_bytes()).expect("read");
    assert!(rep.dropped.is_empty(), "{:?}", rep.dropped);
    assert!(rep.normalized.is_empty(), "{:?}", rep.normalized);
    model
}

/// (entity, name, value) of each attribute of `key`.
fn attrs(model: &StepModel, key: EntityKey) -> Vec<(&'static str, &'static str, Value<'_>)> {
    model
        .attributes(key)
        .into_iter()
        .map(|a| (a.entity, a.name, a.value))
        .collect()
}

/// The entities `v` references, in order.
fn entities(v: &Value<'_>, out: &mut Vec<EntityKey>) {
    match v {
        Value::Entity(k) => out.push(*k),
        Value::Typed(_, v) => entities(v, out),
        Value::List(vs) => vs.iter().for_each(|v| entities(v, out)),
        _ => {}
    }
}

/// Every entity's attributes reference what `references` lists, in order.
fn references_agree(model: &StepModel) {
    for key in model.keys() {
        let mut found = Vec::new();
        for a in model.attributes(key) {
            entities(&a.value, &mut found);
        }
        assert_eq!(found, model.references(key), "{key:?}");
    }
}

#[test]
fn a_simple_entity_lists_inherited_attributes_first() {
    let m = model(
        "#1=CARTESIAN_POINT('p',(1.0,2.0,3.0));\n\
#2=AXIS2_PLACEMENT_3D('',#1,$,$);\n\
#3=CIRCLE('c',#2,2.5);\n",
    );
    assert_eq!(
        attrs(&m, EntityKey::Circle(CircleId(0))),
        [
            ("REPRESENTATION_ITEM", "name", Value::Text("c")),
            (
                "CONIC",
                "position",
                Value::Entity(EntityKey::Axis2Placement3d(Axis2Placement3dId(0)))
            ),
            ("CIRCLE", "radius", Value::Real(2.5)),
        ]
    );
    assert_eq!(
        attrs(&m, EntityKey::Axis2Placement3d(Axis2Placement3dId(0))),
        [
            ("REPRESENTATION_ITEM", "name", Value::Text("")),
            (
                "PLACEMENT",
                "location",
                Value::Entity(EntityKey::CartesianPoint(CartesianPointId(0)))
            ),
            ("AXIS2_PLACEMENT_3D", "axis", Value::Unset),
            ("AXIS2_PLACEMENT_3D", "ref_direction", Value::Unset),
        ]
    );
    assert_eq!(
        attrs(&m, EntityKey::CartesianPoint(CartesianPointId(0))),
        [
            ("REPRESENTATION_ITEM", "name", Value::Text("p")),
            (
                "CARTESIAN_POINT",
                "coordinates",
                Value::List(vec![Value::Real(1.0), Value::Real(2.0), Value::Real(3.0)])
            ),
        ]
    );
    references_agree(&m);
}

#[test]
fn two_attributes_of_one_name_keep_their_entities() {
    let m = model(
        "#1=DOCUMENT_TYPE('geometry');\n\
#2=DOCUMENT_FILE('id','n1','d1',#1,'n2','d2');\n",
    );
    let key = m
        .keys()
        .find(|k| matches!(k, EntityKey::DocumentFile(_)))
        .unwrap();
    let got: Vec<(&str, &str, Value<'_>)> = attrs(&m, key)
        .into_iter()
        .filter(|(_, _, v)| matches!(v, Value::Text(_)))
        .collect();
    assert_eq!(
        got,
        [
            ("DOCUMENT", "id", Value::Text("id")),
            ("DOCUMENT", "name", Value::Text("n1")),
            ("DOCUMENT", "description", Value::Text("d1")),
            ("CHARACTERIZED_OBJECT", "name", Value::Text("n2")),
            ("CHARACTERIZED_OBJECT", "description", Value::Text("d2")),
        ]
    );
    references_agree(&m);
}

#[test]
fn a_complex_instance_lists_its_parts_attributes() {
    let m = model(
        "#1=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));\n\
#2=MEASURE_REPRESENTATION_ITEM('len',LENGTH_MEASURE(2.),#1);\n",
    );
    let unit = EntityKey::ComplexEntity(ComplexEntityId(0));
    assert_eq!(
        attrs(&m, unit),
        [
            ("NAMED_UNIT", "dimensions", Value::Derived),
            ("SI_UNIT", "prefix", Value::Enum("MILLI")),
            ("SI_UNIT", "name", Value::Enum("METRE")),
        ]
    );
    let item = m
        .keys()
        .find(|k| matches!(k, EntityKey::MeasureRepresentationItem(_)))
        .unwrap();
    assert_eq!(
        attrs(&m, item),
        [
            ("REPRESENTATION_ITEM", "name", Value::Text("len")),
            (
                "MEASURE_WITH_UNIT",
                "value_component",
                Value::Typed("LENGTH_MEASURE", Box::new(Value::Real(2.0)))
            ),
            ("MEASURE_WITH_UNIT", "unit_component", Value::Entity(unit)),
        ]
    );
    references_agree(&m);
}

#[test]
fn selects_enumerations_and_logicals() {
    let m = model(
        "#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,0.,0.));\n\
#3=DIRECTION('',(1.,0.,0.));\n\
#4=VECTOR('',#3,1.);\n\
#5=LINE('',#1,#4);\n\
#6=TRIMMED_CURVE('',#5,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(1.)),.T.,.PARAMETER.);\n\
#7=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2),.POLYLINE_FORM.,.F.,.U.,(2,2),(0.,1.),.UNSPECIFIED.);\n",
    );
    let trimmed = m
        .keys()
        .find(|k| matches!(k, EntityKey::TrimmedCurve(_)))
        .unwrap();
    let parameter = |x: f64| {
        Value::List(vec![Value::Typed(
            "PARAMETER_VALUE",
            Box::new(Value::Real(x)),
        )])
    };
    let got = attrs(&m, trimmed);
    assert_eq!(got[2], ("TRIMMED_CURVE", "trim_1", parameter(0.0)));
    assert_eq!(got[3], ("TRIMMED_CURVE", "trim_2", parameter(1.0)));
    assert_eq!(
        got[4],
        ("TRIMMED_CURVE", "sense_agreement", Value::Boolean(true))
    );
    assert_eq!(
        got[5],
        (
            "TRIMMED_CURVE",
            "master_representation",
            Value::Enum("PARAMETER")
        )
    );

    let spline = m
        .keys()
        .find(|k| matches!(k, EntityKey::BSplineCurveWithKnots(_)))
        .unwrap();
    let got = attrs(&m, spline);
    let named = |name: &str| got.iter().find(|a| a.1 == name).unwrap().2.clone();
    assert_eq!(named("curve_form"), Value::Enum("POLYLINE_FORM"));
    assert_eq!(named("closed_curve"), Value::Logical(Logical::False));
    assert_eq!(named("self_intersect"), Value::Logical(Logical::Unknown));
    assert_eq!(
        named("knot_multiplicities"),
        Value::List(vec![Value::Integer(2), Value::Integer(2)])
    );
    assert_eq!(named("knot_spec"), Value::Enum("UNSPECIFIED"));
    references_agree(&m);
}

#[test]
fn a_key_out_of_range_has_no_attributes() {
    let m = model("#1=CARTESIAN_POINT('',(0.,0.,0.));\n");
    assert_eq!(m.attributes(EntityKey::Circle(CircleId(0))), []);
    assert_eq!(
        m.attributes(EntityKey::CartesianPoint(CartesianPointId(1))),
        []
    );
}

#[test]
fn enumeration_items_are_named_as_written() {
    assert_eq!(BSplineCurveForm::PolylineForm.name(), "POLYLINE_FORM");
    assert_eq!(Logical::Unknown.name(), "U");
}

#[test]
fn a_select_value_keeps_its_type_whatever_its_form() {
    let m = model(
        "#1=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));\n\
#2=MEASURE_REPRESENTATION_ITEM('n',COUNT_MEASURE(3),#1);\n\
#3=PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)));\n",
    );
    let item = m
        .keys()
        .find(|k| matches!(k, EntityKey::MeasureRepresentationItem(_)))
        .unwrap();
    assert_eq!(
        attrs(&m, item)[1],
        (
            "MEASURE_WITH_UNIT",
            "value_component",
            Value::Typed("COUNT_MEASURE", Box::new(Value::Integer(3)))
        )
    );
    let styles = m
        .keys()
        .find(|k| matches!(k, EntityKey::PresentationStyleAssignment(_)))
        .unwrap();
    assert_eq!(
        attrs(&m, styles),
        [(
            "PRESENTATION_STYLE_ASSIGNMENT",
            "styles",
            Value::List(vec![Value::Typed(
                "NULL_STYLE",
                Box::new(Value::Enum("NULL"))
            )])
        )]
    );
    references_agree(&m);
}

/// An edge between two points, and the oriented edge on it.
const EDGE: &str = "#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
#2=CARTESIAN_POINT('',(1.,0.,0.));\n\
#3=VERTEX_POINT('',#1);\n#4=VERTEX_POINT('',#2);\n\
#5=DIRECTION('',(1.,0.,0.));\n#6=VECTOR('',#5,1.);\n#7=LINE('',#1,#6);\n\
#8=EDGE_CURVE('',#3,#4,#7,.T.);\n#9=ORIENTED_EDGE('o',*,*,#8,.F.);\n";

/// The attributes of the one oriented edge of `m`.
fn oriented_edge(m: &StepModel) -> Vec<(&'static str, &'static str, Value<'_>)> {
    let key = m
        .keys()
        .find(|k| matches!(k, EntityKey::OrientedEdge(_)))
        .unwrap();
    attrs(m, key)
}

/// The oriented edge's attributes, its edge being `edge`.
fn expected_edge(edge: EntityKey) -> Vec<(&'static str, &'static str, Value<'static>)> {
    vec![
        ("REPRESENTATION_ITEM", "name", Value::Text("o")),
        ("EDGE", "edge_start", Value::Derived),
        ("EDGE", "edge_end", Value::Derived),
        ("ORIENTED_EDGE", "edge_element", Value::Entity(edge)),
        ("ORIENTED_EDGE", "orientation", Value::Boolean(false)),
    ]
}

#[test]
fn a_simple_entity_lists_an_attribute_it_derives() {
    let m = model(EDGE);
    let edge = m
        .keys()
        .find(|k| matches!(k, EntityKey::EdgeCurve(_)))
        .unwrap();
    assert_eq!(oriented_edge(&m), expected_edge(edge));
    references_agree(&m);
}

#[test]
fn a_part_beside_a_deriving_part_lists_it_derived() {
    let m = model(
        "#1=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#2))\
REPRESENTATION_CONTEXT('',''));\n\
#2=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
#3=CARTESIAN_POINT('',(0.,0.,0.));\n\
#4=(CHARACTERIZED_OBJECT(*,*)CHARACTERIZED_REPRESENTATION()DRAUGHTING_MODEL()\
REPRESENTATION('r',(#3),#1));\n\
#5=SHAPE_REPRESENTATION('s',(#3),#1);\n\
#6=(CHARACTERIZED_ITEM_WITHIN_REPRESENTATION(#3,#5)CHARACTERIZED_OBJECT('n',$)\
FEATURE_DEFINITION());\n",
    );
    let complexes: Vec<_> = m
        .keys()
        .filter(|k| matches!(k, EntityKey::ComplexEntity(_)))
        .map(|k| attrs(&m, k))
        .collect();
    // The description is OPTIONAL: `*` beside a part that derives it, else
    // `$`; the name, required, is `*` beside such a part.
    let objects: Vec<Vec<Value<'_>>> = complexes
        .iter()
        .map(|a| {
            a.iter()
                .filter(|x| x.0 == "CHARACTERIZED_OBJECT")
                .map(|x| x.2.clone())
                .collect::<Vec<_>>()
        })
        .filter(|o| !o.is_empty())
        .collect();
    assert_eq!(
        objects,
        [
            vec![Value::Derived, Value::Derived],
            vec![Value::Text("n"), Value::Unset],
        ]
    );
    references_agree(&m);
}

#[test]
fn a_list_of_lists_is_nested() {
    let m = model(
        "#1=CARTESIAN_POINT('',(0.,0.,0.));\n#2=CARTESIAN_POINT('',(1.,0.,0.));\n\
#3=CARTESIAN_POINT('',(0.,1.,0.));\n#4=CARTESIAN_POINT('',(1.,1.,0.));\n\
#5=B_SPLINE_SURFACE_WITH_KNOTS('',1,1,((#1,#2),(#3,#4)),.UNSPECIFIED.,.F.,.F.,.F.,\
(2,2),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.);\n",
    );
    let surface = m
        .keys()
        .find(|k| matches!(k, EntityKey::BSplineSurfaceWithKnots(_)))
        .unwrap();
    let point = |i| Value::Entity(EntityKey::CartesianPoint(CartesianPointId(i)));
    let got = attrs(&m, surface);
    assert_eq!(
        got[3],
        (
            "B_SPLINE_SURFACE",
            "control_points_list",
            Value::List(vec![
                Value::List(vec![point(0), point(1)]),
                Value::List(vec![point(2), point(3)]),
            ])
        )
    );
    references_agree(&m);
}

#[test]
fn an_authored_model_lists_its_attributes_alike() {
    let mut a = Ap242Author::new();
    let reals = |v: &[f64]| m::Reals3::from_slice(v).unwrap();
    let p0 = a.add_cartesian_point("", reals(&[0.0, 0.0, 0.0])).unwrap();
    let p1 = a.add_cartesian_point("", reals(&[1.0, 0.0, 0.0])).unwrap();
    let v0 = a
        .add_vertex_point("", m::PointRef::CartesianPoint(p0))
        .unwrap();
    let v1 = a
        .add_vertex_point("", m::PointRef::CartesianPoint(p1))
        .unwrap();
    let d = a.add_direction("", reals(&[1.0, 0.0, 0.0])).unwrap();
    let v = a
        .add_vector("", m::DirectionRef::Direction(d), 1.0)
        .unwrap();
    let line = a
        .add_line(
            "",
            m::CartesianPointRef::CartesianPoint(p0),
            m::VectorRef::Vector(v),
        )
        .unwrap();
    let edge = a
        .add_edge_curve(
            "",
            m::VertexRef::VertexPoint(v0),
            m::VertexRef::VertexPoint(v1),
            m::CurveRef::Line(line),
            true,
        )
        .unwrap();
    a.add_oriented_edge(
        "o",
        m::Ap242OrientedEdgeEdgeElementRef::EdgeCurve(edge),
        false,
    )
    .unwrap();
    let unit = a
        .add_complex(vec![
            m::PartialEntity::LengthUnit,
            m::PartialEntity::NamedUnit { dimensions: None },
            m::PartialEntity::SiUnit {
                prefix: None,
                name: m::SiUnitName::Metre,
            },
        ])
        .unwrap();
    let authored = a.finish();
    let model = authored.model();
    assert_eq!(
        oriented_edge(model),
        expected_edge(EntityKey::EdgeCurve(edge))
    );
    assert_eq!(
        attrs(model, EntityKey::ComplexEntity(unit)),
        [
            ("NAMED_UNIT", "dimensions", Value::Derived),
            ("SI_UNIT", "prefix", Value::Unset),
            ("SI_UNIT", "name", Value::Enum("METRE")),
        ]
    );
    references_agree(model);
}
