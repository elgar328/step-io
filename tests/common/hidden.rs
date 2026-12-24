//! What a finished model says of hidden targets, shared by the layer and
//! style tests.

use step_io::model as m;

/// Check that one `INVISIBILITY` hides exactly `styled` and, for each of
/// `unstyled`, one styled item of a null style (none at all if both are
/// empty), that no other null style is there, and that each `STYLED_ITEM` is
/// in one representation, a null-styled one in a `DRAUGHTING_MODEL`.
/// `counts` is how many
/// `MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION`s and
/// `DRAUGHTING_MODEL`s the model has.
///
/// Reading back whether a target is visible does not tell: hiding any one of
/// its styled items hides it.
pub fn check_hidden(
    model: &m::StepModel,
    styled: &[m::InvisibleItemRef],
    unstyled: &[m::StyledItemTargetOrRepresentationItemRef],
    counts: [usize; 2],
) {
    let null = m::PresentationStyleSelectRef::NullStyle(m::NullStyle::Null);
    let null_assignments: Vec<_> = model
        .all::<m::PresentationStyleAssignment>()
        .filter(|(_, a)| a.styles.contains(&null))
        .map(|(id, a)| {
            assert_eq!(a.styles.len(), 1, "a null style alone");
            m::PresentationStyleAssignmentRef::PresentationStyleAssignment(id)
        })
        .collect();
    assert_eq!(null_assignments.len(), unstyled.len(), "null styles");

    let mut expected = styled.to_vec();
    for target in unstyled {
        let of_target: Vec<_> = model
            .all::<m::StyledItem>()
            .filter(|(_, s)| s.item == *target)
            .collect();
        let [(id, item)] = of_target[..] else {
            panic!("{target:?} has {} styled items", of_target.len());
        };
        let [style] = &item.styles[..] else {
            panic!("{target:?} has {} styles", item.styles.len());
        };
        assert!(null_assignments.contains(style), "a null style");
        expected.push(m::InvisibleItemRef::StyledItem(id));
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
    for (id, item) in model.all::<m::StyledItem>() {
        let styled = m::RepresentationItemRef::StyledItem(id);
        let held =
            |items: &[&m::RepresentationItemRef]| items.iter().filter(|&&i| *i == styled).count();
        let [design, draughting] = [held(&in_design), held(&in_draughting)];
        assert_eq!(design + draughting, 1, "{id:?} in a representation");
        if item.styles.iter().any(|s| null_assignments.contains(s)) {
            assert_eq!(draughting, 1, "{id:?} in a DRAUGHTING_MODEL");
        }
    }
}
