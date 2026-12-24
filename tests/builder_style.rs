//! Surface colour and transparency authoring through `StepBuilder::style`,
//! read back through the Scene's presentation accessors on solids and faces.

mod common;
#[path = "common/hidden.rs"]
mod hidden;

use step_io::build::{
    CurveInput, FaceBoundInput, Frame, StyleTarget, SurfaceInput, VoidShellNormals,
};
use step_io::scene::Rgb;
use step_io::{Orientation, StepBuilder, read};

fn frame(origin: [f64; 3], axis: [f64; 3], ref_dir: [f64; 3]) -> Frame {
    Frame {
        origin,
        axis,
        ref_dir,
    }
}

/// Minimal single-face solid; returns (face, solid).
fn plate(
    b: &mut StepBuilder,
    part: step_io::build::Part,
) -> (
    step_io::model::AdvancedFaceId,
    step_io::model::ManifoldSolidBrepId,
) {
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
    (face, body)
}

#[test]
fn solid_color_round_trips() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (_face, body) = plate(&mut b, part);

    let red = Rgb {
        red: 0.8,
        green: 0.2,
        blue: 0.1,
    };
    b.style(StyleTarget::Solid(body), red, None).expect("style");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    assert_eq!(
        model
            .all::<step_io::model::MechanicalDesignGeometricPresentationRepresentation>()
            .len(),
        1,
        "styles anchored in one MDGPR"
    );

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids.len(), 1);
    assert_eq!(solids[0].color(), Some(red));
    assert_eq!(solids[0].transparency(), None);
}

#[test]
fn face_color_and_transparency_round_trip() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (face, _body) = plate(&mut b, part);

    let grey = Rgb {
        red: 0.5,
        green: 0.5,
        blue: 0.5,
    };
    b.style(StyleTarget::Face(face), grey, Some(0.3))
        .expect("style");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    let faces: Vec<_> = solids[0].faces().collect();
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].color(), Some(grey));
    assert_eq!(faces[0].transparency(), Some(0.3));

    // The style targets the face, not the solid.
    assert_eq!(solids[0].color(), None);
    assert_eq!(solids[0].transparency(), None);
}

/// Minimal solid-with-voids: a one-face outer shell and a one-face void shell
/// (read does not enforce topological closure, so this is enough to exercise
/// the `BREP_WITH_VOIDS` style path).
fn void_body(b: &mut StepBuilder, part: step_io::build::Part) -> step_io::model::BrepWithVoidsId {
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
    b.solid_with_voids(
        part,
        "hollow body",
        vec![outer],
        vec![vec![cavity]],
        VoidShellNormals::AwayFromMaterial,
    )
    .expect("void solid")
}

#[test]
fn void_solid_color_round_trips() {
    let mut b = StepBuilder::new();
    let part = b.part("hollow");
    let body = void_body(&mut b, part);

    let red = Rgb {
        red: 0.8,
        green: 0.2,
        blue: 0.1,
    };
    b.style(StyleTarget::VoidSolid(body), red, Some(0.25))
        .expect("style");
    let text = common::text(&b.finish());

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids.len(), 1);
    assert!(matches!(
        solids[0].key(),
        step_io::EntityKey::BrepWithVoids(_)
    ));
    assert_eq!(solids[0].color(), Some(red));
    assert_eq!(solids[0].transparency(), Some(0.25));
}

#[test]
fn void_solid_layer_and_hide_round_trip() {
    let mut b = StepBuilder::new();
    let part = b.part("hollow");
    let body = void_body(&mut b, part);

    b.layer("BODY", vec![StyleTarget::VoidSolid(body)])
        .expect("layer");
    b.hide(StyleTarget::VoidSolid(body)).expect("hide");
    let written = b.finish();
    hidden::check_hidden(
        written.model(),
        &[],
        &[step_io::model::StyledItemTargetOrRepresentationItemRef::BrepWithVoids(body)],
        [0, 1],
    );
    let text = common::text(&written);

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids.len(), 1);
    assert_eq!(solids[0].layer(), Some("BODY"));
    assert!(!solids[0].is_visible(), "hidden void solid");
}

#[test]
fn a_coloured_void_solid_is_hidden_through_its_colour() {
    let mut b = StepBuilder::new();
    let part = b.part("hollow");
    let body = void_body(&mut b, part);
    let red = Rgb {
        red: 0.8,
        green: 0.2,
        blue: 0.1,
    };
    let styled = b
        .style(StyleTarget::VoidSolid(body), red, None)
        .expect("style");
    b.hide(StyleTarget::VoidSolid(body)).expect("hide");
    let written = b.finish();
    hidden::check_hidden(
        written.model(),
        &[step_io::model::InvisibleItemRef::StyledItem(styled)],
        &[],
        [1, 0],
    );

    let (model, report) = read(common::text(&written).as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    let scene = model.scene();
    let solid = scene.all_solids().next().expect("a solid");
    assert!(!solid.is_visible());
    assert_eq!(solid.color(), Some(red));
}

/// The elements of each surface side style.
fn side_styles(
    model: &step_io::model::StepModel,
) -> Vec<Vec<step_io::model::SurfaceStyleElementSelectRef>> {
    model
        .all::<step_io::model::SurfaceSideStyle>()
        .map(|(_, s)| s.styles.clone())
        .collect()
}

/// An opaque colour is a fill alone; a transparency adds a rendering of the
/// same colour beside it.
#[test]
fn a_transparency_writes_a_rendering_beside_the_fill() {
    use step_io::model::{
        ColourRef, FillAreaStyleRef, FillStyleSelectRef, SurfaceStyleElementSelectRef as Element,
    };
    let red = Rgb {
        red: 0.8,
        green: 0.2,
        blue: 0.1,
    };
    for transparency in [None, Some(0.0), Some(0.25)] {
        let mut b = StepBuilder::new();
        let part = b.part("plate");
        let (_face, body) = plate(&mut b, part);
        b.style(StyleTarget::Solid(body), red, transparency)
            .expect("style");
        let written = b.finish();
        let model = written.model();

        let styles = side_styles(model);
        let [style] = &styles[..] else {
            panic!("{} side styles", styles.len());
        };
        let Element::SurfaceStyleFillArea(fill) = &style[0] else {
            panic!("a fill first: {style:?}");
        };
        let FillAreaStyleRef::FillAreaStyle(fill) = &model[*fill].fill_area else {
            panic!("a fill area style");
        };
        let [FillStyleSelectRef::FillAreaStyleColour(fill)] = &model[*fill].fill_styles[..] else {
            panic!("one fill colour");
        };
        let ColourRef::ColourRgb(filled) = &model[*fill].fill_colour else {
            panic!("an RGB colour");
        };
        match (&style[1..], transparency) {
            ([], None) => {}
            ([Element::SurfaceStyleRenderingWithProperties(rendering)], Some(_)) => {
                assert_eq!(
                    model[*rendering].surface_colour,
                    ColourRef::ColourRgb(*filled)
                );
            }
            (rest, _) => panic!("{transparency:?}: {rest:?}"),
        }

        let (read_back, report) = read(common::text(&written).as_bytes()).expect("re-read");
        assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
        let scene = read_back.scene();
        let solid = scene.all_solids().next().expect("a solid");
        assert_eq!(solid.color(), Some(red));
        assert_eq!(solid.transparency(), transparency);
    }
}
