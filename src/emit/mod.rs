//! [`write()`] — the Part 21 envelope, the last step of writing.
//!
//! [`write()`] serializes an [`AuthoredModel`] to Part 21 text on an
//! [`io::Write`]. The `DATA` section comes from the generated writer; the
//! `HEADER` section, `FILE_SCHEMA` included, comes from the model's own
//! [`FileHeader`] ([`StepModel::header`]). Conformance is the authoring
//! layer's job: [`crate::Ap242Author`] admits only AP242 entities, checked
//! against the schema as they enter, and stamps the AP242 schema identity on
//! the header, so an authored model writes out as an AP242 file.

use std::io;

use crate::generated::model::StepModel;
use crate::generated::write::Writer;
use crate::header::FileHeader;

/// A model made by the authoring layer — [`StepBuilder::finish`] or
/// [`Ap242Author::finish`] — the one kind of model [`write()`] takes.
///
/// It holds only AP242 entities, checked as they entered, under the AP242
/// schema identity. [`model`](Self::model) reads it with the API of any
/// model ([`StepModel::scene`], [`StepModel::attributes`], `model[id]`).
///
/// [`StepBuilder::finish`]: crate::StepBuilder::finish
/// [`Ap242Author::finish`]: crate::Ap242Author::finish
#[derive(Debug)]
pub struct AuthoredModel(StepModel);

impl AuthoredModel {
    pub(crate) fn new(model: StepModel) -> Self {
        Self(model)
    }

    /// The model, to read as any model is read.
    ///
    /// ```
    /// let mut b = step_io::StepBuilder::new();
    /// b.part("bracket");
    /// let authored = b.finish();
    /// let names: Vec<_> = authored
    ///     .model()
    ///     .scene()
    ///     .all_products()
    ///     .map(|p| p.name().to_owned())
    ///     .collect();
    /// assert_eq!(names, ["bracket"]);
    /// ```
    #[must_use]
    pub fn model(&self) -> &StepModel {
        &self.0
    }
}

/// Write the authored model as Part 21 text to `out` — the model's own
/// header ([`StepModel::header`], `FILE_SCHEMA` included) plus every entity.
///
/// An authored model carries the AP242 schema identity and holds only AP242
/// entities, checked as [`Ap242Author`](crate::Ap242Author) describes.
///
/// The text goes to `out` as it is written, in chunks of 64 KiB, and `out`
/// is flushed at the end, so a [`File`](std::fs::File) needs no
/// `BufWriter`. To get the text instead, pass a `&mut Vec<u8>`; the output
/// is ASCII, so it is always UTF-8.
///
/// ```no_run
/// # let model = step_io::StepBuilder::new().finish();
/// step_io::write(&model, std::fs::File::create("part.step")?)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// A model [`read()`](crate::read) makes is not authored, and is not
/// written:
///
/// ```compile_fail,E0308
/// let (model, _report) = step_io::read(&b""[..]).unwrap();
/// step_io::write(&model, Vec::new()).unwrap();
/// ```
///
/// # Errors
/// The first error writing to `out`. `out` then holds the file cut short.
pub fn write(model: &AuthoredModel, mut out: impl io::Write) -> io::Result<()> {
    let model = model.model();
    out.write_all(header_text(&model.header).as_bytes())?;
    Writer::new(model).emit_all(&mut out)?;
    out.write_all(b"ENDSEC;\nEND-ISO-10303-21;\n")?;
    out.flush()
}

/// Part 21 string literal for the HEADER section, written like the DATA
/// section's strings (plain ASCII, see `crate::parser::string::encode`).
fn header_str(s: &str) -> String {
    crate::parser::string::encode(s)
}

/// A HEADER string list; an empty list renders as the customary `('')`.
fn header_list(items: &[String]) -> String {
    if items.is_empty() {
        return "('')".to_owned();
    }
    let inner = items
        .iter()
        .map(|s| header_str(s))
        .collect::<Vec<_>>()
        .join(",");
    format!("({inner})")
}

/// The Part 21 text up to the DATA section's entities, built from `header`
/// — `FILE_SCHEMA` from [`FileHeader::schema`]'s raw strings (an empty raw
/// renders as the customary empty `('')`).
fn header_text(header: &FileHeader) -> String {
    let schema = if header.schema.raw.is_empty() {
        "''".to_owned()
    } else {
        header
            .schema
            .raw
            .iter()
            .map(|s| header_str(s))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION({desc},'2;1');\n\
         FILE_NAME({name},{stamp},{authors},{orgs},{pre},{orig},{auth});\n\
         FILE_SCHEMA(({schema}));\nENDSEC;\nDATA;\n",
        desc = header_list(&header.descriptions),
        name = header_str(&header.file_name),
        stamp = header_str(&header.time_stamp),
        authors = header_list(&header.authors),
        orgs = header_list(&header.organizations),
        pre = header_str(&header.preprocessor_version),
        orig = header_str(&header.originating_system),
        auth = header_str(&header.authorisation),
    )
}
