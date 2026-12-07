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
