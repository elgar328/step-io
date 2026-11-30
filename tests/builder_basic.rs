//! The ergonomic builder: `StepBuilder` assembles the standard AP242 file
//! skeleton (contexts, units, product chains, shape anchors) and its
//! output navigates cleanly through the read-side `Scene`.

mod common;

use step_io::{StepBuilder, read};

#[test]
fn builder_skeleton_round_trips_and_reads_back() {
    let mut b = StepBuilder::new();
    b.part("wheel");
    b.part("axle");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    // The read-side Scene is the consumer contract: products and units must
    // come back exactly as authored.
    let scene = model.scene();
    let names: Vec<&str> = scene.all_products().map(|p| p.name()).collect();
    assert_eq!(names, ["wheel", "axle"]);

    let units = scene.units();
    let length = units.length.expect("length unit");
    assert!((length.to_si - 0.001).abs() < 1e-12, "mm: {}", length.to_si);
    let angle = units.angle.expect("angle unit");
    assert!((angle.to_si - 1.0).abs() < 1e-12, "radian: {}", angle.to_si);
    assert_eq!(units.precision, Some(1.0e-7));

    // Skeleton entities present: header stamping targets and the per-part
    // shape chain.
    assert_eq!(model.all::<step_io::model::ApplicationContext>().len(), 1);
    assert_eq!(
        model
            .all::<step_io::model::ApplicationProtocolDefinition>()
            .len(),
        1
    );
    assert_eq!(
        model
            .all::<step_io::model::ShapeDefinitionRepresentation>()
            .len(),
        2
    );
    assert_eq!(model.all::<step_io::model::ShapeRepresentation>().len(), 2);
    assert_eq!(
        model
            .all::<step_io::model::ProductRelatedProductCategory>()
            .len(),
        1
    );
}

#[test]
fn builder_with_no_parts_still_emits_a_valid_file() {
    let b = StepBuilder::new();
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    let products: Vec<_> = model.all::<step_io::model::Product>().collect();
    assert!(products.is_empty(), "products: {products:?}");
    // The unit context survives as a root: units still readable.
    assert!(model.scene().units().length.is_some());
}

#[test]
fn metre_units_and_custom_uncertainty_round_trip() {
    use step_io::build::{LengthUnit, UnitsInput};

    let mut b = StepBuilder::new_with(&UnitsInput {
        length: LengthUnit::Metre,
        uncertainty: 1e-5,
    })
    .expect("builder");
    b.part("hull");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let units = model.scene().units();
    let length = units.length.expect("length unit");
    assert!(
        (length.to_si - 1.0).abs() < 1e-12,
        "metre: {}",
        length.to_si
    );
    assert_eq!(units.precision, Some(1e-5));
}

/// A centimetre or inch file: its units read as written, with nothing
/// rewritten, and its uncertainty in that unit.
fn unit_reads_back(length: step_io::build::LengthUnit, name: &str, to_si: f64) {
    use step_io::build::UnitsInput;

    let mut b = StepBuilder::new_with(&UnitsInput {
        length,
        uncertainty: 1e-4,
    })
    .expect("builder");
    b.part("gauge");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    assert!(report.normalized.is_empty(), "{:?}", report.normalized);
    assert!(
        report.kept_nonstandard.is_empty(),
        "{:?}",
        report.kept_nonstandard
    );
    let units = model.scene().units();
    let unit = units.length.expect("length unit");
    assert_eq!(unit.name, name);
    assert!((unit.to_si - to_si).abs() < 1e-12 * to_si, "{}", unit.to_si);
    assert_eq!(units.precision, Some(1e-4));
}

#[test]
fn centimetre_units_read_back() {
    unit_reads_back(step_io::build::LengthUnit::Centimetre, "CENTIMETRE", 0.01);
}

#[test]
fn inch_units_read_back() {
    unit_reads_back(step_io::build::LengthUnit::Inch, "INCH", 0.0254);
}
