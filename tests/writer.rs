//! `write` streams an authored model's text to its output a chunk at a
//! time, and reports an output that fails.

mod common;

use step_io::write;

/// A builder model of `n` free vertices — about 100 bytes of text each.
fn vertices(n: u32) -> step_io::AuthoredModel {
    let mut b = step_io::StepBuilder::new();
    for i in 0..n {
        b.vertex([f64::from(i), 0.0, 0.0]).expect("vertex");
    }
    b.finish()
}

/// Records each write the writer makes.
#[derive(Default)]
struct Writes {
    sizes: Vec<usize>,
    bytes: Vec<u8>,
    flushes: usize,
}

impl std::io::Write for Writes {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.sizes.push(buf.len());
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.flushes += 1;
        Ok(())
    }
}

#[test]
fn write_sends_the_text_a_chunk_at_a_time() {
    const CHUNK: usize = 64 * 1024;
    let model = vertices(5_000);
    let mut out = Writes::default();
    write(&model, &mut out).expect("write");

    let text = common::text(&model);
    assert!(text.len() > 4 * CHUNK, "only {} bytes", text.len());
    assert_eq!(
        out.bytes,
        text.as_bytes(),
        "the same text, however it is sent"
    );
    assert!(out.sizes.len() > 4, "{} writes", out.sizes.len());
    let largest = out.sizes.iter().max().copied().unwrap_or(0);
    assert!(largest < 2 * CHUNK, "a write of {largest} bytes");
    assert_eq!(out.flushes, 1, "flushed once, at the end");
}

/// An output with room for `room` bytes, failing once it is full.
struct Full {
    room: usize,
}

impl std::io::Write for Full {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.room == 0 {
            return Err(std::io::Error::other("the disk is full"));
        }
        let taken = buf.len().min(self.room);
        self.room -= taken;
        Ok(taken)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_reports_a_failing_output() {
    let model = vertices(5_000);
    // Full at once, during the header, and partway through the entities.
    for room in [0, 100, 200_000] {
        let err = write(&model, Full { room }).expect_err("the output is full");
        assert_eq!(err.to_string(), "the disk is full", "room {room}");
    }
}
