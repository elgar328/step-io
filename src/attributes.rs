//! [`StepModel::attributes`]: an entity's attributes by name, without naming
//! its type.

use crate::StepModel;
use crate::generated::model::{EntityKey, Logical};

/// One attribute of an entity: the entity declaring it, its name and its
/// value. See [`StepModel::attributes`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct AttributeValue<'m> {
    /// The entity that declares the attribute, as its keyword (`NAMED_UNIT`):
    /// a supertype for an inherited attribute, the part for an attribute of
    /// a complex instance's part.
    pub entity: &'static str,
    /// The attribute's name as the schema writes it (`dimensions`).
    pub name: &'static str,
    /// Its value.
    pub value: Value<'m>,
}

/// The value of an attribute, as [`StepModel::attributes`] gives it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Value<'m> {
    /// An integer.
    Integer(i64),
    /// A real.
    Real(f64),
    /// A BOOLEAN.
    Boolean(bool),
    /// A LOGICAL.
    Logical(Logical),
    /// A string.
    Text(&'m str),
    /// An enumeration item, as Part 21 writes it without the dots
    /// (`CIRCULAR_ARC`).
    Enum(&'static str),
    /// A reference to an entity.
    Entity(EntityKey),
    /// A value of a SELECT given with the type it is a value of, named as
    /// the model holds it: `LENGTH_MEASURE(2.)` is
    /// `Typed("LENGTH_MEASURE", Real(2.0))`.
    Typed(&'m str, Box<Value<'m>>),
    /// A list, set or bag.
    List(Vec<Value<'m>>),
    /// An attribute without a value (`$`): one that is OPTIONAL.
    Unset,
    /// An attribute whose value is computed rather than held (`*`): derived
    /// in this entity or, in a complex instance, by a part beside it.
    Derived,
}

impl StepModel {
    /// The attributes of the entity `key` names: for a simple entity, in
    /// the order its Part 21 record lists them, inherited attributes first;
    /// for a complex instance, part after part in name order, as Part 21
    /// writes the parts, each part with its own attributes. Simple or
    /// complex is as the model holds the entity, which may differ from the
    /// record read (an AP203 edition 1 `AREA_UNIT(#dims)` is held as a
    /// complex instance). Each is named by the entity declaring it and its own name,
    /// so two attributes of one name inherited from two supertypes (a
    /// `DOCUMENT_FILE`'s `name` from `DOCUMENT` and from
    /// `CHARACTERIZED_OBJECT`) stay apart. An explicit attribute that a
    /// subtype or a part beside it derives is [`Value::Derived`]; the
    /// attributes of a `DERIVE` clause and `INVERSE` attributes are not
    /// listed. Empty for a key out of this model's range.
    ///
    /// ```no_run
    /// use step_io::model::Value;
    ///
    /// let (model, _report) = step_io::read(std::fs::File::open("part.step").unwrap()).unwrap();
    /// for key in model.keys() {
    ///     for a in model.attributes(key) {
    ///         if let Value::Text(s) = a.value {
    ///             println!("{key:?} {}.{} = {s:?}", a.entity, a.name);
    ///         }
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn attributes(&self, key: EntityKey) -> Vec<AttributeValue<'_>> {
        let (kind, i) = key.kind_index();
        if (i as usize) < crate::generated::walk::kind_len(self, kind) {
            crate::generated::attributes::attributes_of(self, key)
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AttributeValue, Value};
    use crate::StepModel;
    use crate::generated::model::{self as m, EntityKey};
    use crate::generated::read::{Nb, number_base};
    use crate::generated::write::Writer;
    use crate::parser::{Attribute, RawEntity};
    use std::collections::HashMap;

    /// `v` where a NUMBER is declared: Part 21 writes its integer as a real.
    #[allow(clippy::cast_precision_loss)]
    fn number<'m>(v: &Value<'m>) -> Value<'m> {
        match v {
            Value::Integer(i) => Value::Real(*i as f64),
            v => v.clone(),
        }
    }

    /// [`agree`] for an attribute: `LITERAL_NUMBER`'s is a NUMBER, also where
    /// `INT_LITERAL` redeclares it INTEGER.
    fn written_as(v: &AttributeValue<'_>, a: &Attribute, ids: &HashMap<EntityKey, u64>) -> bool {
        if (v.entity, v.name) == ("LITERAL_NUMBER", "the_value") {
            return agree(&number(&v.value), a, ids);
        }
        agree(&v.value, a, ids)
    }

    /// Whether the model value `v` is what the writer wrote as `a`, its
    /// references to the ids `ids` gave.
    fn agree(v: &Value<'_>, a: &Attribute, ids: &HashMap<EntityKey, u64>) -> bool {
        match (v, a) {
            (Value::Integer(i), Attribute::Integer(j)) => i == j,
            // Written and read back, a real is the same number.
            #[allow(clippy::float_cmp)]
            (Value::Real(r), Attribute::Real(s)) => r == s,
            (Value::Boolean(b), Attribute::Enum(e)) => e == if *b { "T" } else { "F" },
            (Value::Logical(l), Attribute::Enum(e)) => e == l.name(),
            (Value::Text(t), Attribute::String(s)) => t == s,
            (Value::Enum(x), Attribute::Enum(e)) => x == e,
            (Value::Entity(k), Attribute::EntityRef(id)) => ids.get(k) == Some(id),
            (Value::Typed(n, v), Attribute::Typed { type_name, value }) => {
                n == type_name
                    && if number_base(n) == Some(Nb::Num) {
                        agree(&number(v), value, ids)
                    } else {
                        agree(v, value, ids)
                    }
            }
            (Value::List(vs), Attribute::List(xs)) => {
                vs.len() == xs.len() && vs.iter().zip(xs).all(|(v, x)| agree(v, x, ids))
            }
            (Value::Unset, Attribute::Unset) | (Value::Derived, Attribute::Derived) => true,
            _ => false,
        }
    }

    /// Every entity's attributes are, value for value, what the writer
    /// writes of it: its record's parameters, part after part.
    fn written_alike(model: &StepModel) {
        let lines = Writer::new(model).rendered();
        let ids: HashMap<EntityKey, u64> = lines.iter().map(|(k, id, _)| (*k, *id)).collect();
        let data: String = lines.iter().map(|(.., line)| line.as_str()).collect();
        let src = format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));\n\
             ENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n"
        );
        let graph = crate::parser::parse(src.as_bytes()).expect("parse");
        assert_eq!(lines.len(), model.keys().count());
        for (key, id, line) in &lines {
            let written: Vec<&Attribute> = match &graph.entities[id] {
                RawEntity::Simple { attributes, .. } => attributes.iter().collect(),
                RawEntity::Complex { parts, .. } => {
                    parts.iter().flat_map(|p| &p.attributes).collect()
                }
            };
            let values = model.attributes(*key);
            assert_eq!(values.len(), written.len(), "{line}");
            for (v, a) in values.iter().zip(written) {
                assert!(written_as(v, a, &ids), "{line}: {v:?} written {a:?}");
            }
        }
    }

    fn read(body: &str) -> StepModel {
        let src = format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('','',(''),(''),'','','');\n\
             FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF {{ 1 0 10303 442 3 1 4 }}'));\n\
             ENDSEC;\nDATA;\n{body}ENDSEC;\nEND-ISO-10303-21;\n"
        );
        let (model, rep) = crate::read(src.as_bytes()).expect("read");
        assert!(rep.dropped.is_empty(), "{:?}", rep.dropped);
        model
    }

    #[test]
    fn a_read_model_is_written_as_its_attributes_say() {
        written_alike(&read(
            "#1=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#2,#20))\
REPRESENTATION_CONTEXT('c','3D'));\n\
#2=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
#20=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\n\
#3=CARTESIAN_POINT('p',(0.,-0.,1.5E-7));\n#4=CARTESIAN_POINT('',(1.,0.,0.));\n\
#5=CARTESIAN_POINT('',(0.,1.,0.));\n#6=CARTESIAN_POINT('',(1.,1.,0.));\n\
#7=VERTEX_POINT('',#3);\n#8=VERTEX_POINT('',#4);\n\
#9=DIRECTION('',(1.,0.,0.));\n#10=VECTOR('',#9,1.);\n#11=LINE('',#3,#10);\n\
#12=EDGE_CURVE('',#7,#8,#11,.T.);\n#13=ORIENTED_EDGE('it''s',*,*,#12,.F.);\n\
#14=TRIMMED_CURVE('',#11,(PARAMETER_VALUE(0.)),(#4),.T.,.PARAMETER.);\n\
#15=B_SPLINE_SURFACE_WITH_KNOTS('',1,1,((#3,#4),(#5,#6)),.UNSPECIFIED.,.F.,.F.,.U.,\
(2,2),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.);\n\
#16=(CHARACTERIZED_OBJECT(*,*)CHARACTERIZED_REPRESENTATION()DRAUGHTING_MODEL()\
REPRESENTATION('r',(#3),#1));\n#17=SHAPE_REPRESENTATION('s',(#3),#1);\n\
#18=(CHARACTERIZED_ITEM_WITHIN_REPRESENTATION(#3,#17)CHARACTERIZED_OBJECT('n',$)\
FEATURE_DEFINITION());\n\
#19=MEASURE_REPRESENTATION_ITEM('m',LENGTH_MEASURE(2.),#2);\n\
#21=MEASURE_REPRESENTATION_ITEM('c',COUNT_MEASURE(3.),#2);\n\
#27=MEASURE_WITH_UNIT(17.,#2);\n#28=CURVE_STYLE('',$,$,$);\n\
#29=SURFACE_STYLE_PARAMETER_LINE(#28,(U_DIRECTION_COUNT(3),V_DIRECTION_COUNT(4)));\n\
#30=INT_LITERAL(3.);\n#31=INTEGER_REPRESENTATION_ITEM('',3.);\n\
#32=(EXPRESSION()GENERIC_EXPRESSION()GENERIC_LITERAL()INT_LITERAL()\
INTEGER_REPRESENTATION_ITEM()LITERAL_NUMBER(3.)NUMERIC_EXPRESSION()\
QUALIFIED_REPRESENTATION_ITEM((#33))REPRESENTATION_ITEM('')\
SIMPLE_GENERIC_EXPRESSION()SIMPLE_NUMERIC_EXPRESSION());\n#33=PRECISION_QUALIFIER(2);\n\
#22=PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)));\n\
#23=DIMENSIONAL_EXPONENTS(2.,0.,0.,0.,0.,0.,0.);\n#24=AREA_UNIT(#23);\n\
#25=AXIS2_PLACEMENT_3D('',#3,$,$);\n",
        ));
    }

    #[test]
    fn a_cycle_is_written_as_its_attributes_say() {
        written_alike(&read(
            "#1=SHAPE_REPRESENTATION('',(#2),#9);\n#2=MAPPED_ITEM('',#3,#4);\n\
#3=REPRESENTATION_MAP(#4,#1);\n#4=AXIS2_PLACEMENT_3D('',#5,$,$);\n\
#5=CARTESIAN_POINT('',(0.,0.,0.));\n\
#9=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#10))\
REPRESENTATION_CONTEXT('',''));\n\
#10=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n",
        ));
    }

    #[test]
    fn an_authored_model_is_written_as_its_attributes_say() {
        let mut a = crate::Ap242Author::new();
        let p = a
            .add_cartesian_point("", m::Reals3::from_slice(&[0.0, 0.0, 0.0]).unwrap())
            .unwrap();
        a.add_axis2_placement3d("", m::CartesianPointRef::CartesianPoint(p), None, None)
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
        // An integer given for a NUMBER: written as a real.
        let count = m::MeasureValue {
            type_name: Some(a.text("COUNT_MEASURE")),
            value: m::MeasureScalar::Int(3),
        };
        a.add_measure_with_unit(count, m::UnitRef::Complex(unit))
            .unwrap();
        written_alike(a.finish().model());
    }
}
