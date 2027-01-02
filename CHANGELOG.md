# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `read()` notes a value of a SELECT of several types, none an entity,
  written without the type Part 21 requires (`MEASURE_WITH_UNIT(17,#2)`,
  `EXTERNAL_SOURCE('font.ttf')`), in `Report::kept_nonstandard` as
  `untyped SELECT value kept without its type`, once per attribute. It is
  kept as before (`type_name: None`); a `$` read as `''` is noted only as
  `missing required text set to empty`.
- `AuthorError::SelectValue`: `Ap242Author` refuses a value of a SELECT of
  scalars (`MeasureValue`, `IntMeasureValue`, `StringSelectValue`) that is
  untyped, typed by a name that is no member of the SELECT in edition 4 as
  Part 21 writes it (upper case), or holds another kind of value than its
  type: an integer for a REAL type (`LENGTH_MEASURE` with
  `MeasureScalar::Int(2)`), a number for a string type, a string for a
  numeric one. So is a value of a type a `WHERE` rule of edition 4 does not
  allow there: `POSITIVE_LENGTH_MEASURE_WITH_UNIT` takes only a
  `POSITIVE_LENGTH_MEASURE`, and `POSITIVE_PLANE_ANGLE_MEASURE_WITH_UNIT` only
  a `POSITIVE_PLANE_ANGLE_MEASURE`, by their constructors and `add_complex`.
  Each used to be written as given, a file edition 4 does not allow.
  `add_complex` refuses a `LITERAL_NUMBER` part holding a real beside
  `INT_LITERAL`, or an integer beside `REAL_LITERAL`, as `InvalidComplex`.
- `StepModel::keys()` lists every entity of a model, and
  `StepModel::references()` the entities one references, in attribute order:
  with `RefGraph::referrers()` they walk a model both ways without naming its
  entity types, to count entities by kind or find what nothing references.
  `PartialEntity::keyword()` names a part of a complex instance.
- `StepModel::attributes()` gives the attributes of any entity by name, each
  (`model::AttributeValue`) with the entity declaring it and its value
  (`model::Value`: a number, a BOOLEAN or LOGICAL, a string, an enumeration
  item, a reference, a SELECT value with the type it is written with, a
  list, `$` or `*`), in the order its record lists them. The `name()` of each enumeration and of `Logical` gives an item as
  Part 21 writes it, without the dots.
- `Report::kept_nonstandard` lists what `read()` kept although it breaks the
  schema: a list with more or fewer elements than its bounds allow, at any
  nesting level and in a named aggregate a SELECT holds (such as
  `SET_REPRESENTATION_ITEM`), other than an empty OPTIONAL one (see
  Changed). Such a list used to pass unnoticed. It stays in the model, since
  dropping it would drop what it belongs to (a sphere's face with no bounds,
  and the solid with it). A list of at most three reals, such as a point's
  coordinates, given more still drops the entity as a `nonstandard value`,
  as before.
- `AuthorError::DerivedAttribute`: an attribute a subtype may derive is given
  a value although a part beside it derives it, or is left unset although
  nothing derives it and it is not OPTIONAL (see Fixed).
- `AuthorError::RepeatedElement`: `Ap242Author` refuses a SET given one
  element twice, in an entity, a complex instance's part, or a SET a SELECT
  holds (`SET_REPRESENTATION_ITEM`): one entity (`PRODUCT` with one context
  twice), one enumeration item, or a measure of one type and number. Such a
  SET used to be written as given, though a SET holds no element twice
  (ISO 10303-11). The reference enums AP242 narrows (`Ap242…Ref`) get
  `entity_key()`, as the model's have.
- `AuthorError::DanglingText`: `Ap242Author` refuses a `Text` past the end
  of its text table, a string handle of another model, wherever it is given
  one: a string of a complex instance's part or of a self-referencing
  constructor's struct, the type name of a `MeasureValue` or
  `IntMeasureValue`, a `MeasureScalar::Text`, a `StringSelectValue`, a
  `DESCRIPTIVE_MEASURE`. Such a handle for a string used to be written as
  `''`; one for a type name was refused as `SelectValue`. One of another
  model that falls within the table is taken as this model's, as an id is.
- `StepBuilder` writes centimetre and inch files: `LengthUnit::Centimetre`
  (`SI_UNIT(.CENTI.,.METRE.)`) and `LengthUnit::Inch`
  (`CONVERSION_BASED_UNIT('INCH', …)` of 25.4 mm). The uncertainty is in the
  chosen unit, as for millimetre and metre.

### Changed

- `MeasureScalar` has a variant `Text`, a measure given as text
  (`DESCRIPTIVE_MEASURE('thin')`, see Fixed), and `MeasureScalar::as_f64()`
  returns an `Option<f64>`, `None` for one. `MeasureScalar`, the new
  `Number`, `MeasureValue`, `IntMeasureValue` and `StringSelectValue` are
  `Copy`. The scene takes no such measure for a number: a curve's `width()`
  is `None`, and the model's precision, a conversion-based unit, a
  dimension's `value()` and a tolerance's `magnitude()` report it in
  `Scene::warnings`; a dimension's next item is then read.
- `StepBuilder::finish`, `Ap242Author::finish` and
  `Ap242Author::finish_with_header` return an `AuthoredModel`, and `write()`
  takes only that, so what is written is always an authored model.
  `AuthoredModel::model()` gives its `StepModel` to read (`scene()`,
  `attributes()`, `model[id]`); `write(&b.finish(), out)` is unchanged.
- `LengthUnit` is `#[non_exhaustive]`: a `match` on it needs a wildcard arm.
- `StepBuilder::layer` refuses a target given twice, and `solid` and
  `solid_with_voids` a face given twice (`AuthorError::RepeatedElement`);
  each used to write the SET with the element twice.
  `StepBuilder::hide_layer` given a layer it has hidden does nothing more;
  it used to list the layer twice in `INVISIBILITY`.
- `StepBuilder::face` refuses a face with more than one outer bound, which
  the standard does not allow; where no bound encloses the others, as with the
  two rims of a cylinder, give each as `FaceBoundInput::inner`. `face` and
  `edge` refuse a circle, ellipse, cylinder, sphere or torus with a radius or
  semi-axis not positive, and a cone with a negative radius
  (`AuthorError::InvalidInput`). Each used to be written as given. A NaN or
  negative infinite semi-axis of a hyperbola is now a `NonFiniteReal`, as
  documented; it was an `InvalidInput`.
- `StepBuilder::face` refuses a loop whose edges do not each start at the
  vertex the one before ends at, the first after the last
  (`AuthorError::InvalidInput`), as the standard has it. It must be the same
  `Vertex`: two made at one place do not join the edges, so make one for each
  corner and share it. Such a loop used to be written as given.
- `StepBuilder::style` given a transparency writes the colour as a fill too,
  beside the rendering that carries both, for readers that take only one of
  them (MBx-IF Recommended Practices for Model Styling and Organization
  1.10, section 4.2.4). It used to write the rendering alone.
- `StepBuilder` writes styles as those practices describe (sections 4.1 to
  4.3): a coloured face over the style of its solid
  (`OVER_RIDING_STYLED_ITEM`), whichever was coloured first; a solid given no
  style with a null style, which leaves its look to the reader, as an item
  without one is not to be shown; and each part's styles in the part's own
  context. The styles of a part with a null style among them go into the one
  unnamed `DRAUGHTING_MODEL` a file may have; several such parts share it, all
  their styles then in one common context. It used to write a `STYLED_ITEM` for
  each target coloured, all in one representation, and nothing for the others.
- `StepBuilder` writes the style of a colour and transparency once, shared by
  the targets given them. It used to write seven entities or more for each
  target.
- `StepBuilder::style` returns `Result<(), AuthorError>`, not the id of a
  `STYLED_ITEM`: `finish()` writes the styles. To name a target's `STYLED_ITEM`
  in entities of your own, make it through `author()`; faces go over it.
  Styling a target again replaces its style, where it used to add one that
  the scene did not read. A colour component or transparency not between 0
  and 1 is refused (`AuthorError::InvalidInput`), as the standard has it.
- The `TESSELLATED_SHAPE_REPRESENTATION` of a part with meshes and no solid
  is the part's one shape representation, and the one an assembly places. It
  used to stand beside a `SHAPE_REPRESENTATION` holding only the origin.
- `StepBuilder::finish` names the MBx-IF Recommended Practices it followed in
  `FILE_DESCRIPTION`, as they ask: Model Styling and Organization 1.10 for a
  file it wrote styles or layers in, so for every one with a part whose solid
  was not styled through `author()`, 3D Tessellated Geometry 1.1 for one with
  meshes, and Alternative Shapes 1.0 for one with meshes beside a solid. Each
  goes after the caller's `descriptions`, and is left out if those name an
  edition of it. The first is also left out if the caller made a
  `DRAUGHTING_MODEL` named `""` through `author()`.
- `read()` puts a complex entity's parts in name order, as Part 21
  requires, and removes an element repeated in a SET. An OPTIONAL list given
  no elements where its bounds need some reads as unset (`$`). Each used to
  pass into the model unnoticed, and is now noted in `Report::normalized`.
- An entity, or a part of a complex entity, written with more attributes than
  its type declares is dropped as a `nonstandard value`
  (`more attributes than the entity has`); the extra attributes used to be
  ignored. A trailing comma counts too, as it reads as one more blank
  attribute.
- A complex entity whose parts no edition lets combine is dropped as a
  `nonstandard value`: a part repeated, a supertype part missing, parts of
  unrelated hierarchies, two branches of a ONEOF group, or an abstract part
  with none of its subtypes. Each rule is judged against every edition, so
  a combination one edition allows is kept. An area or volume unit (a
  named unit in AP203 edition 1, a derived unit since) needs exactly one of
  those two supertypes beside it: `(AREA_UNIT())` is dropped, as is a unit
  with both.
- `read()`'s documentation says what it checks: the form of each entity, not
  the schema's `WHERE` rules, global `RULE`s, or `UNIQUE` and `INVERSE`
  constraints.
- `read()` reads a complex entity whose parts have one leaf as the simple
  entity of that leaf, as Part 21 requires, noted in `Report::normalized`; it
  used to stay complex. An AP203 edition 1 area or volume unit in that form
  is held, like its simple form, as a complex entity (see Fixed), noted as
  `complex entity with one leaf read the same as its simple form`.
- `CharacterizedRepresentation` gains `name`, its representation's name, and
  `Ap242Author::add_characterized_representation` takes it (see Fixed).
- `read()` takes every number by its declared type wherever it stands: an
  attribute, a list's element at any depth, the value of a typed parameter
  (by that type: `RATIO_MEASURE(17)` holds a REAL), and an attribute a
  complex part narrows (`INT_LITERAL` beside `LITERAL_NUMBER` makes its
  value an integer, `REAL_LITERAL` a REAL). A bare number in a SELECT of
  no entities whose numeric members are all REALs (box characteristics,
  tolerances) or all INTEGERs (direction counts) is taken as that. An
  integer for a REAL reads as the real and an integral real for an INTEGER
  as the integer, noted once per attribute in `Report::normalized`
  (`integer converted to real number`, `real converted to integer`), as a
  top-level attribute already was, but for a real where a NUMBER is
  redeclared INTEGER (see below).
- An integer for a NUMBER, which Part 21 writes as a real, reads as the real
  with that note too: `COUNT_MEASURE(17)` and a bare
  `MEASURE_WITH_UNIT(17,#2)` used to read as `MeasureScalar::Int(17)`,
  unnoted. `read()` no longer gives a `MeasureScalar::Int`. From 2^53 on the
  real may not be the integer written.
- An INTEGER value holding a fractional real, or a real past the 64-bit
  range, drops the entity as a `nonstandard value` wherever it stands
  (`integer field has a fractional value`, `integer field value out of
  range`).
- `untyped value tagged with its type` and `bare null style written as
  NULL_STYLE` are noted once per attribute in `Report::normalized`, as
  every other value note is; they were noted once per element of a list.
- `Ap242Author` refuses an untyped SELECT value it used to write as given
  (`type_name: None` in a `MeasureValue`, `IntMeasureValue` or
  `StringSelectValue`), and the other values `AuthorError::SelectValue`
  names (see Added).
- `LiteralNumber::the_value` and `PartialEntity::LiteralNumber`'s
  `the_value` are a `Number` (`Int` or `Real`). `read()` gives an `Int` only
  beside `INT_LITERAL`; a simple `LITERAL_NUMBER(5)` is still converted to a
  real and noted (`Real(5.0)`).
- A real for a NUMBER a subtype redeclares INTEGER (`INT_LITERAL(3.)`,
  `INTEGER_REPRESENTATION_ITEM('',3.)`, `LITERAL_NUMBER(3.)` beside
  `INT_LITERAL`) reads as the integer unnoted, since it is how Part 21 writes
  one. The two simple entities' used to be noted as `real converted to
  integer`; any is from 2^53 on, where the real may not be the integer
  written. An integer there (`INT_LITERAL(3)`) reads as the integer too, now
  noted in `Report::normalized`
  (`integer accepted where Part 21 writes a real`).
- The items of an assignment, and the `definition` of an
  `ITEM_IDENTIFIED_REPRESENTATION_USAGE` or a
  `DRAUGHTING_MODEL_ITEM_ASSOCIATION`, take every entity the model has that
  the schema allows there, in `read()` and in `Ap242Author`: an approval or a
  person and organization of a datum, a dimensional size or a geometric
  tolerance, a group or a date of a product concept feature. An entity with
  such a reference used to be dropped as a `nonstandard reference`.
  `ApprovalItemRef`, `DateAndTimeItemRef`, `DocumentReferenceItemRef`,
  `DraughtingModelItemDefinitionRef`, `ExternalIdentificationItemRef`,
  `GroupableItemRef`, `ItemIdentifiedRepresentationUsageDefinitionRef` and
  `PersonAndOrganizationItemRef`, with their `…RefView`, gain variants: a
  `match` naming each needs them.
- `to_nurbs()` converts a B-spline curve or surface of a degree up to 60,
  where it refused one above 25, the most OCCT takes: files hold surfaces of
  degree 29. Check the degree before giving the result to a kernel with a
  lower limit.
- A value of a SELECT given a type that is no member of it in any edition
  (`MEASURE_WITH_UNIT(LABEL(1.),#2)`, `EXTERNAL_SOURCE(LABEL('x'))`, a
  direction count's `COUNT_MEASURE(3)`), or a number given a string type
  (`MEASURE_WITH_UNIT(DESCRIPTIVE_MEASURE(1.),#2)`), drops the entity as
  `unclassified`; it used to be kept, unnoted. A fractional value of an
  INTEGER type (`MEASURE_WITH_UNIT(U_DIRECTION_COUNT(2.5),#2)`) drops it as a
  `nonstandard value` there too; it read as a real.

### Removed

- `dump_universal`, hidden from the documentation, with the
  `STEPIO_UNIVERSAL` header and application protocol it wrote.

### Fixed

- `StepBuilder::new` and `new_with` no longer panic on WebAssembly without a
  clock (`wasm32-unknown-unknown`). The header's time stamp starts empty
  there; in a browser, set it through `header_mut()` from JavaScript's
  `new Date().toISOString()`.
- `Edge::to_nurbs`, and `Curve::to_nurbs` of a trimmed curve, no longer take
  time that grows with the square of a B-spline's knot count. A file whose
  edges lie on curves of up to 14,000 control points took 5.6 s to convert
  and takes 0.2 s, with the same result.
- `Edge::to_nurbs`, and `Curve::to_nurbs` of a curve trimmed by points, find
  an end on a B-spline curve that winds within one knot span. They could take
  another place on the curve for it, without a warning, and give the wrong
  segment.
- `Edge::to_nurbs`, and `Curve::to_nurbs` of a trimmed curve, convert a part
  of a closed B-spline that runs across its seam, where the curve starts and
  ends. Such a part used to give `None`, with a warning, and `Face::to_nurbs`
  sized an unbounded surface, such as a plane, by the two vertices of such an
  edge alone, so that the patch could fall short of the face's boundary.
- The warning of an edge or a trimmed curve that has no segment of its
  B-spline between its ends says how the ends lie: on the same point of the
  curve, or against the given direction on an open one. Every such case was
  reported as a `wrap-around trim`. An edge's warning adds how far its
  vertices are off the curve, and a vertex whose position on the curve cannot
  be computed, or a curve that cannot be cut there, is no longer passed over
  without a warning.
- `Curve::to_nurbs` of a trimmed line takes the line's direction from its
  `DIRECTION` and the scale of its parameter from the `VECTOR`'s magnitude
  alone. Direction ratios of another length than 1 used to scale it again. Of
  a point and a parameter given for one end, it takes the one
  `master_representation` names; it took the first written.
- `Curve::to_nurbs` of a circle or ellipse trimmed by a full turn that
  rounding leaves short or over (0 to 360 degrees of 0.0174533, or two points
  1e-12 apart) gives the whole of it, not the sliver left over.
- `to_nurbs()` gives `None`, with a warning, where it gave a form that is no
  curve or surface: knots that decrease or are all equal, a circle or ellipse
  without a positive radius, or a number that is not finite (a cut at a control
  point of weight zero).
  Knots that step back by a rounding error are evened out. A `COMPOSITE_CURVE`
  whose segments cannot be joined now has a warning too.
- `Edge::to_nurbs` gives `None`, with a warning, for an edge that starts and
  ends at one place on a curve whose ends are apart. It gave the open curve.
- `Face::to_nurbs` of a cone whose boundary goes round the apex reaches the
  apex, whatever the boundary's shape, and so does the cone that a line
  meeting the axis sweeps, or an offset of a cone. Only a boundary at one
  height along the axis did; under another, such as an ellipse or a slightly
  tilted circle, the patch left out the tip.
- `StepBuilder::hide` hides a target through the styled items it has, as the
  MBx-IF recommended practice asks, whichever of `hide` and `style` is called
  first. It used to add a styled item of a null style, even to a coloured
  target, and to put it in a
  `MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION`, which takes none
  (its WR3). A target without a style still gets one of a null style; the
  file's styles are then in a `DRAUGHTING_MODEL` instead. A refused `hide`
  no longer leaves a `PRESENTATION_STYLE_ASSIGNMENT` behind.
- A measure given as text (`MEASURE_WITH_UNIT(DESCRIPTIVE_MEASURE('thin'),#2)`)
  is read, in every entity with a measure and in a complex instance's part,
  and `Ap242Author` takes one. Its entity used to be dropped as
  `unclassified`, though every edition allows it.
- A BOOLEAN attribute that is neither `.T.` nor `.F.` (`.U.`, `$`, a number)
  read as false; the entity is now dropped as `unclassified`.
- An entity referencing one that fails to read is dropped as a `cascade`
  (`via-unclassified`); it used to be dropped as `unclassified`, with a
  dangling reference as its detail.
- An AP203 edition 1 area or volume unit, a named unit in that edition
  (`AREA_UNIT(#dims)`, `VOLUME_UNIT(#dims)`), is read; it used to be
  dropped as a `nonstandard reference`. The model, which has no simple entity
  of that form, holds it as a `ComplexEntity` of its parts.
- An attribute of a complex entity's part that a subtype may derive is now
  read against the parts beside it:
  - Where a part beside it derives it in every edition, such as a named
    unit's dimensions beside `SI_UNIT`, a value or `$` in the file reads as
    `*`, noted in `Report::normalized`. A value used to stay in the model,
    and a `$` to drop the entity as `unclassified`.
  - A `*` that no part beside it derives in any edition drops the entity as a
    `nonstandard value`, or as `unclassified` where the complex entity has
    one leaf and so reads as a simple entity (see Changed). AP214 edition 3
    derives a conversion-based unit's dimensions, so its `*` still reads.
  - Where no part beside it derives it, it reads as any other attribute: a
    `$` in an OPTIONAL one (a characterized object's description) reads as
    unset, and a `$` in a required one follows the rule of any required
    attribute. Either used to drop the entity as `unclassified`.
- Nothing derives an attribute of a simple entity, yet `NAMED_UNIT`,
  `CHARACTERIZED_OBJECT`, `EDGE`, `SHAPE_ASPECT` and `CONNECTED_FACE_SET`
  read a `*` as unset in an attribute their subtypes may derive. Such a `*`
  now drops the entity as `unclassified`, as in any other attribute, and a
  `$` in the OPTIONAL description, which used to drop the entity, reads as
  unset.
- A simple `CHARACTERIZED_REPRESENTATION` keeps its representation's name.
  It derives only the characterized object's name and description, but the
  representation's name was taken as derived too, so the model had no place
  for it: a value in the file was lost, noted as
  `derived attribute reset to *`. A `*` there, as
  `add_characterized_representation` wrote it, now drops the entity as
  `unclassified` (see Changed).
- `Ap242Author::add_complex` refuses parts with one leaf
  (`InvalidComplex`), as Part 21 writes them as the simple entity of that
  leaf: the leaf's own constructor adds it. It used to write them as a
  complex entity.
- `Ap242Author` refuses, with `AuthorError::DerivedAttribute`, an attribute a
  subtype may derive that is given a value although a part beside it derives
  it, or left unset although nothing derives it and it is not OPTIONAL.
  `add_complex` checks a complex entity's parts against edition 4, and the
  constructors of those five entities check their own attributes; an unset
  description of a characterized object, where nothing derives it, is
  written as `$`, no longer `*`.
  Each used to write a file edition 4 does not allow.
- A number that did not match its declared type, other than in a top-level
  attribute, was read unchanged or dropped its entity (see Changed):
  - A REAL measure's integer (`MEASURE_WITH_UNIT(RATIO_MEASURE(17),#2)`)
    stayed `MeasureScalar::Int(17)`, unnoted; a trim's or a curve style's
    typed integer (`PARAMETER_VALUE(0)`, `POSITIVE_LENGTH_MEASURE(2)`) read as
    the real, unnoted.
  - An integer among a list's reals (`CARTESIAN_POINT('',(0,1,2.))`) or an
    integral real among its integers dropped the entity as `unclassified`.
  - A direction count's real (`U_DIRECTION_COUNT(3.)` or a bare `3.`, also
    `3.5`) was truncated to an integer, unnoted.
  - A bare integer among box characteristics or tolerances (all REALs)
    stayed an integer, unnoted.
  - An integral real past the 64-bit range for an INTEGER read as the
    nearest 64-bit integer, noted as converted.
  - A SET's elements equal once taken by their type
    (`(U_DIRECTION_COUNT(3),U_DIRECTION_COUNT(3.))`) both stayed; the repeat
    is now removed, noted.
  - The value of a complex entity with `INT_LITERAL` was held as a real:
    `3` as `3.0`, and a fractional `3.5` was kept.
- `write()` writes an integer `Ap242Author` is given for a NUMBER as a real,
  as Part 21 requires: `COUNT_MEASURE(2.)`, `NUMERIC_MEASURE(2.)`, and
  `INT_LITERAL(3.)` and `INTEGER_REPRESENTATION_ITEM('',3.)`, which redeclare
  a NUMBER as INTEGER. It used to write each as an integer
  (`COUNT_MEASURE(2)`). Every digit is written, but `read()` takes a real as an `f64`: from
  2^53 on it may give another number, and it drops an `INT_LITERAL` or
  `INTEGER_REPRESENTATION_ITEM` whose value rounds to 2^63.
- `write()` writes a control character in a string (U+0000 to U+001F,
  U+007F; a carriage return at the end of a name, say) as `\X\hh`, the form
  ISO 10303-21 gives control characters. It used to write it in a `\X2\`
  run, which the standard does not allow for them.

## [0.4.0] - 2026-11-26

### Added

- `read()` recognizes AP242 edition 4 in `FILE_SCHEMA`: module version 7
  (`{ 1 0 10303 442 7 1 4 }`) as edition 4 IS, versions 5 and 6 as edition 4
  of an unknown stage.
- The model reads, and `Ap242Author` writes, entities that edition 4 adds or
  references: the round, composite and counter-bored, -drilled or -sunk hole
  features (`ROUND_HOLE`, `BASIC_ROUND_HOLE`, `EXPLICIT_ROUND_HOLE`,
  `COMPOSITE_HOLE`, `EXPLICIT_COMPOSITE_HOLE`, `COUNTERBORE_HOLE_DEFINITION`,
  `COUNTERDRILL_HOLE_DEFINITION`, `COUNTERSINK_HOLE_DEFINITION`,
  `ROUND_HOLE_BOTTOM_CONDITION`, `COMPOUND_FEATURE`, `FEATURE_DEFINITION`),
  `POSITIVE_LENGTH_MEASURE_WITH_UNIT`, `POSITIVE_PLANE_ANGLE_MEASURE_WITH_UNIT`,
  `EXTERNAL_IMAGE_PLACEMENT_IN_CALLOUT` and
  `ACTION_RESOURCE_REQUIREMENT_RELATIONSHIP`. `EntityKey`, `PartialEntity` and
  the reference enums that admit them gain arms for them.
- `Ap242Author` constructors for what edition 4 allows and edition 2 did not:
  `add_apll_point`, `add_apll_point_with_surface`,
  `add_annotation_placeholder_occurrence_with_leader_line`,
  `add_annotation_to_annotation_leader_line`,
  `add_annotation_to_model_leader_line` and `add_auxiliary_leader_line`.
- A styled item may style a `SET_REPRESENTATION_ITEM`, as edition 4 allows,
  and a colour styled onto a set reaches each of its items.
- `GeometricToleranceModifier` gains edition 4's values: `ContinuousFeatures`,
  `DerivedFeature`, `EachElement`, `Individually`, `OffsetZone`,
  `SeparateZones`, `Stock`, `UnspecifiedAngularToleranceZoneOffset`,
  `UnspecifiedLinearToleranceZoneOffset` and `VariableAngle`.
- `Ap242…Ref` enums, such as `Ap242AdvancedFaceGeometrySelectRef`,
  `Ap242LengthUnitRef` and `Ap242StyledItemItemRef`: what AP242 edition 4
  allows in an attribute, through its type or a `WHERE` rule, where the model,
  read from every edition, allows more. The constructors take them (see
  Changed), and each converts into the model's reference with `From`. `From`
  also converts some model references into wider ones, such as
  `ShapeRepresentationRef` into `RepresentationRef`.
- `StyledItemTargetOrRepresentationItemRef`: what a styled item's `item` takes
  in the model — AP242's `styled_item_target` or, as AP203 and AP214 allow,
  any representation item.
- `resolve()` on the reference enums with an aggregate arm, such as
  `TransformationRef` and `DatumOrCommonDatumRef`: it views the aggregate as
  its elements. `entity_key()` stays with enums whose every arm is one entity.
- `AuthorError::NarrowedReference`: a reference names a type AP242 does not
  allow in an attribute it narrows. It is raised where the argument's type
  cannot rule that out: a complex instance, a part given to `add_complex`, and
  the struct a self-referencing constructor (`add_…_cyclic`) takes.
- `ParseWarning::Ed3LinesSkipped`: `parser::parse()` and `parser::stream()`
  report an `ANCHOR` or `REFERENCE` section that keeps some lines and skips
  others it cannot read. Such a section used to be reported as
  `Ed3SectionDiscarded`, which now means the whole section is gone.
- `FeatureKind::Complex`: a feature written as a complex instance with a
  `SHAPE_ASPECT` part (see Fixed).

### Changed

- Output is AP242 edition 4 (ISO 10303-242:2025): `Ap242Author::finish` and
  `StepBuilder` stamp `FILE_SCHEMA` `{ 1 0 10303 442 7 1 4 }`, and
  `StepBuilder` writes the application protocol year as 2025. The
  constructors follow edition 4's types and `WHERE` rules.
- The model reads the union of seven editions, edition 4 included, and allows
  a complex instance wherever any edition lets the entity combine:
  `PartialEntity` gains a variant for 82 entities that were modeled already
  (such as `CartesianPoint`, `Circle` and `Line`), and references such as
  `CartesianPointRef`, `Axis2Placement3dRef`, `CoordinatesListRef` and
  `UncertaintyMeasureWithUnitRef` gain a `Complex` arm.
  `GeometricToleranceTargetRef` gains edition 4's shape aspect relationships.
  The scene reads a complex point, mesh coordinate list or uncertainty from its
  parts, and reports a complex placement or datum reference it cannot follow.
- `Ap242Author` constructors take edition 4's type where it is narrower than
  the model's, an `Ap242…Ref` or a model reference such as
  `PropertyDefinitionRef`:
  `add_shape_definition_representation`,
  `add_advanced_brep_shape_representation`,
  `add_manifold_surface_shape_representation`, `add_advanced_face`,
  `add_complex_triangulated_face`, `add_compound_representation_item`,
  `add_datum_reference_compartment`, `add_datum_reference_element`,
  `add_draughting_model`,
  `add_mechanical_design_geometric_presentation_representation`,
  `add_mechanical_design_shaded_presentation_representation`,
  `add_shape_dimension_representation`,
  `add_shape_representation_with_parameters`,
  `add_shape_aspect_deriving_relationship`,
  `add_constructive_geometry_representation_relationship`,
  `add_cc_design_approval` and
  `add_representation_relationship_with_transformation`.
  Two arguments edition 2 allowed are no longer taken: a face other than a
  face surface as a complex triangulated face's `geometric_link`, and a
  `list_item_defined_transformation` as a transformation operator.
- Constructors also take a narrower type where an edition 4 `WHERE` rule
  limits what an attribute, or each of its elements, may reference, for every
  instance or by the instance's own type:
  - `add_styled_item`, `add_over_riding_styled_item`,
    `add_context_dependent_over_riding_styled_item`,
    `add_annotation_occurrence` and `add_draughting_annotation_occurrence`
    (`item`; edition 4 no longer exempts a context-dependent over-riding
    styled item)
  - `add_length_measure_with_unit`, `add_positive_length_measure_with_unit`,
    `add_mass_measure_with_unit`, `add_plane_angle_measure_with_unit`,
    `add_positive_plane_angle_measure_with_unit` and
    `add_ratio_measure_with_unit` (`unit_component`)
  - `add_product_definition_occurrence`, `add_product_definition_shape`,
    `add_constructive_geometry_representation`,
    `add_definitional_representation`,
    `add_tessellated_shape_representation`,
    `add_geometrically_bounded_surface_shape_representation`,
    `add_geometrically_bounded_wireframe_shape_representation`,
    `add_surface_curve`, `add_intersection_curve`, `add_seam_curve`,
    `add_bounded_surface_curve`, `add_composite_curve_segment`,
    `add_oriented_edge`, `add_oriented_closed_shell`,
    `add_configuration_effectivity`, `add_geometric_curve_set`,
    `add_leader_terminator`, `add_annotation_occurrence_associativity`,
    `add_measure_qualification` and `add_camera_usage`

  Rules on one indexed element, on two attributes together or on a path
  through another entity are not checked. Edition 4's
  `CONSTRUCTIVE_GEOMETRY_REPRESENTATION.WR2` asks each item to be exactly one
  of a list that names supertypes with their subtypes, which would leave out a
  cartesian point, a line, a circle or a plane; this is a known issue of the
  edition, and the rule is read as asking for at least one.
- `add_complex` and the self-referencing constructors check the same
  narrowings at run time, each element of a set included. The parts of a
  complex argument count together: it is rejected with
  `AuthorError::NarrowedReference` if a part is of a type the rule excludes,
  or if the rule asks for exactly one of several types and its parts are of
  more than one. A rule that depends on the instance's own type is checked
  against its parts, so `DRAUGHTING_ANNOTATION_OCCURRENCE.WR7` applies where a
  part is an annotation text occurrence.
- `add_complex` rejects a part of an entity AP242 declares `ABSTRACT` unless a
  part of one of its subtypes is beside it, with `AuthorError::InvalidComplex`.
- `StepBuilder` marks a part's mesh as an alternative representation of its
  shape when the part also has a solid, with a `NAME_ATTRIBUTE` 'alternative
  shape representation' on the `SHAPE_DEFINITION_REPRESENTATION` that binds
  it, as the MBx-IF Recommended Practices for Alternative Shapes (1.0)
  describe. A part with meshes only is not marked.
- Attributes that every STEP edition narrows with a redeclaration now have the
  narrower type in the model, so reading and `Ap242Author` both take only
  what the schema allows there: for example
  `PresentationRepresentation::context_of_items`
  (`GeometricRepresentationContextRef`),
  `CameraUsage::mapping_origin` (`CameraModelRef`) and
  `FeatureForDatumTargetRelationship::related_shape_aspect`
  (`DatumTargetRef`).
- Attributes an older edition declares wider than AP242 now have the wider
  type in the model, so reading keeps what any edition allows, while the
  constructors still take AP242's: a geometric tolerance's `magnitude`
  (`Option<MeasureWithUnitRef>`) and `unit_size`,
  `ProjectedZoneDefinition::projected_length` (`MeasureWithUnitRef`), a
  styled item's `item` (`StyledItemTargetOrRepresentationItemRef`), and
  `ConstructiveGeometryRepresentationRelationship::rep_1`
  (`RepresentationOrRepresentationReferenceRef`).
- `MappedInstance::solids`, `surface_models`, `geometric_sets` and
  `mapped_children` follow a plain `SHAPE_REPRESENTATION_RELATIONSHIP` to an
  equivalent representation, as `ProductDef::solids` does. Neither crosses a
  relationship a `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION` uses any more: it
  relates a component to its assembly, and could pull the assembly's items
  into a part.
- `Point` also covers `APLL_POINT`, `APLL_POINT_WITH_SURFACE` and a complex
  instance with a `CARTESIAN_POINT` part: `Vertex::point`, `Scene::all_points`,
  `SetElement::Point` and `FeatureGeometry::Point` give them, where they used
  to give `None` or `Other`, so `Point::key` is no longer always a
  `CARTESIAN_POINT`. A complex curve (a rational B-spline) in a geometric set
  or a feature's geometry is a `Curve`, where it used to be `Other`.
- `Feature::geometry` also gives the geometry of a feature's components: a
  composite feature or a datum feature usually has none of its own, and its
  geometry is on the shape aspects that plain `SHAPE_ASPECT_RELATIONSHIP`s
  name as its components, and on theirs in turn. Such features used to give
  nothing. Any feature also gives the items a plain
  `ITEM_IDENTIFIED_REPRESENTATION_USAGE` names, as some of NIST's AP242 test
  files link a feature to its faces.

### Removed

- The constructors of the entities AP242 edition 4 declares `ABSTRACT`,
  which exist only as part of an instance of a subtype:
  `add_action_assignment`, `add_action_request_assignment`,
  `add_approval_assignment`, `add_camera_model`,
  `add_date_and_time_assignment`, `add_document_product_association`,
  `add_document_reference`, `add_expression`,
  `add_external_identification_assignment`, `add_founded_item`,
  `add_general_datum_reference`, `add_generic_expression`,
  `add_generic_literal`, `add_generic_product_definition_reference`,
  `add_geometric_tolerance`, `add_group_assignment`,
  `add_identification_assignment`, `add_literal_number`,
  `add_numeric_expression`, `add_person_and_organization_assignment`,
  `add_presented_item`, `add_security_classification_assignment`,
  `add_simple_generic_expression`, `add_simple_numeric_expression`,
  `add_tessellated_face`, `add_tessellated_item`,
  `add_tessellated_surface_set`, `add_texture_style_specification` and
  `add_texture_style_tessellation_specification`. Use a subtype's
  constructor, or `add_complex` with a subtype part beside the abstract one.
  `GENERIC_PRODUCT_DEFINITION_REFERENCE`, `TEXTURE_STYLE_SPECIFICATION` and
  `TEXTURE_STYLE_TESSELLATION_SPECIFICATION` can no longer be authored:
  step-io models none of their subtypes that are not themselves `ABSTRACT`.
- `ANNOTATION_FILL_AREA_OCCURRENCE` and `ANNOTATION_SYMBOL`, with their
  constructors (`add_annotation_fill_area_occurrence`,
  `add_annotation_symbol`, `add_annotation_symbol_cyclic`) and their arms in
  `EntityKey`, `PartialEntity` and the reference enums. Every edition requires
  them to reference types step-io does not model, so a standard instance was
  already dropped when read.
- `StyledItemTargetRef` and
  `ConstructiveGeometryRepresentationOrShapeRepresentationRef`, replaced by
  `StyledItemTargetOrRepresentationItemRef` and
  `RepresentationOrRepresentationReferenceRef` in the model, and by
  `Ap242StyledItemItemRef` and `ShapeModelRef` in the constructors.
- `add_oriented_edge_cyclic`, `add_oriented_closed_shell_cyclic`,
  `add_product_definition_shape_cyclic`,
  `add_product_definition_occurrence_cyclic`,
  `add_annotation_placeholder_occurrence_cyclic`, `add_camera_image_cyclic`
  and `add_camera_image3d_with_scale_cyclic`: AP242's types and `WHERE` rules
  do not let these entities reference themselves.

### Fixed

- `read()` drops an entity, and reports a `NonstandardReference`, when a
  reference in an attribute every edition narrows falls outside the narrower
  type, also inside a complex instance, or when a reference points at a
  complex instance none of whose parts the schema allows there. Such entities
  used to be kept; the second kind lost the reference from the scene without
  a report.
- `read()` keeps a geometric tolerance whose magnitude, unit size or
  projected length is a plain `MEASURE_WITH_UNIT`, and a styled item that
  styles a representation item outside AP242's `styled_item_target`, as AP203
  and AP214 allow; these used to be dropped. `Tolerance::magnitude` reads such
  a magnitude when its value is a length measure.
- `read()` repeats its drop pass until no kept entity fails, where it used to
  stop after three rounds and could leave a dropped entity in the model.
- The scene reports what it cannot follow in `Scene::warnings`, naming the
  handle, where it used to leave it out silently: for example a bare `FACE`,
  `EDGE` or `VERTEX`; a topology item, product, style or measure written as a
  complex instance it cannot read; a curve or surface `to_nurbs` cannot
  convert; an assembly usage or placement of a form it does not read; and a
  length or angle unit it cannot read.
- The scene reads a measure written as a complex instance, as NIST's test
  files write dimensions and tolerances, from its `MEASURE_WITH_UNIT` part:
  `Dimension::value`, `Tolerance::magnitude`, a curve width and a
  conversion-based unit's factor. The first two used to give `None` for one.
  `Dimension::value` also skips a measure item named `upper limit` or
  `lower limit`; it used to take the first item, a limit when one comes before
  the nominal value. `Scene::units` reads a conversion factor given as any
  subtype of `MEASURE_WITH_UNIT`.
- A shape aspect written as a complex instance with a `SHAPE_ASPECT` part, as
  NIST's AP242 test files write a composite datum feature, is a `Feature` of
  kind `FeatureKind::Complex`: `Scene::all_features`, `ProductDef::features`,
  `Datum::datum_feature`, `Dimension::features` and `Tolerance::feature` give
  it, and a dimension or tolerance on it belongs to its part. It used to be
  reported and left out.
- The assembly tree follows a `NEXT_ASSEMBLY_USAGE_OCCURRENCE` that names a
  definition through a `PRODUCT_DEFINITION_OCCURRENCE`, as edition 4 may write
  it; such a component used to drop out of the tree, and its definition to
  show as a root. `ProductDef::children`, `parents` and `occurrences` give a
  usage whose two ends are the same definition once, not twice.
- `ProductDef::tolerances` includes a tolerance on a dimension or on a
  relationship between shape aspects, plain or complex, under each part a
  feature it joins is on, as `ProductDef::dimensions` places a dimension. Such
  a tolerance used to belong to no part.
- The presentation accessors (`color`, `transparency`, `width`, `line_font`,
  `layer`, `is_visible`) also read the subtypes of `STYLED_ITEM`, such as the
  annotation occurrences that style PMI, and a complex instance with a
  `STYLED_ITEM` part. An `OVER_RIDING_STYLED_ITEM` now beats the styled item it
  overrides, where it used to be ignored; a
  `CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM` is still not applied, as it
  holds only in its assembly context. Overrides that form a cycle are reported
  and set aside. A bare `PRE_DEFINED_COLOUR` gives its colour.
- An `AXIS2_PLACEMENT_3D` without a reference direction takes the one STEP
  defines, `[0, 1, 0]` when the axis is along X and `[1, 0, 0]` otherwise; the
  scene always used `[1, 0, 0]`, so on an X axis `Transform::matrix` and
  `to_nurbs` gave `None`. The frame is also computed from the values as
  written, so an axis off X by floating-point noise, or a very short or very
  long one, no longer gives a degenerate or wrong frame.
- `Face::to_nurbs` converts a face on a `SURFACE_OF_LINEAR_EXTRUSION` of a
  `LINE`, where it used to give `None`.
- `Edge::to_nurbs` gives a closed edge with `same_sense` false the other way
  round; it used to follow the curve.
- `Mesh::points` gives no points, and reports it, when a `pnindex` entry falls
  outside the coordinate list; it used to skip the entry, shifting every later
  vertex. `Mesh::normals` counts per-vertex normals against `pnindex`.
- `Scene::units` reports a conversion-based unit defined through itself,
  which used to overflow the stack.
- `Datum::datum_feature` also finds a `DIMENSIONAL_SIZE_WITH_DATUM_FEATURE`,
  and `MeshGroup::solid` follows a shell linked through an
  `ORIENTED_CLOSED_SHELL`.
- `Ap242Author` checks the size of a list held in a SELECT, with
  `AuthorError::Cardinality`: a `COMMON_DATUM_LIST` needs at least two
  elements, a `LIST_REPRESENTATION_ITEM`, `SET_REPRESENTATION_ITEM` or
  `SET_ITEM_DEFINED_TRANSFORMATION` at least one. It used to check only the
  elements.
- `add_person_and_organization_address` takes exactly one element in
  `organizations` and in `people`, as AP242 requires, and rejects more with
  `AuthorError::Cardinality`; it used to accept them.

## [0.3.1] - 2026-11-18

### Added

- `parser::stream()` reads a file one raw entity at a time, in file order.
  The `Stream` it returns is an iterator of entities and shows the header,
  schema, `ANCHOR` and `REFERENCE` sections up front and the parser's
  warnings so far; any error, including a file that does not end as Part 21
  requires, is its last item. It holds one entity at a time, so apart from
  the warnings it collects, the memory it takes does not grow with the file.
  Unlike `parser::parse()`, it does not check that each id appears once.

### Changed

- `parser::parse()` gathers the file's entities in one list on the way to
  the `Graph`, where it used to fill two, so parsing a large file takes less
  memory at its peak.

## [0.3.0] - 2026-10-21

0.3.0 reshapes the public API: each item has one path, the model is read-only
outside the crate, reading and writing stream, and many scene and builder
methods take or return different types. Changed and Removed below say what to
write instead.

### Added

- `Orientation` (`Forward` or `Reversed`) says which way a face, a face's
  boundary loop, an edge in a loop, or a shell in a solid is used. Reading
  and authoring both use it, so an orientation read from a file can be
  passed straight to `StepBuilder`.
- `Report::parse_warnings` lists what the parser repaired or skipped while
  reading, such as a blank attribute or an undecodable string escape. `read()`
  used to discard these.
- `ParseWarning` implements `Display`, printing a one-line message with the
  line and column, and is re-exported as `step_io::ParseWarning`.
- `ParseWarning` gains two warnings for strings: `MalformedStringEscape`, for
  an escape that cannot be decoded and is kept as written, and
  `LowercaseHexEscape`, for a hex escape with lower-case digits, which is
  decoded all the same.
- `PARABOLA` is read and written. A file using one used to lose the curve,
  and with it the edges and faces built on it; Open CASCADE writes a
  parabola wherever a plane cuts a cone parallel to a side.
- `CurveKind::Parabola` gives a parabola with its focal distance.
- `to_nurbs()` converts parabolas and hyperbolas exactly: the span of an
  edge, a trimmed curve or a composite curve's segment becomes a quadratic
  B-spline for a parabola and rational quadratic pieces for a hyperbola. A
  trim given as a point is followed rather than its parameter: writers
  disagree on a parabola's parameter, Open CASCADE writing `2F·u` where the
  standard has `u`.
- `to_nurbs()` converts a `DEGENERATE_TOROIDAL_SURFACE` — a torus whose tube
  crosses its axis — exactly: only the part its `select_outer` picks, the
  outer lobe (`.T.`) or the inner spindle (`.F.`), on the torus's own
  parametrization, so a face's `same_sense` keeps its meaning.
- `to_nurbs()` converts an `OFFSET_SURFACE` exactly when its basis is a
  plane, cylinder, cone, sphere or torus: the offset is the same kind of
  surface — a plane moved along its normal, the others with their radius
  changed — and a face on one converts as a face on that surface would. An
  offset that would turn the surface inside out or grow a torus tube past
  the axis is not converted, nor is an offset of a free-form surface, which
  has no exact rational form.
- `Surface::basis_surface()` gives the surface an `OFFSET_SURFACE` is offset
  from, so a kernel can build the offset from it and the distance.
- `Shell` is a shell of a solid or of a surface model, closed or open
  (`is_closed()`). `Solid::outer()` gives the outer shell and
  `Solid::voids()` each cavity's shell, both with the `Orientation` the
  solid uses the shell in: `Reversed` when it is reached through an
  `ORIENTED_CLOSED_SHELL` with `.F.`, as Open CASCADE writes every cavity,
  while other writers keep `.T.`. A face in a shell points the way its own
  orientation and the shell's combine to. A shell reaches back to its
  `solid()` or `surface_model()` and has colour, transparency, layer and
  visibility; `Face::shell()` gives the shell listing a face.
- `SurfaceModel` is a surface body (`SHELL_BASED_SURFACE_MODEL`) with its
  `shells()`, each with the `Orientation` the model uses it in, its `faces()`,
  and colour, transparency, layer and visibility. `Scene::all_surface_models()`
  lists them, and `ProductDef::surface_models()` and
  `MappedInstance::surface_models()` reach them from a part, through manifold
  surface representations and the representations bridged to them;
  `ProductDef::solids()` and `MappedInstance::solids()` now follow the same
  representations.
- `GeometricSet` is a `GEOMETRIC_SET` or `GEOMETRIC_CURVE_SET` — a wireframe,
  a sketch, a set of points kept outside any b-rep. Its `elements()` are
  `SetElement`s: a `Curve`, a `Point`, or anything else by key. It has colour,
  layer and visibility. `Scene::all_geometric_sets()` lists them, and
  `ProductDef::geometric_sets()` and `MappedInstance::geometric_sets()` reach
  them from a part.
- Presentation on more handles: `Edge` reads the curve style applied to the
  `EDGE_CURVE` itself (`color()`, `width()`, `line_font()`), `Point` reads a
  point style's marker colour, `Mesh` and `MeshGroup` read colour and
  transparency, and these, together with `Curve`, have `layer()` and
  `is_visible()`.
- `FeatureGeometry::Mesh` and `FeatureGeometry::GeometricSet` give a feature's
  display mesh or geometric set, which used to come back as `Other`.
- `Bound::vertex()` gives the vertex of a `VERTEX_LOOP` boundary, such as a
  cone's apex, which has no edges.
- `Curve::curve_3d()` reaches the 3D curve of a `SURFACE_CURVE`,
  `SEAM_CURVE`, `BOUNDED_SURFACE_CURVE` or `INTERSECTION_CURVE` as a `Curve`;
  this used to take the raw model.
- Every scene handle has a `key()` — `Contributor` and `Approver` gain one —
  and implements `Debug`, printing its type and key.
  `FeatureGeometry` and `Target` implement `Debug` as well, and
  `FeatureGeometry` is `Clone` and `Copy`.
- `Version::product()` reaches the product a version belongs to.
- `EntityKey::keyword()` gives the STEP keyword of the entity type a key
  names, such as `ADVANCED_FACE`, or `None` for a complex instance.
- `CurveInput::Parabola` and `CurveInput::Hyperbola` let `StepBuilder::edge`
  write an edge along a parabola or a hyperbola branch. Its `same_sense` says
  whether the edge runs with the curve's parameter, found from the vertices;
  a zero focal distance, a semi-axis that is not positive, or vertices at the
  same parameter are refused with `AuthorError::InvalidInput`.
- `StepBuilder::part_ids()` gives the `PRODUCT`, version, `PRODUCT_DEFINITION`
  and `PRODUCT_DEFINITION_SHAPE` the builder made for a part (`PartIds`), so
  that what the builder does not cover, such as a property or a shape
  aspect, can be attached through `author()`.
- The `Ap242Author` constructors, and `add_complex` for the parts of a complex
  instance, check the size of a list nested in an aggregate as they check
  the aggregate's: a row of B-spline control points or weights, a triangle
  strip or fan, a line strip. A row of one control point is refused with
  `AuthorError::Cardinality`, and so is a triangle strip of two points.

### Changed

- `read()` and `parser::parse()` take any `std::io::Read` — a `File`, a
  `&[u8]`, … — and read it a chunk at a time, so the file is never held in
  memory. They used to take the whole file, `read()` as bytes and `parse()`
  as a `&str`: pass `File::open(path)?` instead of `&std::fs::read(path)?`,
  and `text.as_bytes()` for text already in memory. A failing input is the
  new `Error::Io`, which holds the input's `std::io::Error`.
- `read()` streams the file instead of holding all of it as raw entities
  until the model is built, and takes less than half as long: a 110 MB file
  of one million entities now reads in 0.7 s instead of 1.7 s, and the
  process peaks at about 115 MB of memory instead of 760 MB (with the
  smaller model described below). It reads the same entities as before.
- The `Graph` that `parse()` returns takes about 40% less memory, 300 MB
  instead of 480 MB for the 110 MB file above, as its attribute lists are
  allocated at their exact length.
- Each entity, with the blanks and comments before it, reads as UTF-8 when
  its bytes are valid UTF-8 and as ISO 8859-1 otherwise; the whole file used
  to read one way or the other. A UTF-8 file with one broken character now
  reads the rest of its text correctly instead of reading all of it as
  ISO 8859-1. In ISO 8859-1 text a `Span` now counts the file's bytes; it
  used to count those of a decoded copy.
- Section markers (`HEADER`, `DATA`, `ENDSEC`, …) ignore ASCII case only, so
  `ENDſEC` no longer reads as `ENDSEC`.
- Strings are decoded when read: `\X2\…\X0\`, `\X4\…\X0\`, `\X\HH`,
  `\S\` and `\\` become the characters they stand for, and line breaks that
  writers insert to wrap long strings are dropped. `parse()` and `read()`
  return the decoded text, so code that decoded these escapes itself should
  stop doing so.
- A file whose `FILE_SCHEMA` names no schema reads as `ApFamily::Other`; it
  used to read as AP214, which was `ApFamily`'s default. `ApFamily` has no
  default now.
- `SchemaId::raw` is the `Vec<String>` of `FILE_SCHEMA` names, empty when the
  file gives none.
- `SchemaId` prints only what the file pins, `AP214` or `AP214 (CD)` rather
  than `AP214 ed? (?)`, and an unrecognised schema prints its names rather
  than `unrecognized schema`.
- `Report`'s counts are `entities_read`, `entities_added` and
  `entities_kept` (were `n_in`, `n_synth` and `validated`), and
  `DropReason::key` is `DropReason::detail`. `DropKind` and `DropReason`
  implement `Display` (`cascade: via-dangling`).
- `Report::normalized` (was `norm`) lists each note with the id of the
  entity it fixed, in the order of the entities in the file; it used to list
  the notes alone, the entity-specific fixes first and the generic ones
  after, each in id order. The entity-specific notes read as sentences like
  the others (`missing surface colour set to an unspecified COLOUR`).
- `Report::dropped` is sorted by entity id.
- An entity dropped because it references an entity that normalization
  dropped now carries that entity's reason in its cascade label, such as
  `via-required reference is missing`, instead of `via-dangling`, which now
  means only a reference to an id the file does not define.
- `Error::DuplicateEntityId` gives the `line` of the repeat and the
  `first_line` of the entity it repeats instead of a `span`.
- `Error` no longer implements `Clone` and `PartialEq`, as `Error::Io` holds
  an `std::io::Error`; match on its variants instead. Its message includes
  a wrapped lexical or input error's, and `source()` is `None`, so an error
  chain prints each message once.
- `Error::UnexpectedToken` names the token `found` as a `String`, about as
  written in the file (`FOO`, `')'`, `#12`), instead of a `TokenKind`, and
  the message quotes a punctuation mark it expected (`expected ';'`).
- A string the file never closes is `LexErrorKind::UnterminatedString` and
  a malformed binary literal `InvalidBinary`; both used to be
  `UnexpectedCharacter`.
- `Span::start` and `Span::end` are `u64`, so offsets past 4 GB stay exact on
  32-bit targets.
- These types are `#[non_exhaustive]`, so later variants and fields can be
  added without a breaking release: the enums `Error`, `LexErrorKind`,
  `ParseWarning`, `AuthorError`, `DropKind`, `ApFamily`, `Stage`,
  `CurveKind`, `SurfaceKind`, `FeatureKind`, `ToleranceKind` and
  `FeatureGeometry`, which a `match` covers with a wildcard arm, and the
  structs `Report`, `DropReason`, `LexError`, `SchemaId`, `FileHeader`,
  `parser::Graph`, `Units`, `Unit` and `ApprovalDate`, whose fields read as
  before but which can no longer be built with a struct literal outside
  step-io.
- Each public item has one path. The generated model is `step_io::model`
  (was `step_io::generated::model`, and `generated::resolve` for the
  `…RefView` types). The `reader`, `emit`, `header`, `refgraph` and
  `generated` modules are private: what they held is at the crate root.
  `scene`'s submodules are private and all their types are at `scene::`,
  such as `scene::Face` (was `scene::geometry::Face`) and `scene::ProductDef`
  (was `scene::product::ProductDef`). `build` no longer re-exports
  `NurbsCurve`, `NurbsSurface` and `Rgb`; use `scene::`. `StepBuilder`,
  `StepModel` and `EntityKey` stay at the crate root as well as in their
  modules.
- The `parser` module keeps what reading a raw file needs: `parse`, `Graph`
  and its entity types, the `Span` that errors carry, and
  `MAX_NESTING_DEPTH`. `Error`, `LexError`, `LexErrorKind`, `ParseWarning`,
  `SchemaId`, `ApFamily` and `Stage` are at the crate root only.
- The model is read-only outside the crate. Its per-type entity lists
  (the `…_arena` fields) and `Arena` are no longer public; read the model
  with `model.all::<T>()`, which lists the entities of type `T` with their
  ids (was `model.t_arena.items`), and `model.get(id)` or `model[id]` (was
  `model.t_arena.get(id.0)`), through the new `Entity` and `EntityId`
  traits. New entities enter only through the `Ap242Author` constructors,
  which check them; pushing to an arena skipped the checks, and a model
  changed that way could make `write` panic or write a non-conforming file.
- Entity ids are 32-bit: each `…Id` wraps a `u32`, and references and
  `EntityKey` take 8 bytes instead of 16. A file of more than about four
  billion entities fails to read with the new `Error::TooLarge`.
- String fields of the generated model are `Text`s: indices into the
  model's text table, which stores each distinct string once instead of
  allocating every field (a typical file repeats a few hundred distinct
  strings, such as `NONE`, across a million fields). Read one with
  `model.text(e.name)` instead of `&e.name`; the scene handles' `name()` and
  the like still return `&str`. `MeasureValue`, `StringSelectValue` and
  `IntMeasureValue` hold `Text`s too; for values built directly, such as
  complex parts, make the `Text` with the new `Ap242Author::text`.
- A list of at most three reals — a point's `coordinates`, a direction's
  `direction_ratios`, a mesh vertex or normal — is a `Reals3` held inline
  instead of a `Vec<f64>`, so it no longer allocates. It reads as a `&[f64]`;
  build one from an array with `.into()` or from a slice with
  `Reals3::from_slice`. `Ap242Author` takes `Reals3` for these fields and
  now also checks the length of each inner list, such as a mesh vertex.
- On read, such a list with more than three values is dropped as a
  nonstandard value (`list has more values than its type allows`).
- The types of a complex instance take Part 21's names: `ComplexEntity`
  (was `ComplexUnit`) and its `ComplexEntityId`, `PartialEntity` (was
  `UnitPart`) for each entity type it combines, and `EntityKey::ComplexEntity`.
  They hold every complex instance, not only units.
- `StepModel::ref_graph()`, which the scene handles build on first use,
  holds its index in two flat arrays instead of a map of lists: for a model
  of one million entities it takes 16 MB instead of 97 MB and builds in
  13 ms instead of 67 ms. `RefGraph::referrers()` returns the same entities
  in the same order.
- A hyperbola's `CurveKind` is `Hyperbola`, with its semi-axes, instead of
  `Other("HYPERBOLA")`.
- A degenerate torus's `SurfaceKind` is `DegenerateToroidal` instead of
  `Other("DEGENERATE_TOROIDAL_SURFACE")`.
- An offset surface's `SurfaceKind` is `Offset` instead of
  `Other("OFFSET_SURFACE")`.
- `Face::same_sense()` is replaced by `Face::orientation()`, and
  `Bound::orientation()` and `Bound::oriented_edges()` return `Orientation`
  instead of `bool`. `Edge::same_sense()`, which relates an edge to its curve,
  stays a `bool`.
- `Solid::voids()` returns an iterator of `(Shell, Orientation)` pairs, one
  per cavity, instead of a `Vec` of face lists. It used to drop the
  orientation, so a cavity's faces could not be told to point into the
  hole. Use `shell.faces()` for the faces.
- `Scene::dimensions()`, `tolerances()`, `datums()` and `features()` are
  renamed `all_dimensions()`, `all_tolerances()`, `all_datums()` and
  `all_features()`, as every other model-wide list is named `all_*`. The
  same names on a `ProductDef` stay as they are.
- Every method that leads from a handle to any number of other handles
  returns an iterator. These used to return a `Vec`: `MeshGroup::meshes`,
  `Product::{contributors, approvals, documents, security_classifications,
  versions}`, `ProductDef::{contributors, approvals, documents,
  security_classifications}`, `assigned_targets` on `Contributor`,
  `Approval`, `Document` and `SecurityClassification`, `Approval::approvers`,
  `MappedInstance::{solids, mapped_children}`, `Tolerance::datums`,
  `Dimension::features` and `Feature::geometry`. The order is the same; add
  `.collect::<Vec<_>>()` where a list is needed.
- `ProductDef::version()` returns the `Version` handle instead of its id
  string; call `.id()` on it for the label.
- `Scene::warnings()` returns `SceneWarning`s instead of strings. Each names
  the entity it concerns — the handle whose method ran into it — beside the
  message, and prints as the old string did, so `{w}` formatting is
  unchanged; read `.message` for the text. Asking the same handle again no
  longer repeats a warning.
- `StepBuilder::new()`, `part()`, `part_with()`, `person_and_org()`,
  `document()`, `security()` and `finish()` return their value instead of a
  `Result`: nothing they are given can break a rule, so they could fail only
  through a bug in step-io, and panic then. Drop the `?` or `.unwrap()`, as
  in `let part = b.part("wheel");`. `StepBuilder` implements `Default`.
- `StepBuilder::face` takes an `Orientation` instead of the `same_sense`
  boolean, and `FaceBoundInput` holds an `Orientation` in each edge pair and
  in its `orientation` field instead of a boolean. The file written is
  unchanged. Replace `true` with `Orientation::Forward` and `false` with
  `Orientation::Reversed`.
- `StepBuilder` holds the file header as a `FileHeader` from the start,
  stamped with the time and `step-io <version>`; read it with `header()` and
  fill it through `header_mut()`. `HeaderInput` and `StepBuilder::header(&…)`
  are removed: write `b.header_mut().file_name = "wheel.step".into();` for
  `b.header(&HeaderInput { file_name: Some("wheel.step".into()), .. })`, and
  `time_stamp = String::new()` for a blank stamp. A header read from another
  file can be passed in whole.
- `FileHeader::descriptions` keeps each `FILE_DESCRIPTION` entry, as
  `authors` and `organizations` do; `description` used to join them into
  one string.
- `StepBuilder::hide_layer()` refuses a layer id this builder does not hold
  with `AuthorError::DanglingRef`, and so returns a `Result`; `finish()` used
  to catch it.
- `StepBuilder::place` refuses a placement that would make an assembly
  contain itself, the part placed being the assembly or already containing
  it, with `AuthorError::CyclicAssembly`. The standard forbids such cycles,
  and a reader following one may never stop.
- `StepBuilder` refuses a NURBS curve or surface that breaks the standard's
  B-spline rules (degree at least 1, more control points than the degree,
  knot count, knots that never decrease, knot repeats, one positive weight
  per control point) and a mesh without triangles, with an index past its
  points, or with per-vertex normals that do not match the points in number,
  with the new `AuthorError::InvalidInput`.
- `StepBuilder` writes `APPLICATION_PROTOCOL_DEFINITION` with year 2020 (AP242
  edition 2) instead of 2011. Readers ignore the value; only the output text
  changes.
- The `Ap242Author` constructors take their strings as `&str`, an optional
  one as `Option<&str>`, and `add_person`'s name lists as `Option<&[&str]>`,
  instead of `String`s: write `a.add_product("p1", "part", None, …)` rather
  than `"p1".to_owned()`.
- The `Ap242Author` constructors check that a complex instance given for a
  reference is of a fitting type: a unit is refused where a curve belongs,
  with `AuthorError::InvalidComplex`. They used to check only that it
  existed.
- `StepBuilder::finish()`, `Ap242Author::finish()` and
  `Ap242Author::finish_with_header()` return the finished `StepModel`
  instead of its text. Write it with
  `step_io::write(&b.finish(), File::create(path)?)?`, or into a
  `Vec<u8>` to get the text.
- `write()` takes the output — a `File`, a `&mut Vec<u8>`, … — and writes
  the text to it 64 KB at a time instead of returning it as a `String`, so
  the text is never held in memory: writing a 90 MB file of one million
  entities takes about 30 MB on top of the model instead of 310 MB, in the
  same time. The output is flushed at the end, so a `File` needs no
  `BufWriter`, and a failing output is returned as an `std::io::Error`.
- Strings are written in plain ASCII, as Part 21 requires: every character
  other than printable ASCII becomes a `\X2\` or `\X4\` escape, and `\`
  becomes `\\`. A string of printable ASCII with no backslash is written as
  before.
- Documentation and the crate description present step-io as STEP I/O for
  3D CAD applications rather than for CAD kernels.

### Removed

- The `step_io::Result` alias; write `Result<T, step_io::Error>`.
- `SchemaId::synthetic()`, the `SchemaId::raw()` method (read the `raw`
  field) and `NonEmptyStringList`.
- From `parser`: `parse_bytes` (use `parse`), `Parser`, `Lexer`, `tokenize`,
  `Token`, `TokenKind`, `Span::slice`, `schema::identify_schema` (a file's
  schema is `model.header().schema`, or `Graph::schema` from `parse`), and
  the `entity`, `lexer`, `p21` and `schema` submodules.
- The generated enums' `parse` and `token` and the reference enums'
  `from_any`. `resolve` and `entity_key` stay.

### Fixed

- step-io builds on Rust 1.85, the minimum supported Rust version it declares.
  Versions 0.1.0 through 0.2.5 used a Rust 1.88 feature and did not build on
  1.85.
- `Occurrence::transform()` places components correctly in assemblies whose
  placement relationship lists the assembly's representation first, as
  SolidWorks writes them. It used to return the inverse placement there.
  `from` is now always the frame in the component and `to` the frame in the
  assembly. A placement whose order cannot be decided is read component-first
  and reported in `Scene::warnings`.
- `StepBuilder` writes assembly placements the way the standard requires.
  Each part placed in an assembly gets a geometric context of its own, the
  frame a component is placed at is an item of the assembly's
  representation, and the transformation starts from the component's
  origin. Placements land where they did before, and a file without
  placements is written unchanged.
- `to_nurbs()` no longer panics or runs out of memory on broken or hostile
  values in a file. It returns `None`, with a warning in
  `Scene::warnings`, for a B-spline of degree 0 or above 25, one with fewer
  control points than its degree needs, one whose knot multiplicities do not
  add up to its control points, a circle or ellipse trimmed at angles too
  large to subtract, and a B-spline trimmed outside its parameter range.
- A circle or ellipse trimmed more than a full turn apart converts to the
  arc within one turn, as Open CASCADE reads it. It used to wind round as
  many times as the angles said, and a trim like `1.E17` never finished.
- `Scene::root_definitions()` no longer lists a
  `PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS` that an assembly uses as a
  component; it only checked plain `PRODUCT_DEFINITION` components, so such a
  part showed both under its assembly and as a root of its own.
- `Product::contributors()`, `approvals()`, `documents()` and
  `security_classifications()` reach metadata on a
  `PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS` definition, and
  `documents()` the documents such a definition lists itself, as the same
  methods on a `ProductDef` already did; they used to look only at plain
  `PRODUCT_DEFINITION`s.
- `Feature::geometry()` returns a `FACE_SURFACE` as a `Face` and a
  `BREP_WITH_VOIDS` as a `Solid`, and `Mesh::face()` reaches a linked
  `FACE_SURFACE`. They used to give `Other` and `None`.
- `StepBuilder` and `Ap242Author` refuse a NaN or infinite real with the new
  `AuthorError::NonFiniteReal`. They used to write it as `NaN` or `inf`,
  which Part 21 has no spelling for, so the file could not be read back.
- The `Ap242Author` `add_*_cyclic` constructors check aggregate sizes, as
  the other constructors do; an empty `SET [1:?]` used to pass.
- `Face::to_nurbs()` reads a cone's half-angle in the file's plane-angle unit.
  It used to take it as radians, so a cone in a file that measures angles in
  degrees came out with the wrong radius.
- `Face::to_nurbs()` converts a cone face that closes at its apex, bounded by
  a circle and a `VERTEX_LOOP` at the apex or by the circle alone. It used to
  return `None` there for a degenerate extent.
- `read()` reports a Part 21 edition 3 `ANCHOR` or `REFERENCE` section in
  `Report::parse_warnings` (`ParseWarning::Ed3SectionDiscarded`), as it
  already did `SIGNATURE`; the model has no place for them, and they used to
  be dropped without a word. `parser::parse()` keeps them in its `Graph` as
  before.
- A face boundary that is a `POLY_LOOP`, a bare `LOOP` or a complex instance
  is reported in `Scene::warnings`; `Bound::edges()` used to come back empty
  without a word.
- `MeshGroup::solid()` finds the solid of a tessellated shell linked to a
  closed shell that the solid reaches through an `ORIENTED_CLOSED_SHELL`, a
  cavity included, as `Face::solid()` does. It used to find only an outer
  shell referenced directly.

## [0.2.5] - 2026-10-03

### Added

- `CurveInput::LineAlong(direction)` authors a straight edge along a unit
  direction the caller already holds, written bit for bit, so a kernel that
  knows the exact direction keeps it instead of the one two rounded vertex
  positions imply. A direction pointing from the end vertex back to the start
  is negated so the line runs with the edge.

### Changed

- A straight edge (`CurveInput::Line`) is written with a `VECTOR` magnitude of
  1 instead of the edge's length. The magnitude is only the line's parameter
  scale — the edge is bounded by its vertices — so readers see the same shape,
  and the value no longer carries the rounding of a length computed from two
  `f64` points. `ProfileInput::Line` already wrote 1.

## [0.2.4] - 2026-07-09

### Changed

- `StepBuilder::solid_with_voids()` now takes a `VoidShellNormals` argument
  declaring which way the void faces' normals point: `AwayFromMaterial` keeps
  them as authored (`ORIENTED_CLOSED_SHELL(..., .T.)`), `TowardMaterial`
  reverses them (`.F.`). This lets kernels pass cavity shells in their native
  orientation instead of the fixed reversal 0.2.3 applied.

## [0.2.3] - 2026-07-09

### Added

- `StepBuilder::solid_with_voids()` authors a solid with internal cavities
  (`BREP_WITH_VOIDS`), such as a hollow casting. Void solids read back like any
  other solid: `Scene::all_solids()`, `Face::solid()`, and `ProductDef::solids()`
  include them, `Solid::voids()` returns the faces of each cavity shell, and
  `StyleTarget::VoidSolid` colours, layers, and hides them.

### Changed

- `StepBuilder::mesh()` now takes `Option<SolidRef>` for the solid a display mesh
  tessellates (was `Option<ManifoldSolidBrepId>`), so a mesh can link to a plain
  solid or a `BREP_WITH_VOIDS`. Existing calls migrate with `Some(id.into())`.

## [0.2.2] - 2026-07-06

### Added

- `Datum::datum_feature()` — the physical `DATUM_FEATURE` a datum is established
  from, as a `Feature` (so its faces/edges are reachable via `Feature::geometry`).

### Changed

- `Report` drop reasons are now plain-language. `DropKind::SlotLocal`/`Nonstandard`
  are renamed to `NonstandardValue`/`NonstandardReference` (a nonstandard attribute
  *value* vs. a nonstandard *reference*), and the per-reason labels read as
  sentences (e.g. `required reference is missing`) instead of terse codes
  (`req-ref<-$`).

### Fixed

- The scene now surfaces `PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS` (the
  `PRODUCT_DEFINITION` subtype used for a part that carries documents) as a
  `ProductDef`, so such a part appears in the assembly tree with its geometry
  placed — instead of the part vanishing and its solids orphaning — and its
  documents/approvals/security are reachable.
- A `PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS` part now reports its PMI —
  `ProductDef::{features, dimensions, tolerances, datums}` resolve for the
  documented-part subtype as they do for a plain `PRODUCT_DEFINITION`, instead of
  always returning empty.

## [0.2.1] - 2026-07-06

### Fixed

- `ProductDef::solids()` now follows `SHAPE_REPRESENTATION_RELATIONSHIP`
  bridges, so a part reports its solids even when the geometry lives in a
  separate `ADVANCED_BREP_SHAPE_REPRESENTATION` — the common AP242 assembly
  layout, where those solids were previously left unattached.

## [0.2.0] - 2026-07-06

### Added

- The full Part 21 HEADER is read into the model: `model.header()` carries
  the file name, timestamp, authors, the originating CAD system, and the
  identified schema — one `FileHeader` type, shared with the write side.
- `write(&model)` — serialize a model to Part 21 text under its own header,
  losslessly.

### Changed

- The identified source schema moved from `Report.schema` to
  `model.header().schema`.

### Removed

- The write-side projection surface — `write_target`, `SchemaTarget`, and
  `LossReport`. The authoring API is AP242 by construction, so its output
  never needed projecting.
- The generated read/write plumbing (`generated::{read, write, walk,
  generic_normalize, schema}`) is crate-internal now; `generated::{model,
  resolve, author}` remain the public raw layer.

## [0.1.0] - 2026-07-04

### Added

- Read every mainstream application protocol — AP203, AP214, and AP242, legacy
  included — and write modern AP242 edition 2 (IS).
- Navigate what you read with `model.scene()` — lightweight handles over b-rep
  geometry, the assembly tree, display meshes, PMI, product metadata,
  presentation, and units.
- Author what you write with `StepBuilder`, which builds files the way kernels
  hold data; `Ap242Author` is the strict low-level layer beneath it.
- Heal non-standard input — what can be fixed is normalized, what cannot is
  dropped with a reason in a provenance `Report`, never silently.
- Run on one lean universal schema model instead of per-schema code, with
  entities that never appear in real STEP files pruned out. The generated
  coverage matrix ([`docs/entities.md`](docs/entities.md)) lists exactly what is
  read and written.

[Unreleased]: https://github.com/elgar328/step-io/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/elgar328/step-io/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/elgar328/step-io/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/elgar328/step-io/compare/v0.2.5...v0.3.0
[0.2.5]: https://github.com/elgar328/step-io/compare/v0.2.4...v0.2.5
[0.2.4]: https://github.com/elgar328/step-io/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/elgar328/step-io/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/elgar328/step-io/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/elgar328/step-io/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/elgar328/step-io/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/elgar328/step-io/compare/v0.1.0-alpha.1...v0.1.0
