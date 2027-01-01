//! A number is taken by its declared type wherever it stands: an attribute,
//! a list's element, a typed value, an attribute a complex part beside
//! narrows. An integer for a REAL or a NUMBER, both written as a real (Part
//! 21, 12.1.1.7), is the real and an integral real for an INTEGER the
//! integer, each noted once per attribute; a fractional real or one past the
//! 64-bit range for an INTEGER drops the entity. A NUMBER redeclared INTEGER
//! is the integer, written as a real too (12.2.8): an integer there is noted,
//! a real is not.

use step_io::model::Value;
use step_io::{DropKind, Report, StepModel, read};

const HEADER: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
FILE_NAME('','',(''),(''),'','','');\n\
FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 4 1 4 }'));\n\
ENDSEC;\nDATA;\n";
const FOOTER: &str = "ENDSEC;\nEND-ISO-10303-21;\n";

const INT_TO_REAL: &str = "integer converted to real number";
const REAL_TO_INT: &str = "real converted to integer";
const INT_FOR_NUMBER: &str = "integer accepted where Part 21 writes a real";
const DUPLICATE: &str = "duplicate set element removed";
const TAGGED: &str = "untyped value tagged with its type";

fn read_body(body: &str) -> (StepModel, Report) {
    read(format!("{HEADER}{body}{FOOTER}").as_bytes()).expect("source parses")
}

/// The notes of instance `#id`, in order.
fn notes(r: &Report, id: u64) -> Vec<&'static str> {
    r.normalized
        .iter()
        .filter(|(i, _)| *i == id)
        .map(|(_, n)| *n)
        .collect()
}

/// The kind and detail `#id` was dropped with.
fn dropped(r: &Report, id: u64) -> Option<(DropKind, String)> {
    r.dropped
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, d)| (d.kind.clone(), d.detail.clone()))
}

/// The value of attribute `ENTITY.name` of the one entity holding it.
fn value<'m>(model: &'m StepModel, attribute: &str) -> Value<'m> {
    let (entity, name) = attribute.split_once('.').expect("ENTITY.name");
    let mut found: Vec<Value<'m>> = model
        .keys()
        .flat_map(|k| model.attributes(k))
        .filter(|a| a.entity == entity && a.name == name)
        .map(|a| a.value)
        .collect();
    assert_eq!(found.len(), 1, "{attribute}");
    found.pop().expect("one")
}

fn real(r: f64) -> Value<'static> {
    Value::Real(r)
}

fn typed<'m>(name: &'m str, v: Value<'m>) -> Value<'m> {
    Value::Typed(name, Box::new(v))
}

fn list(v: Vec<Value<'_>>) -> Value<'_> {
    Value::List(v)
}

const UNIT: &str = "#2=(NAMED_UNIT(*)RATIO_UNIT()SI_UNIT($,.METRE.));\n";

const LINE: &str = "#2=CARTESIAN_POINT('',(0.,0.,0.));\n\
#3=CARTESIAN_POINT('',(1.,0.,0.));\n\
#4=DIRECTION('',(1.,0.,0.));\n\
#5=VECTOR('',#4,1.);\n\
#6=LINE('',#2,#5);\n";

const POINTS: &str = "#2=CARTESIAN_POINT('',(0.,0.,0.));\n#3=CARTESIAN_POINT('',(1.,0.,0.));\n";

/// A top-level attribute, as before: one note per attribute.
#[test]
fn a_top_level_number_is_taken_by_its_type() {
    let (m, r) = read_body(
        "#1=CIRCLE('',#2,2);\n#2=AXIS2_PLACEMENT_3D('',#3,$,$);\n\
         #3=CARTESIAN_POINT('',(0.,0.,0.));\n",
    );
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(value(&m, "CIRCLE.radius"), real(2.0));

    let (_, r) = read_body("#1=DIMENSIONAL_EXPONENTS(1,0,0,0,0,0,0);\n");
    assert_eq!(notes(&r, 1), [INT_TO_REAL; 7]);
}

/// The elements of a list, nested or not: one note for the attribute.
#[test]
fn a_list_element_is_taken_by_its_type() {
    let (m, r) = read_body("#1=CARTESIAN_POINT('',(0,1,2.));\n");
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "CARTESIAN_POINT.coordinates"),
        list(vec![real(0.0), real(1.0), real(2.0)])
    );

    let (m, r) = read_body("#1=COORDINATES_LIST('',2,((0,1,2.),(3.,4.,5)));\n");
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "COORDINATES_LIST.position_coords"),
        list(vec![
            list(vec![real(0.0), real(1.0), real(2.0)]),
            list(vec![real(3.0), real(4.0), real(5.0)]),
        ])
    );

    // A list of lists of INTEGERs: one note for the attribute.
    let (m, r) = read_body(
        "#1=COMPLEX_TRIANGULATED_FACE('',#2,3,(),$,(),((1,2.,3),(3.,2,1)),());\n\
         #2=COORDINATES_LIST('',3,((0.,0.,0.),(1.,0.,0.),(0.,1.,0.)));\n",
    );
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [REAL_TO_INT]);
    let ints = |v: [i64; 3]| list(v.into_iter().map(Value::Integer).collect());
    assert_eq!(
        value(&m, "COMPLEX_TRIANGULATED_FACE.triangle_strips"),
        list(vec![ints([1, 2, 3]), ints([3, 2, 1])])
    );

    let curve = |mults: &str| {
        format!(
            "#1=B_SPLINE_CURVE_WITH_KNOTS('',1,(#2,#3),.UNSPECIFIED.,.F.,.F.,({mults}),(0,1.),.UNSPECIFIED.);\n{POINTS}"
        )
    };
    let (m, r) = read_body(&curve("2.,2"));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [REAL_TO_INT, INT_TO_REAL]);
    assert_eq!(
        value(&m, "B_SPLINE_CURVE_WITH_KNOTS.knot_multiplicities"),
        list(vec![Value::Integer(2), Value::Integer(2)])
    );

    // A conversion is noted even when the attribute then drops the entity.
    let (_, r) = read_body(&curve("1.,2.5"));
    assert_eq!(notes(&r, 1), [REAL_TO_INT]);
    assert_eq!(
        dropped(&r, 1),
        Some((
            DropKind::NonstandardValue,
            "integer field has a fractional value".into()
        ))
    );
    let (_, r) = read_body(&curve("1.E19,2"));
    assert_eq!(
        dropped(&r, 1),
        Some((
            DropKind::NonstandardValue,
            "integer field value out of range".into()
        ))
    );
}

/// A REAL past the 64-bit range for an INTEGER drops the entity; the range
/// is `-2^63 <= r < 2^63`. `i64::MAX` written as a real is read as the
/// nearest real, `2^63`, so it drops too; `-2^63 - 1` is read as `-2^63`
/// and kept, the next real below it drops.
#[test]
fn an_integer_past_the_64_bit_range_drops_the_entity() {
    let curve = |degree: &str| {
        format!("#1=B_SPLINE_CURVE('',{degree},(#2,#3),.UNSPECIFIED.,.F.,.F.);\n{POINTS}")
    };
    for degree in [
        "1.E19",
        "9223372036854775808.",
        "9223372036854775807.",
        "-1.E19",
        "-9223372036854777856.",
    ] {
        let (_, r) = read_body(&curve(degree));
        assert_eq!(
            dropped(&r, 1),
            Some((
                DropKind::NonstandardValue,
                "integer field value out of range".into()
            )),
            "{degree}"
        );
    }
    for degree in ["-9223372036854775808.", "-9223372036854775809."] {
        let (m, r) = read_body(&curve(degree));
        assert!(r.dropped.is_empty(), "{degree}: {:?}", r.dropped);
        assert_eq!(notes(&r, 1), [REAL_TO_INT], "{degree}");
        assert_eq!(
            value(&m, "B_SPLINE_CURVE.degree"),
            Value::Integer(i64::MIN),
            "{degree}"
        );
    }

    let (_, r) = read_body(&curve("1.5"));
    assert_eq!(
        dropped(&r, 1),
        Some((
            DropKind::NonstandardValue,
            "integer field has a fractional value".into()
        ))
    );
}

/// A typed value by its type: an integer of a REAL measure is the real, in
/// a simple entity and in a complex one, as is one of a NUMBER measure and a
/// bare one of a SELECT of both.
#[test]
fn a_typed_value_is_taken_by_its_type() {
    let (m, r) = read_body(&format!(
        "#1=MEASURE_WITH_UNIT(RATIO_MEASURE(17),#2);\n{UNIT}"
    ));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "MEASURE_WITH_UNIT.value_component"),
        typed("RATIO_MEASURE", real(17.0))
    );

    let (m, r) = read_body(&format!(
        "#1=(MEASURE_REPRESENTATION_ITEM()MEASURE_WITH_UNIT(RATIO_MEASURE(17),#2)\
         RATIO_MEASURE_WITH_UNIT()REPRESENTATION_ITEM('n'));\n{UNIT}"
    ));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "MEASURE_WITH_UNIT.value_component"),
        typed("RATIO_MEASURE", real(17.0))
    );

    for (written, note) in [("17", vec![INT_TO_REAL]), ("17.", vec![])] {
        let (m, r) = read_body(&format!(
            "#1=MEASURE_WITH_UNIT(COUNT_MEASURE({written}),#2);\n{UNIT}"
        ));
        assert!(r.dropped.is_empty(), "{:?}", r.dropped);
        assert_eq!(notes(&r, 1), note, "{written}");
        assert_eq!(
            value(&m, "MEASURE_WITH_UNIT.value_component"),
            typed("COUNT_MEASURE", real(17.0))
        );

        let (m, r) = read_body(&format!("#1=MEASURE_WITH_UNIT({written},#2);\n{UNIT}"));
        assert!(r.dropped.is_empty(), "{:?}", r.dropped);
        assert_eq!(notes(&r, 1), note, "{written}");
        assert_eq!(value(&m, "MEASURE_WITH_UNIT.value_component"), real(17.0));
    }
}

/// Every entity with a measure and both parts with one, the measure
/// written `v`: the attribute holding it and the file's body.
fn measures(v: &str) -> Vec<(&'static str, String)> {
    let (with_unit, item) = (
        "MEASURE_WITH_UNIT.value_component",
        "VALUE_REPRESENTATION_ITEM.value_component",
    );
    let mut bodies: Vec<_> = [
        "LENGTH_MEASURE_WITH_UNIT",
        "MASS_MEASURE_WITH_UNIT",
        "MEASURE_WITH_UNIT",
        "PLANE_ANGLE_MEASURE_WITH_UNIT",
        "POSITIVE_LENGTH_MEASURE_WITH_UNIT",
        "POSITIVE_PLANE_ANGLE_MEASURE_WITH_UNIT",
        "RATIO_MEASURE_WITH_UNIT",
    ]
    .iter()
    .map(|e| (with_unit, format!("#1={e}({v},#2);\n{UNIT}")))
    .collect();
    let qualified = "QUALIFIED_REPRESENTATION_ITEM((#3))REPRESENTATION_ITEM('')";
    bodies.extend([
        (
            with_unit,
            format!("#1=UNCERTAINTY_MEASURE_WITH_UNIT({v},#2,'n','');\n{UNIT}"),
        ),
        (
            with_unit,
            format!("#1=MEASURE_REPRESENTATION_ITEM('n',{v},#2);\n{UNIT}"),
        ),
        (item, format!("#1=VALUE_REPRESENTATION_ITEM('n',{v});\n")),
        (
            with_unit,
            format!(
                "#1=(MEASURE_REPRESENTATION_ITEM()MEASURE_WITH_UNIT({v},#2){qualified});\n\
                 #3=PRECISION_QUALIFIER(2);\n{UNIT}"
            ),
        ),
        (
            item,
            format!(
                "#1=({qualified}VALUE_REPRESENTATION_ITEM({v}));\n#3=PRECISION_QUALIFIER(2);\n"
            ),
        ),
    ]);
    bodies
}

/// A measure given as text is held as the string it is, an empty one too,
/// with no note.
#[test]
fn a_measure_given_as_text_is_read() {
    for text in ["thin", "it's", ""] {
        let written = format!("DESCRIPTIVE_MEASURE('{}')", text.replace('\'', "''"));
        for (attribute, body) in measures(&written) {
            let (m, r) = read_body(&body);
            assert!(r.dropped.is_empty(), "{body}: {:?}", r.dropped);
            assert!(r.normalized.is_empty(), "{body}: {:?}", r.normalized);
            assert!(r.kept_nonstandard.is_empty(), "{body}");
            assert_eq!(
                value(&m, attribute),
                typed("DESCRIPTIVE_MEASURE", Value::Text(text)),
                "{body}"
            );
        }
    }
}

/// A measure's type holds its kind of value only: a string for a REAL or a
/// NUMBER type, anything else for a string type and a string without a type
/// drop the entity.
#[test]
fn a_measure_of_another_kind_than_its_type_drops_its_entity() {
    for (written, said) in [
        ("RATIO_MEASURE('x')", "RATIO_MEASURE holds String(\"x\")"),
        ("COUNT_MEASURE('x')", "COUNT_MEASURE holds String(\"x\")"),
        (
            "DESCRIPTIVE_MEASURE(1.)",
            "DESCRIPTIVE_MEASURE holds Real(1.0)",
        ),
        (
            "DESCRIPTIVE_MEASURE(1)",
            "DESCRIPTIVE_MEASURE holds Integer(1)",
        ),
        ("DESCRIPTIVE_MEASURE($)", "DESCRIPTIVE_MEASURE holds Unset"),
        (
            "DESCRIPTIVE_MEASURE(.T.)",
            "DESCRIPTIVE_MEASURE holds Enum(\"T\")",
        ),
        ("'x'", "expected measure_value, got String(\"x\")"),
    ] {
        for (attribute, body) in measures(written) {
            // A subtype's own name, for an attribute it inherits.
            let name = attribute.split_once('.').expect("ENTITY.name").1;
            let (_, r) = read_body(&body);
            let (kind, detail) = dropped(&r, 1).unwrap_or_else(|| panic!("kept: {body}"));
            assert_eq!(kind, DropKind::Unclassified, "{body}");
            assert!(detail.ends_with(&format!(".{name}: {said}")), "{detail}");
        }
    }
}

/// The detail an entity is dropped with for `name`, no member of the SELECT
/// `attribute` declares.
fn no_member(attribute: &str, name: &str) -> (DropKind, String) {
    (
        DropKind::Unclassified,
        format!("{attribute}: {name} is no member of its SELECT"),
    )
}

/// A SELECT's value given a type that is no member of it in any edition
/// drops its entity, whatever the value: a type the schema does not have, one
/// it has elsewhere, in a simple entity, a complex part or a list.
#[test]
fn a_typed_value_outside_the_select_drops_its_entity() {
    let attribute = "MEASURE_WITH_UNIT.value_component";
    for (value, name) in [
        ("FOO_MEASURE(1.)", "FOO_MEASURE"),
        ("FOO_MEASURE(1)", "FOO_MEASURE"),
        ("LABEL(1.)", "LABEL"),
        ("LABEL('x')", "LABEL"),
        ("U_DIRECTION_COUNT(3)", "U_DIRECTION_COUNT"),
        ("U_DIRECTION_COUNT(3.)", "U_DIRECTION_COUNT"),
    ] {
        for body in [
            format!("#1=MEASURE_WITH_UNIT({value},#2);\n{UNIT}"),
            format!(
                "#1=(MEASURE_REPRESENTATION_ITEM()MEASURE_WITH_UNIT({value},#2)\
                 QUALIFIED_REPRESENTATION_ITEM((#3))REPRESENTATION_ITEM(''));\n\
                 #3=PRECISION_QUALIFIER(2);\n{UNIT}"
            ),
        ] {
            let (_, r) = read_body(&body);
            assert_eq!(dropped(&r, 1), Some(no_member(attribute, name)), "{body}");
        }
    }
    let (m, r) = read_body(
        "#1=EXTERNAL_SOURCE(LABEL('x'));\n#2=EXTERNAL_SOURCE(FOO('x'));\n\
         #3=EXTERNAL_SOURCE(MESSAGE('x'));\n",
    );
    let source = "EXTERNAL_SOURCE.source_id";
    assert_eq!(dropped(&r, 1), Some(no_member(source, "LABEL")));
    assert_eq!(dropped(&r, 2), Some(no_member(source, "FOO")));
    assert_eq!(value(&m, source), typed("MESSAGE", Value::Text("x")));

    // A member in one edition is one whatever `FILE_SCHEMA` names: AP203
    // edition 1 has no acceleration.
    let src = format!("{HEADER}#1=MEASURE_WITH_UNIT(ACCELERATION_MEASURE(1.),#2);\n{UNIT}{FOOTER}");
    let old = src.replace(
        "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 4 1 4 }",
        "CONFIG_CONTROL_DESIGN",
    );
    assert_ne!(src, old);
    let (m, r) = read(old.as_bytes()).expect("source parses");
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(
        value(&m, attribute),
        typed("ACCELERATION_MEASURE", real(1.0))
    );

    // A number an INTEGER type cannot hold is found first.
    for (written, detail) in [
        ("2.5", "integer field has a fractional value"),
        ("1.E19", "integer field value out of range"),
    ] {
        let (_, r) = read_body(&format!(
            "#1=MEASURE_WITH_UNIT(U_DIRECTION_COUNT({written}),#2);\n{UNIT}"
        ));
        assert_eq!(
            dropped(&r, 1),
            Some((DropKind::NonstandardValue, detail.into())),
            "{written}"
        );
    }
}

/// Direction counts: an integral real is the integer, a fractional one
/// drops the entity, typed or bare (both members are INTEGERs).
#[test]
fn a_direction_count_is_an_integer() {
    let style = |counts: &str| {
        format!("#1=SURFACE_STYLE_PARAMETER_LINE(#2,({counts}));\n#2=CURVE_STYLE('',$,$,$);\n")
    };
    let (m, r) = read_body(&style("U_DIRECTION_COUNT(3.),V_DIRECTION_COUNT(4)"));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [REAL_TO_INT]);
    assert_eq!(
        value(&m, "SURFACE_STYLE_PARAMETER_LINE.direction_counts"),
        list(vec![
            typed("U_DIRECTION_COUNT", Value::Integer(3)),
            typed("V_DIRECTION_COUNT", Value::Integer(4)),
        ])
    );

    // Equal once both are integers: a SET's repeat.
    let (m, r) = read_body(&style("U_DIRECTION_COUNT(3),U_DIRECTION_COUNT(3.)"));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [REAL_TO_INT, DUPLICATE]);
    assert_eq!(
        value(&m, "SURFACE_STYLE_PARAMETER_LINE.direction_counts"),
        list(vec![typed("U_DIRECTION_COUNT", Value::Integer(3))])
    );

    let (_, r) = read_body(&style("U_DIRECTION_COUNT(2.5),V_DIRECTION_COUNT(4)"));
    assert_eq!(
        dropped(&r, 1),
        Some((
            DropKind::NonstandardValue,
            "integer field has a fractional value".into()
        ))
    );
    for (bare, note) in [("3.", vec![REAL_TO_INT]), ("3", vec![])] {
        let (m, r) = read_body(&style(&format!("{bare},V_DIRECTION_COUNT(4)")));
        assert!(r.dropped.is_empty(), "{bare}: {:?}", r.dropped);
        assert_eq!(notes(&r, 1), note, "{bare}");
        assert_eq!(
            value(&m, "SURFACE_STYLE_PARAMETER_LINE.direction_counts"),
            list(vec![
                Value::Integer(3),
                typed("V_DIRECTION_COUNT", Value::Integer(4)),
            ]),
            "{bare}"
        );
    }
    let (_, r) = read_body(&style("3.5,V_DIRECTION_COUNT(4)"));
    assert_eq!(
        dropped(&r, 1),
        Some((
            DropKind::NonstandardValue,
            "integer field has a fractional value".into()
        ))
    );

    // A type outside the SELECT, whatever it holds.
    for (count, name, note) in [
        ("COUNT_MEASURE(3)", "COUNT_MEASURE", vec![INT_TO_REAL]),
        ("COUNT_MEASURE(3.)", "COUNT_MEASURE", vec![]),
        ("LENGTH_MEASURE(3)", "LENGTH_MEASURE", vec![INT_TO_REAL]),
        ("LENGTH_MEASURE(3.)", "LENGTH_MEASURE", vec![]),
    ] {
        let (_, r) = read_body(&style(&format!("{count},V_DIRECTION_COUNT(4)")));
        assert_eq!(notes(&r, 1), note, "{count}");
        let attribute = "SURFACE_STYLE_PARAMETER_LINE.direction_counts";
        assert_eq!(dropped(&r, 1), Some(no_member(attribute, name)), "{count}");
    }
}

/// Box characteristics: every member is a REAL, so a bare integer is the
/// real; a SET's repeat is found after conversion.
#[test]
fn a_box_characteristic_is_a_real() {
    let text = |chars: &str| {
        format!(
            "#1=TEXT_STYLE_WITH_BOX_CHARACTERISTICS('',#2,({chars}));\n\
             #2=TEXT_STYLE_FOR_DEFINED_FONT(#3);\n#3=DRAUGHTING_PRE_DEFINED_COLOUR('black');\n"
        )
    };
    let (m, r) = read_body(&text("1,BOX_WIDTH(2.)"));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "TEXT_STYLE_WITH_BOX_CHARACTERISTICS.characteristics"),
        list(vec![real(1.0), typed("BOX_WIDTH", real(2.0))])
    );

    let (m, r) = read_body(&text("BOX_HEIGHT(1),BOX_HEIGHT(1.)"));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL, DUPLICATE]);
    assert_eq!(
        value(&m, "TEXT_STYLE_WITH_BOX_CHARACTERISTICS.characteristics"),
        list(vec![typed("BOX_HEIGHT", real(1.0))])
    );
}

/// A SET of measures: equal once taken by their type.
#[test]
fn a_set_s_repeat_is_found_after_conversion() {
    let (m, r) = read_body(
        "#1=APPROXIMATION_TOLERANCE_PARAMETER((CURVE_TOLERANCE_PARAMETER(1),\
         CURVE_TOLERANCE_PARAMETER(1.)));\n",
    );
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL, DUPLICATE]);
    assert_eq!(
        value(&m, "APPROXIMATION_TOLERANCE_PARAMETER.tolerances"),
        list(vec![typed("CURVE_TOLERANCE_PARAMETER", real(1.0))])
    );
}

/// Tolerances: every member is a REAL, so a bare integer is the real.
#[test]
fn a_tolerance_is_a_real() {
    let (m, r) = read_body("#1=APPROXIMATION_TOLERANCE_PARAMETER((1));\n");
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "APPROXIMATION_TOLERANCE_PARAMETER.tolerances"),
        list(vec![real(1.0)])
    );
}

/// A SELECT of entities and one number (a trim, a curve width): its typed
/// value by its type, a bare one typed first.
#[test]
fn a_number_beside_entities_is_taken_by_its_type() {
    let (m, r) = read_body(&format!(
        "#1=TRIMMED_CURVE('',#6,(PARAMETER_VALUE(0),#2),(1,#3),.T.,.PARAMETER.);\n{LINE}"
    ));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL, TAGGED, INT_TO_REAL]);
    let Value::List(trim) = value(&m, "TRIMMED_CURVE.trim_1") else {
        panic!("a list")
    };
    assert_eq!(trim[0], typed("PARAMETER_VALUE", real(0.0)));
    let Value::List(trim) = value(&m, "TRIMMED_CURVE.trim_2") else {
        panic!("a list")
    };
    assert_eq!(trim[0], typed("PARAMETER_VALUE", real(1.0)));

    // Repeats once typed and converted.
    let (m, r) = read_body(&format!(
        "#1=TRIMMED_CURVE('',#6,(PARAMETER_VALUE(1),1.),\
         (PARAMETER_VALUE(1),PARAMETER_VALUE(1.)),.T.,.PARAMETER.);\n{LINE}"
    ));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(
        notes(&r, 1),
        [TAGGED, INT_TO_REAL, DUPLICATE, INT_TO_REAL, DUPLICATE]
    );
    for trim in ["TRIMMED_CURVE.trim_1", "TRIMMED_CURVE.trim_2"] {
        assert_eq!(
            value(&m, trim),
            list(vec![typed("PARAMETER_VALUE", real(1.0))]),
            "{trim}"
        );
    }

    let (m, r) = read_body("#1=CURVE_STYLE('',$,POSITIVE_LENGTH_MEASURE(2),$);\n");
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "CURVE_STYLE.curve_width"),
        typed("POSITIVE_LENGTH_MEASURE", real(2.0))
    );

    let (m, r) = read_body(
        "#1=POINT_STYLE('',MARKER_TYPE(.DOT.),POSITIVE_LENGTH_MEASURE(2),#2);\n\
         #2=DRAUGHTING_PRE_DEFINED_COLOUR('black');\n",
    );
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "POINT_STYLE.marker_size"),
        typed("POSITIVE_LENGTH_MEASURE", real(2.0))
    );

    // A typed value nested in another is converted, then refused.
    let (_, r) = read_body("#1=CURVE_STYLE('',$,POSITIVE_LENGTH_MEASURE(LENGTH_MEASURE(2)),$);\n");
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    let (kind, detail) = dropped(&r, 1).expect("dropped");
    assert_eq!(kind, DropKind::Unclassified);
    assert!(
        detail.starts_with("CURVE_STYLE.curve_width: expected real, got Typed"),
        "{detail}"
    );
}

/// A complex part's slots take numbers alike, a list's elements too: the
/// conversion is noted even where the complex entity is then dropped.
#[test]
fn a_complex_part_takes_numbers_by_their_type() {
    let (m, r) = read_body(&format!(
        "#1=(BOUNDED_CURVE()B_SPLINE_CURVE(1,(#2,#3),.UNSPECIFIED.,.F.,.F.)\
         B_SPLINE_CURVE_WITH_KNOTS((2,2),(0,1.),.UNSPECIFIED.)CURVE()\
         GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,1.))\
         REPRESENTATION_ITEM(''));\n{POINTS}"
    ));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        value(&m, "B_SPLINE_CURVE_WITH_KNOTS.knots"),
        list(vec![real(0.0), real(1.0)])
    );

    let (_, r) = read_body(&format!(
        "#1=(BOUNDED_CURVE()CURVE()GEOMETRIC_REPRESENTATION_ITEM()POLYLINE((#2,#3))\
         REPRESENTATION_ITEM('')TRIMMED_CURVE(#6,(PARAMETER_VALUE(0)),(PARAMETER_VALUE(1.)),\
         .T.,.PARAMETER.));\n{LINE}"
    ));
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(
        dropped(&r, 1),
        Some((
            DropKind::NonstandardValue,
            "complex entity has parts of two ONEOF branches".into()
        ))
    );
}

/// `body(v)`, its `#1` holding `v` in `LITERAL_NUMBER.the_value`, a NUMBER
/// redeclared INTEGER: `3.`, as Part 21 writes it, is the integer, as is a
/// `3`, which is noted. A real from 2^53 on is noted too: it may not be the
/// integer written. A fractional real, or one past the 64-bit range, drops
/// the entity.
fn narrowed_to_an_integer(body: impl Fn(&str) -> String) {
    for (v, held, note) in [
        ("3.", 3, vec![]),
        ("3", 3, vec![INT_FOR_NUMBER]),
        ("-3.E2", -300, vec![]),
        ("9007199254740991.", (1 << 53) - 1, vec![]),
        ("-9007199254740991.", 1 - (1 << 53), vec![]),
        ("9007199254740992.", 1 << 53, vec![REAL_TO_INT]),
        ("9007199254740993.", 1 << 53, vec![REAL_TO_INT]),
        ("-9007199254740992.", -(1 << 53), vec![REAL_TO_INT]),
        ("9007199254740993", (1 << 53) + 1, vec![INT_FOR_NUMBER]),
    ] {
        let (m, r) = read_body(&body(v));
        assert!(r.dropped.is_empty(), "{v}: {:?}", r.dropped);
        assert_eq!(notes(&r, 1), note, "{v}");
        assert_eq!(
            value(&m, "LITERAL_NUMBER.the_value"),
            Value::Integer(held),
            "{v}"
        );
    }
    for (v, detail) in [
        ("3.5", "integer field has a fractional value"),
        ("1.E19", "integer field value out of range"),
    ] {
        let (_, r) = read_body(&body(v));
        assert_eq!(notes(&r, 1), [] as [&str; 0], "{v}");
        assert_eq!(
            dropped(&r, 1),
            Some((DropKind::NonstandardValue, detail.into())),
            "{v}"
        );
    }
}

/// The simple entities that inherit `LITERAL_NUMBER`'s NUMBER as an INTEGER.
#[test]
fn a_simple_literal_s_number_is_narrowed_to_an_integer() {
    narrowed_to_an_integer(|v| format!("#1=INT_LITERAL({v});\n"));
    narrowed_to_an_integer(|v| format!("#1=INTEGER_REPRESENTATION_ITEM('',{v});\n"));
}

/// `LITERAL_NUMBER`'s NUMBER is narrowed by `INT_LITERAL` (an INTEGER) or
/// `REAL_LITERAL` (a REAL) beside it; alone it is a real, as a NUMBER is.
#[test]
fn a_literal_number_is_narrowed_by_the_part_beside_it() {
    let int = |v: &str| {
        format!(
            "#1=(EXPRESSION()GENERIC_EXPRESSION()GENERIC_LITERAL()\
             INTEGER_REPRESENTATION_ITEM()INT_LITERAL()LITERAL_NUMBER({v})NUMERIC_EXPRESSION()\
             QUALIFIED_REPRESENTATION_ITEM((#2))REPRESENTATION_ITEM('')\
             SIMPLE_GENERIC_EXPRESSION()SIMPLE_NUMERIC_EXPRESSION());\n\
             #2=PRECISION_QUALIFIER(2);\n"
        )
    };
    narrowed_to_an_integer(int);

    let (m, r) = read_body(
        "#1=(EXPRESSION()GENERIC_EXPRESSION()GENERIC_LITERAL()LITERAL_NUMBER(3)\
         NUMERIC_EXPRESSION()QUALIFIED_REPRESENTATION_ITEM((#2))REAL_LITERAL()\
         REAL_REPRESENTATION_ITEM()REPRESENTATION_ITEM('')\
         SIMPLE_GENERIC_EXPRESSION()SIMPLE_NUMERIC_EXPRESSION());\n\
         #2=PRECISION_QUALIFIER(2);\n",
    );
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(value(&m, "LITERAL_NUMBER.the_value"), real(3.0));

    // Both literals: no narrowing; the complex rules reject the entity.
    let (_, r) = read_body(
        "#1=(EXPRESSION()GENERIC_EXPRESSION()GENERIC_LITERAL()INT_LITERAL()\
         INTEGER_REPRESENTATION_ITEM()LITERAL_NUMBER(3.5)NUMERIC_EXPRESSION()\
         QUALIFIED_REPRESENTATION_ITEM((#2))REAL_LITERAL()REPRESENTATION_ITEM('')\
         SIMPLE_GENERIC_EXPRESSION()SIMPLE_NUMERIC_EXPRESSION());\n\
         #2=PRECISION_QUALIFIER(2);\n",
    );
    assert_eq!(
        dropped(&r, 1),
        Some((
            DropKind::NonstandardValue,
            "complex entity has parts of two ONEOF branches".into()
        ))
    );

    // Alone, a NUMBER.
    let (m, r) = read_body("#1=LITERAL_NUMBER(5);\n");
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(value(&m, "LITERAL_NUMBER.the_value"), real(5.0));
}

/// An untyped value given its SELECT's one type is noted once per
/// attribute, however many of its elements are tagged.
#[test]
fn an_untyped_value_is_noted_once_per_attribute() {
    let (m, r) = read_body(&format!(
        "#1=TRIMMED_CURVE('',#6,(0.,0.5),(1.,#3),.T.,.PARAMETER.);\n{LINE}"
    ));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [TAGGED, TAGGED]);
    assert_eq!(
        value(&m, "TRIMMED_CURVE.trim_1"),
        list(vec![
            typed("PARAMETER_VALUE", real(0.0)),
            typed("PARAMETER_VALUE", real(0.5)),
        ])
    );

    // Tagged before a SET's repeats are removed.
    let (m, r) =
        read_body("#1=PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.),.NULL.,.NULL.));\n");
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(
        notes(&r, 1),
        ["bare null style written as NULL_STYLE", DUPLICATE]
    );
    assert_eq!(
        value(&m, "PRESENTATION_STYLE_ASSIGNMENT.styles"),
        list(vec![typed("NULL_STYLE", Value::Enum("NULL"))])
    );
}

/// The `kept_nonstandard` notes of instance `#id`, in order.
fn kept(r: &Report, id: u64) -> Vec<&'static str> {
    r.kept_nonstandard
        .iter()
        .filter(|(i, _)| *i == id)
        .map(|(_, n)| *n)
        .collect()
}

const UNTYPED: &str = "untyped SELECT value kept without its type";

/// A bare value of a SELECT of several types, which Part 21 writes typed,
/// is kept without its type and noted once per attribute, in a complex
/// part too; a typed one, a bare trim (typed by its one number), and a `$`
/// read as `''` are not.
#[test]
fn an_untyped_select_value_is_kept_and_noted() {
    let (m, r) = read_body(&format!("#1=MEASURE_WITH_UNIT(17,#2);\n{UNIT}"));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(kept(&r, 1), [UNTYPED]);
    assert_eq!(value(&m, "MEASURE_WITH_UNIT.value_component"), real(17.0));
    let (_, r) = read_body(&format!(
        "#1=MEASURE_WITH_UNIT(RATIO_MEASURE(17.),#2);\n{UNIT}"
    ));
    assert_eq!(kept(&r, 1), [] as [&str; 0]);
    // In a complex part.
    let (_, r) = read_body(&format!(
        "#1=(MEASURE_REPRESENTATION_ITEM()MEASURE_WITH_UNIT(17,#2)\
         RATIO_MEASURE_WITH_UNIT()REPRESENTATION_ITEM('n'));\n{UNIT}"
    ));
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(kept(&r, 1), [UNTYPED]);
    // A bare number of a SELECT whose types share one base: taken as it,
    // still untyped.
    let (_, r) = read_body("#1=APPROXIMATION_TOLERANCE_PARAMETER((1));\n");
    assert_eq!(notes(&r, 1), [INT_TO_REAL]);
    assert_eq!(kept(&r, 1), [UNTYPED]);
    // A bare trim gets its SELECT's one type that is no entity.
    let (_, r) = read_body(&format!(
        "#1=TRIMMED_CURVE('',#6,(0.),(1.),.T.,.PARAMETER.);\n{LINE}"
    ));
    assert_eq!(notes(&r, 1), [TAGGED, TAGGED]);
    assert_eq!(kept(&r, 1), [] as [&str; 0]);

    // Converted and kept: both notes, once for the list.
    let (_, r) =
        read_body("#1=SURFACE_STYLE_PARAMETER_LINE(#2,(3.,4));\n#2=CURVE_STYLE('',$,$,$);\n");
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(notes(&r, 1), [REAL_TO_INT]);
    assert_eq!(kept(&r, 1), [UNTYPED]);
    // Noted though the entity is then dropped.
    let (_, r) =
        read_body("#1=SURFACE_STYLE_PARAMETER_LINE(#2,(3.5,4));\n#2=CURVE_STYLE('',$,$,$);\n");
    assert!(dropped(&r, 1).is_some());
    assert_eq!(kept(&r, 1), [UNTYPED]);

    let (m, r) = read_body("#1=EXTERNAL_SOURCE('font.ttf');\n");
    assert!(r.dropped.is_empty(), "{:?}", r.dropped);
    assert_eq!(kept(&r, 1), [UNTYPED]);
    assert_eq!(
        value(&m, "EXTERNAL_SOURCE.source_id"),
        Value::Text("font.ttf")
    );
    let (_, r) = read_body("#1=EXTERNAL_SOURCE(IDENTIFIER('font.ttf'));\n");
    assert_eq!(kept(&r, 1), [] as [&str; 0]);
    let (_, r) = read_body("#1=EXTERNAL_SOURCE($);\n");
    assert_eq!(notes(&r, 1), ["missing required text set to empty"]);
    assert_eq!(kept(&r, 1), [] as [&str; 0]);
}
