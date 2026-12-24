//! Layer and visibility authoring: `layer()` / `hide()` / `hide_layer()`
//! read back through the Scene's `layer()` and `is_visible()`.

mod common;
#[path = "common/hidden.rs"]
mod hidden;

use step_io::build::{CurveInput, FaceBoundInput, Frame, StyleTarget, SurfaceInput};
use step_io::model::{self as m, StyledItemTargetOrRepresentationItemRef as Target};
use step_io::scene::Rgb;
use step_io::{Orientation, StepBuilder, read};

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

fn frame(origin: [f64; 3], axis: [f64; 3], ref_dir: [f64; 3]) -> Frame {
    Frame {
        origin,
        axis,
        ref_dir,
    }
}

/// Three separate triangular faces + a solid over them.
fn three_face_plate(
    b: &mut StepBuilder,
    part: step_io::build::Part,
) -> (
    Vec<step_io::model::AdvancedFaceId>,
    step_io::model::ManifoldSolidBrepId,
) {
    let mut faces = Vec::new();
    for i in 0..3 {
        let base = f64::from(i) * 2.0;
        let v0 = b.vertex([base, 0.0, 0.0]).expect("v0");
        let v1 = b.vertex([base + 1.0, 0.0, 0.0]).expect("v1");
        let v2 = b.vertex([base, 1.0, 0.0]).expect("v2");
        let e0 = b.edge(v0, v1, CurveInput::Line).expect("e0");
        let e1 = b.edge(v1, v2, CurveInput::Line).expect("e1");
        let e2 = b.edge(v2, v0, CurveInput::Line).expect("e2");
        faces.push(
            b.face(
                SurfaceInput::Plane(frame([base, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])),
                Orientation::Forward,
                vec![FaceBoundInput::outer(vec![
                    (e0, Orientation::Forward),
                    (e1, Orientation::Forward),
                    (e2, Orientation::Forward),
                ])],
            )
            .expect("face"),
        );
    }
    let solid = b.solid(part, "plate", faces.clone()).expect("solid");
    (faces, solid)
}

#[test]
fn layers_round_trip() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, solid) = three_face_plate(&mut b, part);

    b.layer(
        "L1",
        vec![StyleTarget::Face(faces[0]), StyleTarget::Face(faces[1])],
    )
    .expect("face layer");
    b.layer("BODY", vec![StyleTarget::Solid(solid)])
        .expect("solid layer");

    let text = common::text(&b.finish());
    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert_eq!(solids[0].layer(), Some("BODY"));
    let layers: Vec<Option<&str>> = solids[0].faces().map(|f| f.layer()).collect();
    assert_eq!(layers, [Some("L1"), Some("L1"), None]);
}

#[test]
fn hide_solid_keeps_color_and_face_visibility() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (_faces, solid) = three_face_plate(&mut b, part);

    b.style(StyleTarget::Solid(solid), RED, None)
        .expect("style");
    b.hide(StyleTarget::Solid(solid)).expect("hide");

    let written = b.finish();
    hidden::check_hidden(
        written.model(),
        &[Target::ManifoldSolidBrep(solid)],
        &[],
        [1, 0],
    );
    let text = common::text(&written);
    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    assert_eq!(model.all::<step_io::model::Invisibility>().len(), 1);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    assert!(!solids[0].is_visible(), "solid hidden");
    assert_eq!(solids[0].color(), Some(RED), "colour coexists with hide");

    // Visibility is per key: hiding the solid does not cascade to faces.
    for face in solids[0].faces() {
        assert!(face.is_visible());
    }
}

#[test]
fn hide_layer_hides_its_members() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, _solid) = three_face_plate(&mut b, part);

    let l1 = b
        .layer(
            "L1",
            vec![StyleTarget::Face(faces[0]), StyleTarget::Face(faces[1])],
        )
        .expect("layer");
    b.hide_layer(l1).expect("hide layer");

    let text = common::text(&b.finish());
    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);

    let scene = model.scene();
    let solids: Vec<_> = scene.all_solids().collect();
    let visible: Vec<bool> = solids[0].faces().map(|f| f.is_visible()).collect();
    assert_eq!(visible, [false, false, true]);
}

/// A layer id this builder does not hold is refused when it is hidden, not
/// later at `finish`.
#[test]
fn hiding_an_unknown_layer_is_refused_at_once() {
    let mut b = StepBuilder::new();
    let err = b
        .hide_layer(step_io::model::PresentationLayerAssignmentId(7))
        .expect_err("no such layer");
    assert_eq!(
        err,
        step_io::AuthorError::DanglingRef {
            entity: "PRESENTATION_LAYER_ASSIGNMENT"
        }
    );
    let _ = b.finish();
}

/// A layer hidden twice is hidden once: `INVISIBILITY` holds a set.
#[test]
fn a_layer_hidden_twice_is_hidden_once() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, _solid) = three_face_plate(&mut b, part);
    let l1 = b
        .layer("L1", vec![StyleTarget::Face(faces[0])])
        .expect("layer");
    b.hide_layer(l1).expect("hide layer");
    b.hide_layer(l1).expect("hide layer again");
    let text = common::text(&b.finish());
    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.normalized.is_empty(), "{:?}", report.normalized);
    let visible: Vec<bool> = model.scene().all_solids().collect::<Vec<_>>()[0]
        .faces()
        .map(|f| f.is_visible())
        .collect();
    assert_eq!(visible, [false, true, true]);
}

/// A target given twice to one layer is refused.
#[test]
fn a_layer_given_a_target_twice_is_refused() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, _solid) = three_face_plate(&mut b, part);
    assert_eq!(
        b.layer(
            "L1",
            vec![StyleTarget::Face(faces[0]), StyleTarget::Face(faces[0])]
        ),
        Err(step_io::AuthorError::RepeatedElement {
            entity: "PRESENTATION_LAYER_ASSIGNMENT",
            attribute: "assigned_items",
        })
    );
}

/// The one solid of `written`, read back: whether it is visible, its colour,
/// and the same of its faces.
type Look = (bool, Option<Rgb>);
fn looks(written: &step_io::AuthoredModel) -> (Look, Vec<Look>) {
    let (model, report) = read(common::text(written).as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    assert!(report.normalized.is_empty(), "{:?}", report.normalized);
    let scene = model.scene();
    let solid = scene.all_solids().next().expect("a solid");
    let faces = solid.faces().map(|f| (f.is_visible(), f.color())).collect();
    ((solid.is_visible(), solid.color()), faces)
}

const SHOWN: Look = (true, None);

/// `hide` before `style` writes what `style` before `hide` does.
#[test]
fn hiding_a_target_before_styling_it_hides_its_colour() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (_faces, solid) = three_face_plate(&mut b, part);
    b.hide(StyleTarget::Solid(solid)).expect("hide");
    b.style(StyleTarget::Solid(solid), RED, None)
        .expect("style");
    let written = b.finish();
    hidden::check_hidden(
        written.model(),
        &[Target::ManifoldSolidBrep(solid)],
        &[],
        [1, 0],
    );
    assert_eq!(looks(&written), ((false, Some(RED)), vec![SHOWN; 3]));
}

/// A target without a style is hidden through one styled item of a null
/// style, however often it is hidden.
#[test]
fn an_unstyled_target_is_hidden_through_one_null_style() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (_faces, solid) = three_face_plate(&mut b, part);
    b.hide(StyleTarget::Solid(solid)).expect("hide");
    b.hide(StyleTarget::Solid(solid)).expect("hide again");
    let written = b.finish();
    let target = Target::ManifoldSolidBrep(solid);
    hidden::check_hidden(written.model(), std::slice::from_ref(&target), &[], [0, 1]);
    let [item] = &hidden::styled_items(written.model())[..] else {
        panic!("one styled item");
    };
    assert!(item.null && item.item == target, "{item:?}");
    assert_eq!(looks(&written), ((false, None), vec![SHOWN; 3]));
}

/// A face is hidden through a styled item over its solid's: its own colour,
/// or a null style if it has none.
#[test]
fn hidden_faces_are_styled_over_their_solid() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, solid) = three_face_plate(&mut b, part);
    b.style(StyleTarget::Solid(solid), RED, None)
        .expect("solid colour");
    b.style(StyleTarget::Face(faces[1]), BLUE, None)
        .expect("face colour");
    b.hide(StyleTarget::Face(faces[0])).expect("hide");
    b.hide(StyleTarget::Face(faces[1])).expect("hide");
    let written = b.finish();
    let model = written.model();
    let [plain, coloured] = [faces[0], faces[1]].map(Target::AdvancedFace);
    hidden::check_hidden(model, &[plain.clone(), coloured.clone()], &[], [0, 1]);
    let [base] = &hidden::styled_items_of(model, &Target::ManifoldSolidBrep(solid))[..] else {
        panic!("one styled item of the solid");
    };
    for (face, null) in [(plain, true), (coloured, false)] {
        let [item] = &hidden::styled_items_of(model, &face)[..] else {
            panic!("one styled item of {face:?}");
        };
        assert_eq!((&item.over, item.null), (&Some(base.id.clone()), null));
    }
    assert_eq!(
        looks(&written),
        (
            (true, Some(RED)),
            vec![(false, None), (false, Some(BLUE)), SHOWN]
        )
    );
}

/// A coloured face of a coloured solid needs no null style to be hidden.
#[test]
fn hiding_a_coloured_face_hides_its_own_colour() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, solid) = three_face_plate(&mut b, part);
    b.style(StyleTarget::Solid(solid), RED, None)
        .expect("solid colour");
    b.style(StyleTarget::Face(faces[1]), BLUE, None)
        .expect("face colour");
    b.hide(StyleTarget::Face(faces[1])).expect("hide");
    let written = b.finish();
    hidden::check_hidden(
        written.model(),
        &[Target::AdvancedFace(faces[1])],
        &[],
        [1, 0],
    );
    assert_eq!(
        looks(&written),
        ((true, Some(RED)), vec![SHOWN, (false, Some(BLUE)), SHOWN])
    );
}

/// A coloured face shows although its solid is hidden, unless it is hidden
/// too: its style over the solid's has no invisibility of its own.
#[test]
fn a_coloured_face_of_a_hidden_solid_is_hidden_on_its_own() {
    for both in [false, true] {
        let mut b = StepBuilder::new();
        let part = b.part("plate");
        let (faces, solid) = three_face_plate(&mut b, part);
        b.style(StyleTarget::Face(faces[0]), BLUE, None)
            .expect("face colour");
        b.hide(StyleTarget::Solid(solid)).expect("hide");
        let mut targets = vec![Target::ManifoldSolidBrep(solid)];
        if both {
            b.hide(StyleTarget::Face(faces[0])).expect("hide");
            targets.push(Target::AdvancedFace(faces[0]));
        }
        let written = b.finish();
        hidden::check_hidden(written.model(), &targets, &[], [0, 1]);
        assert_eq!(
            looks(&written),
            ((false, None), vec![(!both, Some(BLUE)), SHOWN, SHOWN])
        );
    }
}

/// A face in no solid has no style to go over.
#[test]
fn a_free_face_is_hidden_through_a_plain_null_style() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (_faces, solid) = three_face_plate(&mut b, part);
    let free_face = {
        let v: Vec<_> = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            .into_iter()
            .map(|p| b.vertex(p).expect("vertex"))
            .collect();
        let edges = (0..3)
            .map(|i| {
                let edge = b
                    .edge(v[i], v[(i + 1) % 3], CurveInput::Line)
                    .expect("edge");
                (edge, Orientation::Forward)
            })
            .collect();
        b.face(
            SurfaceInput::Plane(frame([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])),
            Orientation::Forward,
            vec![FaceBoundInput::outer(edges)],
        )
        .expect("face")
    };
    b.style(StyleTarget::Solid(solid), RED, None)
        .expect("style");
    b.hide(StyleTarget::Face(free_face)).expect("hide");
    let written = b.finish();
    let target = Target::AdvancedFace(free_face);
    hidden::check_hidden(written.model(), std::slice::from_ref(&target), &[], [1, 1]);
    let [item] = &hidden::styled_items_of(written.model(), &target)[..] else {
        panic!("one styled item");
    };
    assert!(item.null && item.over.is_none(), "{item:?}");
}

/// Colours alone write no invisibility and no null style.
#[test]
fn colours_alone_hide_nothing() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (_faces, solid) = three_face_plate(&mut b, part);
    b.style(StyleTarget::Solid(solid), RED, None)
        .expect("style");
    let written = b.finish();
    hidden::check_hidden(written.model(), &[], &[], [1, 0]);
    assert_eq!(looks(&written), ((true, Some(RED)), vec![SHOWN; 3]));
}

/// Targets and layers share one `INVISIBILITY`.
#[test]
fn a_target_and_a_layer_are_hidden_together() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, _solid) = three_face_plate(&mut b, part);
    let l1 = b
        .layer("L1", vec![StyleTarget::Face(faces[0])])
        .expect("layer");
    b.hide_layer(l1).expect("hide layer");
    b.hide(StyleTarget::Face(faces[1])).expect("hide");
    let written = b.finish();
    hidden::check_hidden(
        written.model(),
        &[Target::AdvancedFace(faces[1])],
        &[l1],
        [0, 1],
    );
    let hidden = (false, None);
    assert_eq!(looks(&written), (SHOWN, vec![hidden, hidden, SHOWN]));
}

/// A blue surface style, made through `author()`.
fn blue_style(a: &mut step_io::Ap242Author) -> Vec<m::PresentationStyleAssignmentRef> {
    let colour = a.add_colour_rgb("", 0.0, 0.0, 1.0).expect("colour");
    let fill = a
        .add_fill_area_style_colour("", m::ColourRef::ColourRgb(colour))
        .expect("fill colour");
    let fill = a
        .add_fill_area_style("", vec![m::FillStyleSelectRef::FillAreaStyleColour(fill)])
        .expect("fill");
    let fill = a
        .add_surface_style_fill_area(m::FillAreaStyleRef::FillAreaStyle(fill))
        .expect("fill area");
    let side = a
        .add_surface_side_style(
            "",
            vec![m::SurfaceStyleElementSelectRef::SurfaceStyleFillArea(fill)],
        )
        .expect("side");
    let usage = a
        .add_surface_style_usage(
            m::SurfaceSide::Both,
            m::SurfaceSideStyleSelectRef::SurfaceSideStyle(side),
        )
        .expect("usage");
    let assignment = a
        .add_presentation_style_assignment(vec![m::PresentationStyleSelectRef::SurfaceStyleUsage(
            usage,
        )])
        .expect("assignment");
    vec![m::PresentationStyleAssignmentRef::PresentationStyleAssignment(assignment)]
}

/// Put `items` into a representation of the caller's.
fn represent(
    a: &mut step_io::Ap242Author,
    items: Vec<m::Ap242MechanicalDesignGeometricPresentationRepresentationItemsRef>,
) {
    let context = a
        .add_geometric_representation_context("caller", "3D", 3)
        .expect("context");
    a.add_mechanical_design_geometric_presentation_representation(
        "caller",
        items,
        m::RepresentationContextRef::GeometricRepresentationContext(context),
    )
    .expect("representation");
}

/// A `STYLED_ITEM` of `solid`, made through `author()` and put into a
/// representation of the caller's.
fn styled_by_the_author(b: &mut StepBuilder, solid: m::ManifoldSolidBrepId) -> m::StyledItemId {
    use m::Ap242MechanicalDesignGeometricPresentationRepresentationItemsRef as Item;
    let a = b.author();
    let style = blue_style(a);
    let id = a
        .add_styled_item(
            "",
            style,
            m::Ap242StyledItemItemRef::ManifoldSolidBrep(solid),
        )
        .expect("style");
    represent(a, vec![Item::StyledItem(id)]);
    id
}

/// Styles given through `author()` are the target's own as well: here a
/// face's, and one over-riding its solid's, in a representation of the
/// caller's.
#[test]
fn styles_of_the_author_are_hidden() {
    use m::Ap242MechanicalDesignGeometricPresentationRepresentationItemsRef as Item;
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, solid) = three_face_plate(&mut b, part);
    let base = styled_by_the_author(&mut b, solid);
    b.hide(StyleTarget::Face(faces[0])).expect("hide");

    let face = m::Ap242StyledItemItemRef::AdvancedFace(faces[0]);
    let a = b.author();
    let style = blue_style(a);
    let plain = a
        .add_styled_item("", style.clone(), face.clone())
        .expect("style");
    let over = a
        .add_over_riding_styled_item("", style, face, m::StyledItemRef::StyledItem(base))
        .expect("over-riding style");
    represent(
        a,
        vec![Item::StyledItem(plain), Item::OverRidingStyledItem(over)],
    );

    let written = b.finish();
    let target = Target::AdvancedFace(faces[0]);
    hidden::check_hidden(written.model(), std::slice::from_ref(&target), &[], [2, 0]);
    assert_eq!(hidden::styled_items_of(written.model(), &target).len(), 2);
    assert_eq!(
        looks(&written),
        ((true, Some(BLUE)), vec![(false, Some(BLUE)), SHOWN, SHOWN])
    );
}

/// A target styled here and through `author()` is hidden through both.
#[test]
fn a_target_styled_both_ways_is_hidden_through_both() {
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (_faces, solid) = three_face_plate(&mut b, part);
    styled_by_the_author(&mut b, solid);
    b.style(StyleTarget::Solid(solid), RED, None)
        .expect("style");
    b.hide(StyleTarget::Solid(solid)).expect("hide");
    let written = b.finish();
    let target = Target::ManifoldSolidBrep(solid);
    hidden::check_hidden(written.model(), std::slice::from_ref(&target), &[], [2, 0]);
    assert_eq!(hidden::styled_items_of(written.model(), &target).len(), 2);
    assert!(!looks(&written).0.0);
}

/// A style for one context is not the target's own, so the target gets a
/// null style to be hidden through.
#[test]
fn a_style_for_a_context_is_not_hidden() {
    use m::Ap242MechanicalDesignGeometricPresentationRepresentationItemsRef as Item;
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (faces, solid) = three_face_plate(&mut b, part);
    let base = styled_by_the_author(&mut b, solid);
    b.hide(StyleTarget::Face(faces[0])).expect("hide");

    let a = b.author();
    let style = blue_style(a);
    let over = a
        .add_context_dependent_over_riding_styled_item(
            "",
            style,
            m::Ap242StyledItemItemRef::AdvancedFace(faces[0]),
            m::StyledItemRef::StyledItem(base),
            vec![m::StyleContextSelectRef::ManifoldSolidBrep(solid)],
        )
        .expect("style for a context");
    represent(a, vec![Item::ContextDependentOverRidingStyledItem(over)]);

    let written = b.finish();
    let target = Target::AdvancedFace(faces[0]);
    hidden::check_hidden(written.model(), std::slice::from_ref(&target), &[], [2, 1]);
    let [item] = &hidden::styled_items_of(written.model(), &target)[..] else {
        panic!("one styled item of the face");
    };
    assert!(item.null);
    assert_eq!(item.over, Some(m::StyledItemRef::StyledItem(base)));
    assert!(!looks(&written).1[0].0, "the face is hidden");
}

/// A target this builder does not hold is refused at once, to hide or to
/// style, and so is a value that is no colour or transparency; none leaves
/// anything behind.
#[test]
fn a_bad_target_or_colour_is_refused_at_once() {
    use step_io::AuthorError;
    let mut b = StepBuilder::new();
    let part = b.part("plate");
    let (_faces, solid) = three_face_plate(&mut b, part);
    for (target, entity) in [
        (StyleTarget::Face(m::AdvancedFaceId(3)), "ADVANCED_FACE"),
        (
            StyleTarget::Solid(m::ManifoldSolidBrepId(1)),
            "MANIFOLD_SOLID_BREP",
        ),
        (
            StyleTarget::VoidSolid(m::BrepWithVoidsId(0)),
            "BREP_WITH_VOIDS",
        ),
    ] {
        assert_eq!(b.hide(target), Err(AuthorError::DanglingRef { entity }));
        assert_eq!(
            b.style(target, RED, None),
            Err(AuthorError::DanglingRef { entity })
        );
    }

    let target = StyleTarget::Solid(solid);
    let with = |i: usize, value: f64| {
        let mut c = [0.5; 3];
        if i < 3 {
            c[i] = value;
        }
        let color = Rgb {
            red: c[0],
            green: c[1],
            blue: c[2],
        };
        (color, (i == 3).then_some(value))
    };
    for (i, attribute) in ["red", "green", "blue", "transparency"].iter().enumerate() {
        let entity = if i < 3 {
            "COLOUR_RGB"
        } else {
            "SURFACE_STYLE_TRANSPARENT"
        };
        for value in [f64::NAN, f64::INFINITY] {
            let (color, transparency) = with(i, value);
            assert_eq!(
                b.style(target, color, transparency),
                Err(AuthorError::NonFiniteReal { entity, attribute })
            );
        }
        for value in [-0.1, 1.1] {
            let (color, transparency) = with(i, value);
            let err = b.style(target, color, transparency).expect_err(attribute);
            assert!(matches!(err, AuthorError::InvalidInput { .. }), "{err}");
        }
    }

    let written = b.finish();
    let mut untried = StepBuilder::new();
    let part = untried.part("plate");
    three_face_plate(&mut untried, part);
    assert_eq!(
        written.model().keys().count(),
        untried.finish().model().keys().count()
    );
    hidden::check_hidden(written.model(), &[], &[], [0, 1]);
    assert_eq!(looks(&written), (SHOWN, vec![SHOWN; 3]));
}
