//! What a finished model says of styled and hidden targets, shared by the
//! layer and style tests.

use step_io::model as m;

/// What styles a target, as [`styled_items`] finds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Styled {
    pub id: m::StyledItemRef,
    pub styles: Vec<m::PresentationStyleAssignmentRef>,
    pub item: m::StyledItemTargetOrRepresentationItemRef,
    /// The styled item it overrides, if it is an `OVER_RIDING_STYLED_ITEM`.
    pub over: Option<m::StyledItemRef>,
    /// Whether its style is the null style alone.
    pub null: bool,
}

/// Every `STYLED_ITEM`, then every `OVER_RIDING_STYLED_ITEM`.
pub fn styled_items(model: &m::StepModel) -> Vec<Styled> {
    let null = |styles: &[m::PresentationStyleAssignmentRef]| {
        let [m::PresentationStyleAssignmentRef::PresentationStyleAssignment(style)] = styles else {
            return false;
        };
        model[*style].styles == [m::PresentationStyleSelectRef::NullStyle(m::NullStyle::Null)]
    };
    let plain = model.all::<m::StyledItem>().map(|(id, s)| Styled {
        id: m::StyledItemRef::StyledItem(id),
        styles: s.styles.clone(),
        item: s.item.clone(),
        over: None,
        null: null(&s.styles),
    });
    let over = model
        .all::<m::OverRidingStyledItem>()
        .map(|(id, s)| Styled {
            id: m::StyledItemRef::OverRidingStyledItem(id),
            styles: s.styles.clone(),
            item: s.item.clone(),
            over: Some(s.over_ridden_style.clone()),
            null: null(&s.styles),
        });
    plain.chain(over).collect()
}

/// Those of `target`.
#[allow(dead_code)] // One of the test files sharing this does not use it.
pub fn styled_items_of(
    model: &m::StepModel,
    target: &m::StyledItemTargetOrRepresentationItemRef,
) -> Vec<Styled> {
    let mut all = styled_items(model);
    all.retain(|s| s.item == *target);
    all
}

/// Check that one `INVISIBILITY` hides exactly `layers` and every styled item
/// of `targets`, each of which has one (none at all if both are empty), and
/// that each styled item is in one representation, a null-styled one in a
/// `DRAUGHTING_MODEL`. `counts` is how many
/// `MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION`s and
/// `DRAUGHTING_MODEL`s the model has.
///
/// Reading back whether a target is visible does not tell: hiding any one of
/// its styled items hides it.
pub fn check_hidden(
    model: &m::StepModel,
    targets: &[m::StyledItemTargetOrRepresentationItemRef],
    layers: &[m::PresentationLayerAssignmentId],
    counts: [usize; 2],
) {
    let all = styled_items(model);
    let mut expected: Vec<_> = layers
        .iter()
        .map(|&l| m::InvisibleItemRef::PresentationLayerAssignment(l))
        .collect();
    for target in targets {
        let before = expected.len();
        expected.extend(
            all.iter()
                .filter(|s| s.item == *target)
                .map(|s| match s.id {
                    m::StyledItemRef::StyledItem(id) => m::InvisibleItemRef::StyledItem(id),
                    m::StyledItemRef::OverRidingStyledItem(id) => {
                        m::InvisibleItemRef::OverRidingStyledItem(id)
                    }
                    ref other => panic!("{other:?}"),
                }),
        );
        assert!(expected.len() > before, "{target:?} has no styled item");
    }
    let hidden: Vec<_> = model.all::<m::Invisibility>().collect();
    if expected.is_empty() {
        assert!(hidden.is_empty(), "nothing is hidden: {hidden:?}");
    } else {
        let [(_, hidden)] = hidden[..] else {
            panic!("{} INVISIBILITYs", hidden.len());
        };
        let items = &hidden.invisible_items;
        assert_eq!(items.len(), expected.len(), "{items:?}");
        for item in &expected {
            assert!(items.contains(item), "{item:?} not in {items:?}");
        }
    }

    let design = model.all::<m::MechanicalDesignGeometricPresentationRepresentation>();
    let draughting = model.all::<m::DraughtingModel>();
    assert_eq!([design.len(), draughting.len()], counts, "representations");
    let in_design: Vec<_> = design.flat_map(|(_, r)| &r.items).collect();
    let in_draughting: Vec<_> = draughting.flat_map(|(_, r)| &r.items).collect();
    for s in &all {
        let item = match s.id {
            m::StyledItemRef::StyledItem(id) => m::RepresentationItemRef::StyledItem(id),
            m::StyledItemRef::OverRidingStyledItem(id) => {
                m::RepresentationItemRef::OverRidingStyledItem(id)
            }
            ref other => panic!("{other:?}"),
        };
        let held =
            |items: &[&m::RepresentationItemRef]| items.iter().filter(|&&i| *i == item).count();
        let [design, draughting] = [held(&in_design), held(&in_draughting)];
        assert_eq!(design + draughting, 1, "{s:?} in a representation");
        assert!(!s.null || draughting == 1, "{s:?} in a DRAUGHTING_MODEL");
    }
}
