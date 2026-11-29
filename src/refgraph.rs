//! Walking a [`StepModel`] without naming its entity types:
//! [`StepModel::keys`] lists every entity, [`StepModel::references`] what one
//! entity references, and [`RefGraph`] the inverse.
//!
//! The model stores references in the forward direction: an entity points to
//! what it uses. Many read queries want the inverse ("what references this
//! entity?") — the [`scene`](crate::scene) handles need it to walk an
//! assembly or a shape upward. [`StepModel::ref_graph`] builds the index by
//! inverting every entity's outgoing references; the enumeration underneath is
//! generated, so no entity type is missed.

use std::iter::FusedIterator;

use crate::StepModel;
use crate::generated::model::EntityKey;
use crate::generated::walk::kind_len;
use crate::generated::write::Writer;

impl StepModel {
    /// Every entity of the model: kind by kind, in [`EntityKey`]'s declaration
    /// order, and each kind in the model's order — the order
    /// [`RefGraph::referrers`] lists in. A key's id is the entity's position
    /// among the entities of its type, not its `#` number in the file; a
    /// complex instance has one key, [`EntityKey::ComplexEntity`].
    pub fn keys(&self) -> impl ExactSizeIterator<Item = EntityKey> + FusedIterator + '_ {
        let remaining = (0..EntityKey::KINDS).map(|k| kind_len(self, k)).sum();
        Keys {
            model: self,
            kind: 0,
            index: 0,
            len: kind_len(self, 0),
            remaining,
        }
    }

    /// The entities that the entity named by `key` references, in attribute
    /// order, once per reference (a polyline that lists a point twice gives
    /// it twice); for a complex instance, part by part. An unset attribute
    /// references nothing. Empty for a key out of this model's range.
    #[must_use]
    pub fn references(&self, key: EntityKey) -> Vec<EntityKey> {
        let (kind, i) = key.kind_index();
        let mut out = Vec::new();
        if (i as usize) < kind_len(self, kind) {
            Writer::deps_of(self, key, &mut out);
        }
        out
    }
}

/// [`StepModel::keys`]: the next key is entity `index` of kind `kind`, which
/// holds `len` entities; past the last kind, `kind` is [`EntityKey::KINDS`] and
/// `len` 0.
struct Keys<'m> {
    model: &'m StepModel,
    kind: usize,
    index: usize,
    len: usize,
    remaining: usize,
}

impl Iterator for Keys<'_> {
    type Item = EntityKey;

    #[allow(clippy::cast_possible_truncation)] // a model holds at most u32::MAX of a type
    fn next(&mut self) -> Option<EntityKey> {
        while self.index == self.len {
            if self.kind == EntityKey::KINDS {
                return None;
            }
            self.kind += 1;
            self.index = 0;
            self.len = kind_len(self.model, self.kind);
        }
        let key = EntityKey::from_kind_index(self.kind, self.index as u32);
        self.index += 1;
        self.remaining -= 1;
        Some(key)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl ExactSizeIterator for Keys<'_> {}

impl FusedIterator for Keys<'_> {}

/// An inverse-reference index: for each entity, the entities that reference it.
///
/// Entities are numbered densely, kind by kind; the referrers of entity `n`
/// are `referrers[starts[n]..starts[n + 1]]`.
pub struct RefGraph {
    /// The first number of each kind of entity, and the total at the end.
    bases: Vec<usize>,
    starts: Vec<usize>,
    referrers: Vec<EntityKey>,
}

impl StepModel {
    /// Build the reverse-reference index for this model.
    ///
    /// O(total references): two walks over the model's references, one to
    /// count them and one to place them. Build once and reuse for many
    /// reverse queries.
    #[must_use]
    pub fn ref_graph(&self) -> RefGraph {
        let mut bases = vec![0; EntityKey::KINDS + 1];
        for k in 0..EntityKey::KINDS {
            bases[k + 1] = bases[k] + kind_len(self, k);
        }
        let dense = |key: EntityKey| {
            let (kind, i) = key.kind_index();
            bases[kind] + i as usize
        };

        // Count each entity's referrers, then turn the counts into starts.
        let mut starts = vec![0; bases[EntityKey::KINDS] + 1];
        let mut any = None;
        let mut deps = Vec::new();
        for referrer in self.keys() {
            deps.clear();
            Writer::deps_of(self, referrer, &mut deps);
            for &target in &deps {
                starts[dense(target) + 1] += 1;
                any = Some(referrer);
            }
        }
        for n in 1..starts.len() {
            starts[n] += starts[n - 1];
        }

        // Place the referrers, each entity's in `keys()` order.
        let Some(any) = any else {
            return RefGraph {
                bases,
                starts,
                referrers: Vec::new(),
            };
        };
        // Each entity's start serves as its cursor; once all are placed it
        // holds the next entity's start, so the starts shift back by one.
        let n = starts.len() - 1;
        let mut referrers = vec![any; starts[n]];
        for referrer in self.keys() {
            deps.clear();
            Writer::deps_of(self, referrer, &mut deps);
            for &target in &deps {
                let at = &mut starts[dense(target)];
                referrers[*at] = referrer;
                *at += 1;
            }
        }
        starts.copy_within(0..n, 1);
        starts[0] = 0;
        RefGraph {
            bases,
            starts,
            referrers,
        }
    }
}

impl RefGraph {
    /// The entities that reference `target` (empty if none), in
    /// [`StepModel::keys`] order. An entity that references `target` more than once,
    /// such as a closed edge from a vertex to itself, is listed once per
    /// reference.
    #[must_use]
    pub fn referrers(&self, target: EntityKey) -> &[EntityKey] {
        let (kind, i) = target.kind_index();
        let n = self.bases[kind] + i as usize;
        if n >= self.bases[kind + 1] {
            return &[];
        }
        &self.referrers[self.starts[n]..self.starts[n + 1]]
    }
}
