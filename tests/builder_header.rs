//! Part 21 HEADER authoring through `StepBuilder::header_mut`: explicit fields
//! land verbatim (with escaping), the timestamp and preprocessor stamp are
//! automatic by default, and header parsing stays harmless on re-read.

mod common;

use step_io::build::{
    CurveInput, FaceBoundInput, Frame, MeshInput, MeshNormalsInput, StyleTarget, SurfaceInput,
};
use step_io::model as m;
use step_io::{Orientation, StepBuilder, read};

#[test]
fn explicit_header_lands_verbatim() {
    let mut b = StepBuilder::new();
    let h = b.header_mut();
    h.file_name = "wheel.step".to_owned();
    h.descriptions = vec!["wheel assembly".to_owned()];
    h.authors = vec!["John".to_owned()];
    h.organizations = vec!["ACME".to_owned()];
    h.originating_system = "KernelX 2.1".to_owned();
    h.time_stamp = "2026-01-01T00:00:00Z".to_owned();
    h.authorisation = "release".to_owned();
    b.part("wheel");
    let text = common::text(&b.finish());

    let expected_file_name = format!(
        "FILE_NAME('wheel.step','2026-01-01T00:00:00Z',('John'),('ACME'),'step-io {}','KernelX 2.1','release');",
        env!("CARGO_PKG_VERSION")
    );
    assert!(text.contains(&expected_file_name), "header: {text}");
    assert!(
        text.contains("FILE_DESCRIPTION(('wheel assembly'),'2;1');"),
        "description: {text}"
    );

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    let h = model.header();
    assert_eq!(h.descriptions, ["wheel assembly"]);
    assert_eq!(h.file_name, "wheel.step");
    assert_eq!(h.time_stamp, "2026-01-01T00:00:00Z");
    assert_eq!(h.authors, ["John"]);
    assert_eq!(h.organizations, ["ACME"]);
    assert_eq!(
        h.preprocessor_version,
        format!("step-io {}", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(h.originating_system, "KernelX 2.1");
    assert_eq!(h.authorisation, "release");
}

#[test]
fn default_header_stamps_time_and_preprocessor() {
    let b = StepBuilder::new();
    let text = common::text(&b.finish());

    // FILE_NAME('','<timestamp>',...) — second field auto-stamped.
    let line = text
        .lines()
        .find(|l| l.starts_with("FILE_NAME("))
        .expect("FILE_NAME line");
    let stamp = line.split('\'').nth(3).expect("timestamp field");
    assert!(!stamp.is_empty(), "timestamp must be auto-stamped: {line}");
    assert!(
        stamp.contains('T') && stamp.ends_with('Z'),
        "ISO UTC form: {stamp}"
    );
    assert!(line.contains("'step-io "), "preprocessor stamp: {line}");
}

/// The builder starts the header with its stamps, for the caller to see and
/// change.
#[test]
fn the_header_starts_stamped() {
    let b = StepBuilder::new();
    let h = b.header();
    assert!(h.time_stamp.ends_with('Z'), "{h:?}");
    assert_eq!(
        h.preprocessor_version,
        format!("step-io {}", env!("CARGO_PKG_VERSION"))
    );
    assert!(h.descriptions.is_empty() && h.file_name.is_empty());
}

/// Each `FILE_DESCRIPTION` entry is kept, through writing and reading back.
#[test]
fn several_descriptions_round_trip() {
    let entries = ["first", "second", "third"];
    let mut b = StepBuilder::new();
    b.header_mut().descriptions = entries.map(str::to_owned).to_vec();
    let text = common::text(&b.finish());
    assert!(
        text.contains("FILE_DESCRIPTION(('first','second','third'),'2;1');"),
        "{text}"
    );
    let (model, _report) = read(text.as_bytes()).expect("read");
    assert_eq!(model.header().descriptions, entries);
}

#[test]
fn header_strings_are_escaped() {
    let mut b = StepBuilder::new();
    b.header_mut().authors = vec!["O'Brien".to_owned()];
    b.header_mut().time_stamp = String::new();
    let text = common::text(&b.finish());
    assert!(text.contains("('O''Brien')"), "escaped author: {text}");

    // Explicit empty timestamp stays blank (reproducible-output escape hatch).
    let line = text
        .lines()
        .find(|l| l.starts_with("FILE_NAME("))
        .expect("FILE_NAME line");
    assert!(line.starts_with("FILE_NAME('','',"), "blank stamp: {line}");
}

#[test]
fn non_ascii_and_backslashes_round_trip_through_plain_ascii() {
    let file_name = "부품 ①.step";
    let description = "it's a \\ test 😀\nsecond line";
    let author = "홍길동";
    let part_name = r"C:\parts\받침대";

    let mut b = StepBuilder::new();
    let h = b.header_mut();
    h.file_name = file_name.to_owned();
    h.descriptions = vec![description.to_owned()];
    h.authors = vec![author.to_owned()];
    h.time_stamp = "2026-01-01T00:00:00Z".to_owned();
    b.part(part_name);
    let text = common::text(&b.finish());
    assert!(text.is_ascii(), "non-ASCII output:\n{text}");
    assert!(
        text.contains(r"'\X2\BD80D488\X0\ \X2\2460\X0\.step'"),
        "file name: {text}"
    );
    assert!(
        text.contains(r"'C:\\parts\\\X2\BC1BCE68B300\X0\'"),
        "part: {text}"
    );

    let (model, report) = read(text.as_bytes()).expect("re-read");
    assert!(report.dropped.is_empty(), "drops: {:?}", report.dropped);
    assert!(
        report.parse_warnings.is_empty(),
        "{:?}",
        report.parse_warnings
    );
    let header = model.header();
    assert_eq!(header.file_name, file_name);
    assert_eq!(header.descriptions, [description]);
    assert_eq!(header.authors, [author]);
    let scene = model.scene();
    let names: Vec<_> = scene.all_products().map(|p| p.name().to_owned()).collect();
    assert_eq!(names, [part_name]);
}

const STYLES: &str = "CAx-IF Rec.Pracs.---Model Styling and Organization---1.10---2025-08-01";
const MESHES: &str = "CAx-IF Rec.Pracs.---3D Tessellated Geometry---1.1---2019-08-22";
const ALTERNATIVES: &str = "CAx-IF Rec.Pracs.---Alternative Shapes---1.0---2025-10-20";

/// A triangular face.
fn face(b: &mut StepBuilder) -> m::AdvancedFaceId {
    let v = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].map(|p| b.vertex(p).expect("vertex"));
    let edges = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| {
        let edge = b.edge(v[i], v[j], CurveInput::Line).expect("edge");
        (edge, Orientation::Forward)
    });
    let plane = Frame {
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        ref_dir: [1.0, 0.0, 0.0],
    };
    b.face(
        SurfaceInput::Plane(plane),
        Orientation::Forward,
        vec![FaceBoundInput::outer(edges.to_vec())],
    )
    .expect("face")
}

/// The descriptions of a file with `parts`, each with a solid, a mesh, both
/// or neither, and those the caller gave first.
fn descriptions(parts: &[(bool, bool)], given: &[&str]) -> Vec<String> {
    let mut b = StepBuilder::new();
    b.header_mut().descriptions = given.iter().map(|&d| d.to_owned()).collect();
    for &(solid, mesh) in parts {
        let part = b.part("part");
        if solid {
            let face = face(&mut b);
            b.solid(part, "body", vec![face]).expect("solid");
        }
        if mesh {
            let input = MeshInput {
                points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                triangles: vec![[0, 1, 2]],
                normals: MeshNormalsInput::None,
            };
            b.mesh(part, "mesh", &input, None).expect("mesh");
        }
    }
    b.finish().model().header().descriptions.clone()
}

/// `finish` names the recommended practices it followed, after what the caller
/// gave.
#[test]
fn the_practices_followed_are_named() {
    assert_eq!(descriptions(&[(false, false)], &[]).len(), 0);
    assert_eq!(descriptions(&[(true, false)], &[]), [STYLES]);
    assert_eq!(descriptions(&[(false, true)], &[]), [MESHES]);
    // Meshes are an alternative only beside a solid of the same part.
    assert_eq!(
        descriptions(&[(true, false), (false, true)], &[]),
        [STYLES, MESHES]
    );
    assert_eq!(
        descriptions(&[(true, true)], &["a wheel"]),
        ["a wheel", STYLES, MESHES, ALTERNATIVES]
    );
    // One the caller named is left as it is, whatever its edition.
    let older = "CAx-IF Rec.Pracs.---Model Styling and Organization---1.8---2021-01-01";
    assert_eq!(
        descriptions(&[(true, true)], &[older, MESHES]),
        [older, MESHES, ALTERNATIVES]
    );
}

/// A layer is of the styling practice too, with no solid in the file. The
/// practice is not named where the caller has made the global representation.
#[test]
fn the_styling_practice_is_named_for_the_builders_own() {
    let mut b = StepBuilder::new();
    let f = face(&mut b);
    b.layer("L1", vec![StyleTarget::Face(f)]).expect("layer");
    assert_eq!(b.finish().model().header().descriptions, [STYLES]);

    let mut b = StepBuilder::new();
    let part = b.part("part");
    let f = face(&mut b);
    b.solid(part, "body", vec![f]).expect("solid");
    let red = step_io::scene::Rgb {
        red: 1.0,
        green: 0.0,
        blue: 0.0,
    };
    b.style(StyleTarget::Face(f), red, None).expect("style");
    let a = b.author();
    let context = a
        .add_geometric_representation_context("caller", "3D", 3)
        .expect("context");
    let point = a.add_cartesian_point("", [0.0; 3].into()).expect("point");
    let origin = a
        .add_axis2_placement3d("", m::CartesianPointRef::CartesianPoint(point), None, None)
        .expect("placement");
    a.add_draughting_model(
        "",
        vec![m::Ap242DraughtingModelItemSelectRef::Axis2Placement3d(
            origin,
        )],
        m::RepresentationContextRef::GeometricRepresentationContext(context),
    )
    .expect("draughting model");
    assert_eq!(b.finish().model().header().descriptions.len(), 0);
}
