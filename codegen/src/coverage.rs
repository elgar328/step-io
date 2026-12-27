//! `codegen/coverage.toml` model — the hand-curated codegen support boundary
//! (NOT derived automatically from sample files). This is codegen POLICY (how far the generator
//! reaches), kept separate from the `schema/*.toml` schema data.
//!
//! - `cover`:   closure seed lists (per domain key); flattened into one seed set.
//! - `exclude`: entities kept out of the closure entirely.
//! - `no_pull`: SELECTs whose members the closure does not follow.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

#[derive(Deserialize, Default)]
pub struct Coverage {
    /// Domain-keyed closure seed lists (`[cover]`); main flattens `values()`.
    #[serde(default)]
    pub cover: BTreeMap<String, Vec<String>>,
    /// Entities kept OUT of the closure (never generated). Their referrers
    /// escape via the round-trip filter. Used to defer entities whose attrs need
    /// a generator capability not yet built, or for closure SCOPE.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// SELECTs whose members are not pulled into the closure. They still take
    /// every member that is in it.
    #[serde(default)]
    pub no_pull: BTreeSet<String>,
}
