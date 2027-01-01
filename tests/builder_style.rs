//! Surface colour and transparency authoring through `StepBuilder::style`,
//! read back through the Scene's presentation accessors on solids and faces.

mod common;
#[path = "common/hidden.rs"]
mod hidden;

use step_io::build::{
    CurveInput, FaceBoundInput, Frame, StyleTarget, SurfaceInput, VoidShellNormals,
};
use step_io::model::{self as m, StyledItemTargetOrRepresentationItemRef as Target};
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
    hidden::check_hidden(written.model(), &[Target::BrepWithVoids(body)], &[], [0, 1]);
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
    b.style(StyleTarget::VoidSolid(body), red, None)
        .expect("style");
    b.hide(StyleTarget::VoidSolid(body)).expect("hide");
    let written = b.finish();
    hidden::check_hidden(written.model(), &[Target::BrepWithVoids(body)], &[], [1, 0]);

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

const RED: Rgb = Rgb {
    red: 0.8,
    green: 0.2,
    blue: 0.1,
};
const BLUE: Rgb = Rgb {
    red: 0.0,
    green: 0.0,
    blue: 1.0,
};

/// A triangular face at height `z`.
fn face(b: &mut StepBuilder, z: f64) -> m::AdvancedFaceId {
    let v: Vec<_> = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z]]
        .into_iter()
        .map(|p| b.vertex(p).expect("vertex"))
        .collect();
    let edges = (0..3)
        .map(|i| {
            let edge = b.edge(v[i], v[(i + 1) % 3], CurveInput::Line);
            (edge.expect("edge"), Orientation::Forward)
        })
        .collect();
    b.face(
        SurfaceInput::Plane(frame([0.0, 0.0, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])),
        Orientation::Forward,
        vec![FaceBoundInput::outer(edges)],
    )
    .expect("face")
}

/// The one styled item of `target`.
fn styled(model: &m::StepModel, target: &Target) -> hidden::Styled {
    let mut items = hidden::styled_items_of(model, target);
    assert_eq!(items.len(), 1, "{target:?}: {items:?}");
    items.remove(0)
}

/// Check that nothing is hidden, the representations are as many as `counts`
/// says, and the file reads back without a note; return the colours of the
/// solids and their faces.
fn colours(
    written: &step_io::AuthoredModel,
    counts: [usize; 2],
) -> Vec<(Option<Rgb>, Vec<Option<Rgb>>)> {
    hidden::check_hidden(written.model(), &[], &[], counts);
    let (model, report) = read(common::text(written).as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    assert!(report.normalized.is_empty(), "{:?}", report.normalized);
    let scene = model.scene();
    assert!(scene.all_solids().all(|s| s.is_visible()));
    scene
        .all_solids()
        .map(|s| (s.color(), s.faces().map(|f| f.color()).collect()))
        .collect()
}

/// A coloured face goes over its solid's colour, whichever was coloured
/// first, and even if the solid was not made yet.
#[test]
fn a_face_is_styled_over_its_solid_in_any_order() {
    for order in 0..3 {
        let mut b = StepBuilder::new();
        let part = b.part("plate");
        let f = face(&mut b, 0.0);
        if order == 0 {
            b.style(StyleTarget::Face(f), BLUE, None).expect("face");
        }
        let solid = b.solid(part, "plate", vec![f]).expect("solid");
        if order == 1 {
            b.style(StyleTarget::Face(f), BLUE, None).expect("face");
        }
        b.style(StyleTarget::Solid(solid), RED, None)
            .expect("solid");
        if order == 2 {
            b.style(StyleTarget::Face(f), BLUE, None).expect("face");
        }
        let written = b.finish();
        let model = written.model();
        let base = styled(model, &Target::ManifoldSolidBrep(solid));
        assert!(base.over.is_none() && !base.null);
        assert_eq!(
            styled(model, &Target::AdvancedFace(f)).over,
            Some(base.id),
            "order {order}"
        );
        assert_eq!(colours(&written, [1, 0]), [(Some(RED), vec![Some(BLUE)])]);
    }
}

/// The faces of a void go over their solid's style as those of its outside.
#[test]
fn a_face_of_a_void_is_styled_over_its_solid() {
    let mut b = StepBuilder::new();
    let part = b.part("hollow");
    let [outer, cavity] = [0.0, 0.5].map(|z| face(&mut b, z));
    let solid = b
        .solid_with_voids(
            part,
            "hollow",
            vec![outer],
            vec![vec![cavity]],
            VoidShellNormals::AwayFromMaterial,
        )
        .expect("solid");
    for f in [outer, cavity] {
        b.style(StyleTarget::Face(f), BLUE, None).expect("face");
    }
    let written = b.finish();
    let model = written.model();
    let base = styled(model, &Target::BrepWithVoids(solid));
    assert!(base.null);
    for f in [outer, cavity] {
        let over = styled(model, &Target::AdvancedFace(f)).over;
        assert_eq!(over, Some(base.id.clone()));
    }
}

/// A solid given no style has the null one, once written for all, under its
/// coloured faces too.
#[test]
fn a_solid_without_a_style_has_the_null_style() {
    let mut b = StepBuilder::new();
    let part = b.part("plates");
    let f = [0.0, 1.0].map(|z| face(&mut b, z));
    let solids = f.map(|f| b.solid(part, "plate", vec![f]).expect("solid"));
    b.style(StyleTarget::Face(f[1]), BLUE, None).expect("face");
    let written = b.finish();
    let model = written.model();
    let bases = solids.map(|s| styled(model, &Target::ManifoldSolidBrep(s)));
    assert!(bases.iter().all(|s| s.null && s.over.is_none()));
    assert_eq!(bases[0].styles, bases[1].styles, "one null style for all");
    let over = styled(model, &Target::AdvancedFace(f[1])).over;
    assert_eq!(over, Some(bases[1].id.clone()));
    assert_eq!(
        hidden::styled_items_of(model, &Target::AdvancedFace(f[0])).len(),
        0
    );
    assert_eq!(
        colours(&written, [0, 1]),
        [(None, vec![None]), (None, vec![Some(BLUE)])]
    );
}

/// A target styled again has the last style alone, its transparency too.
#[test]
fn styling_a_target_again_replaces_its_style() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (f, solid) = plate(&mut b, part);
    for (color, transparency) in [(RED, Some(0.5)), (BLUE, None)] {
        for target in [StyleTarget::Solid(solid), StyleTarget::Face(f)] {
            b.style(target, color, transparency).expect("style");
        }
    }
    let written = b.finish();
    let model = written.model();
    styled(model, &Target::ManifoldSolidBrep(solid));
    styled(model, &Target::AdvancedFace(f));
    assert_eq!(model.all::<m::ColourRgb>().len(), 1);
    assert_eq!(
        model.all::<m::SurfaceStyleRenderingWithProperties>().len(),
        0
    );
    assert_eq!(colours(&written, [1, 0]), [(Some(BLUE), vec![Some(BLUE)])]);
}

/// A face two solids share goes over the style of the first.
#[test]
fn a_shared_face_is_styled_over_the_first_of_its_solids() {
    let mut b = StepBuilder::new();
    let part = b.part("plates");
    let f = face(&mut b, 0.0);
    let solids = ["one", "two"].map(|n| b.solid(part, n, vec![f]).expect("solid"));
    b.style(StyleTarget::Face(f), BLUE, None).expect("face");
    let written = b.finish();
    let model = written.model();
    let base = styled(model, &Target::ManifoldSolidBrep(solids[0]));
    assert_eq!(styled(model, &Target::AdvancedFace(f)).over, Some(base.id));
}

/// Targets share a style if they were given one colour and transparency, or
/// none, in any part and in either kind of representation; -0.0 is 0.0.
#[test]
fn targets_of_one_look_share_its_style() {
    type Look = (Rgb, Option<f64>);
    const MINUS_ZERO_BLUE: Rgb = Rgb {
        red: -0.0,
        green: -0.0,
        blue: 1.0,
    };
    // Each part's solid, then its faces.
    let parts: [(Option<Rgb>, &[Look]); 3] = [
        (
            Some(RED),
            &[
                (RED, None),
                (RED, Some(0.5)),
                (RED, Some(0.0)),
                (BLUE, None),
            ],
        ),
        (None, &[(RED, None), (RED, Some(0.5)), (RED, Some(-0.0))]),
        (None, &[(MINUS_ZERO_BLUE, None)]),
    ];
    let mut b = StepBuilder::new();
    let mut given = Vec::new();
    for (colour, looks) in parts {
        let part = b.part("part");
        let faces: Vec<_> = (0_u8..)
            .zip(looks)
            .map(|(z, _)| face(&mut b, f64::from(z)))
            .collect();
        let solid = b.solid(part, "body", faces.clone()).expect("solid");
        if let Some(colour) = colour {
            b.style(StyleTarget::Solid(solid), colour, None)
                .expect("solid");
        }
        given.push((Target::ManifoldSolidBrep(solid), colour.map(|c| (c, None))));
        for (f, &(colour, transparency)) in faces.into_iter().zip(looks) {
            b.style(StyleTarget::Face(f), colour, transparency)
                .expect("face");
            given.push((Target::AdvancedFace(f), Some((colour, transparency))));
        }
    }
    let written = b.finish();
    let model = written.model();

    let styles: Vec<_> = given.iter().map(|(t, _)| styled(model, t).styles).collect();
    for (style, (_, look)) in styles.iter().zip(&given) {
        for (other_style, (_, other)) in styles.iter().zip(&given) {
            assert_eq!(
                style == other_style,
                look == other,
                "{look:?} and {other:?}"
            );
        }
    }
    assert_eq!(model.all::<m::PresentationStyleAssignment>().len(), 5);
    assert_eq!(model.all::<m::ColourRgb>().len(), 4);

    // The first part's styles are in its own representation, the others' in
    // the one for null styles; red is in both.
    let looks = colours(&written, [1, 1]);
    assert_eq!(looks.len(), 3);
    let holds_red = |items: &[m::RepresentationItemRef]| {
        items.iter().any(|item| match item {
            m::RepresentationItemRef::StyledItem(s) => model[*s].styles == styles[0],
            m::RepresentationItemRef::OverRidingStyledItem(s) => model[*s].styles == styles[0],
            _ => false,
        })
    };
    let mut design = model.all::<m::MechanicalDesignGeometricPresentationRepresentation>();
    assert!(design.all(|(_, r)| holds_red(&r.items)));
    let mut draughting = model.all::<m::DraughtingModel>();
    assert!(draughting.all(|(_, r)| holds_red(&r.items)));

    let (read_back, _) = read(common::text(&written).as_bytes()).expect("re-read");
    let scene = read_back.scene();
    let found: Vec<_> = scene
        .all_solids()
        .flat_map(|s| {
            let solid = (s.color(), s.transparency());
            let faces: Vec<_> = s.faces().map(|f| (f.color(), f.transparency())).collect();
            std::iter::once(solid).chain(faces)
        })
        .collect();
    let expected: Vec<_> = given
        .iter()
        .map(|(_, look)| (look.map(|(c, _)| c), look.and_then(|(_, t)| t)))
        .collect();
    assert_eq!(found, expected);
}

/// The context of the representation that holds `item`, and that of the
/// shape representation holding `solid`.
fn contexts(
    model: &m::StepModel,
    item: &hidden::Styled,
    solid: m::ManifoldSolidBrepId,
) -> [m::RepresentationContextRef; 2] {
    let m::StyledItemRef::StyledItem(id) = item.id else {
        panic!("a plain styled item");
    };
    let styled = m::RepresentationItemRef::StyledItem(id);
    let solid = m::RepresentationItemRef::ManifoldSolidBrep(solid);
    let design = model
        .all::<m::MechanicalDesignGeometricPresentationRepresentation>()
        .map(|(_, r)| (&r.items, &r.context_of_items));
    let draughting = model
        .all::<m::DraughtingModel>()
        .map(|(_, r)| (&r.items, &r.context_of_items));
    let shape = model
        .all::<m::AdvancedBrepShapeRepresentation>()
        .map(|(_, r)| (&r.items, &r.context_of_items));
    let holding =
        |of: &m::RepresentationItemRef,
         reps: Vec<(&Vec<m::RepresentationItemRef>, &m::RepresentationContextRef)>| {
            let mut held = reps.into_iter().filter(|(items, _)| items.contains(of));
            let context = held.next().expect("a representation").1.clone();
            assert!(held.next().is_none(), "one representation");
            context
        };
    [
        holding(&styled, design.chain(draughting).collect()),
        holding(&solid, shape.collect()),
    ]
}

/// Each part of an assembly has its styles in its own context, but for those
/// that share the one `DRAUGHTING_MODEL` for their null styles.
#[test]
fn each_part_has_its_styles_in_its_own_context() {
    for plain in 0..3 {
        let mut b = StepBuilder::new();
        let assembly = b.part("assembly");
        let mut solids = Vec::new();
        for i in 0..2 + plain {
            let part = b.part("part");
            let f = face(&mut b, f64::from(i));
            let solid = b.solid(part, "plate", vec![f]).expect("solid");
            if i < 2 {
                b.style(StyleTarget::Solid(solid), RED, None)
                    .expect("style");
            }
            let at = frame([f64::from(i), 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            b.place(assembly, part, at).expect("place");
            solids.push(solid);
        }
        let written = b.finish();
        let model = written.model();
        colours(&written, [2, usize::from(plain > 0)]);
        let found: Vec<_> = solids
            .iter()
            .map(|&s| {
                let item = styled(model, &Target::ManifoldSolidBrep(s));
                contexts(model, &item, s)
            })
            .collect();
        for (i, [style, shape]) in found.iter().enumerate() {
            // Two plain parts cannot both have it in their own.
            assert_eq!(
                style == shape,
                i < 2 || plain == 1,
                "{plain} plain, part {i}"
            );
        }
        assert_ne!(found[0][0], found[1][0], "two contexts");
    }
}

/// A solid made through `author()`, of no part.
fn free_solid(b: &mut StepBuilder, faces: Vec<m::AdvancedFaceId>) -> m::ManifoldSolidBrepId {
    let a = b.author();
    let faces = faces.into_iter().map(m::FaceRef::AdvancedFace).collect();
    let shell = a.add_closed_shell("", faces).expect("shell");
    a.add_manifold_solid_brep("", m::ClosedShellRef::ClosedShell(shell))
        .expect("solid")
}

/// A solid of no part is styled and hidden like another, and left alone if
/// nothing was said of it.
#[test]
fn a_solid_of_no_part_is_styled_as_told() {
    let mut b = StepBuilder::new();
    let f = [0.0, 1.0, 2.0, 3.0].map(|z| face(&mut b, z));
    let solids = f.map(|f| free_solid(&mut b, vec![f]));
    b.style(StyleTarget::Solid(solids[0]), RED, None)
        .expect("style");
    b.hide(StyleTarget::Solid(solids[0])).expect("hide");
    b.hide(StyleTarget::Solid(solids[1])).expect("hide");
    b.style(StyleTarget::Face(f[2]), BLUE, None).expect("style");
    let written = b.finish();
    let model = written.model();
    let target = solids.map(Target::ManifoldSolidBrep);
    hidden::check_hidden(model, &target[..2], &[], [0, 1]);
    assert!(!styled(model, &target[0]).null);
    assert!(styled(model, &target[1]).null);
    let base = styled(model, &target[2]);
    assert!(base.null);
    assert_eq!(
        styled(model, &Target::AdvancedFace(f[2])).over,
        Some(base.id)
    );
    assert_eq!(hidden::styled_items_of(model, &target[3]).len(), 0);
}

/// Where the caller has made the unnamed `DRAUGHTING_MODEL`, the builder makes
/// no other: names are unique among them. A face then has nothing to go over.
#[test]
fn the_callers_draughting_model_is_the_only_unnamed_one() {
    for name in ["", "view"] {
        let mut b = StepBuilder::new();
        let part = b.part("plate");
        let (f, solid) = plate(&mut b, part);
        let a = b.author();
        let context = a
            .add_geometric_representation_context("caller", "3D", 3)
            .expect("context");
        let point = a.add_cartesian_point("", [0.0; 3].into()).expect("point");
        let origin = a
            .add_axis2_placement3d("", m::CartesianPointRef::CartesianPoint(point), None, None)
            .expect("placement");
        a.add_draughting_model(
            name,
            vec![m::Ap242DraughtingModelItemSelectRef::Axis2Placement3d(
                origin,
            )],
            m::RepresentationContextRef::GeometricRepresentationContext(context),
        )
        .expect("draughting model");
        b.style(StyleTarget::Face(f), BLUE, None).expect("style");
        let written = b.finish();
        let model = written.model();
        let unnamed = model
            .all::<m::DraughtingModel>()
            .filter(|(_, d)| model.text(d.name).is_empty());
        assert_eq!(unnamed.count(), 1, "{name:?}");
        let bases = hidden::styled_items_of(model, &Target::ManifoldSolidBrep(solid));
        let over = styled(model, &Target::AdvancedFace(f)).over;
        if name.is_empty() {
            assert!(bases.is_empty() && over.is_none());
            assert_eq!(colours(&written, [1, 1]), [(None, vec![Some(BLUE)])]);
        } else {
            assert_eq!(over, Some(bases[0].id.clone()));
            assert_eq!(colours(&written, [0, 2]), [(None, vec![Some(BLUE)])]);
        }
    }
}
