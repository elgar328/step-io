//! The generator's own intermediate representation: the resolved set of arenas,
//! ref-enums, ENUMs and part-bags computed from the schema closure. `main.rs`
//! builds this, then `emit` writes Rust (incl. the runtime `StepModel`) from it.
//! (This is the code generator's IR — unrelated to any runtime data model.)

use std::collections::{BTreeMap, BTreeSet};

use crate::classify::{Kind, Resolver, pascal};
use crate::schema::{Schema, strip_optional};

/// A resolved attribute field of a simple entity / complex part.
#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    /// The entity declaring the attribute (lower case, as universal.toml
    /// names it): a supertype for an inherited attribute of a simple entity,
    /// the part itself for a complex part.
    pub origin: String,
    pub kind: Kind,
    /// `origin` declares the attribute NUMBER and this entity redeclares it
    /// INTEGER: `kind` is `Int`, and Part 21 (12.2.8) writes it as `origin`
    /// declares it, a real (`3.`).
    pub narrowed_number: bool,
    pub optional: bool,
    /// `*` (EXPRESS Derived) slot: the positional slot is kept on the wire as
    /// `*` and the field is dropped from the struct.
    pub derived: bool,
    /// The slot is conditionally `*` (some complex cases write a value, some
    /// write `*` — e.g. `named_unit.dimensions`). Modeled as `Option<T>` where
    /// `None` serializes as `*`. The field is KEPT (unlike `derived`).
    pub derivable: bool,
    /// Outer aggregation cardinality (schema `SET [n:m]`): minimum element
    /// count and optional maximum. `(0, None)` for scalars and unbounded
    /// aggregations.
    pub min: u32,
    pub max: Option<u32>,
    /// The outer aggregation is a `SET` (no two elements equal).
    pub set: bool,
    /// The bounds of each aggregation nested inside the outer one, outermost
    /// first (`LIST [2:?] OF LIST [2:?] OF …` → `[(2, None)]`); `(0, None)`
    /// for an unbounded level.
    pub nested: Vec<(u32, Option<u32>)>,
}

/// A simple entity that gets its own arena + typed id.
#[derive(Debug, Clone)]
pub struct SimpleEnt {
    pub name: String, // UPPER STEP keyword
    pub rust: String, // PascalCase struct name
    pub fields: Vec<Field>,
}

/// The parts that derive a complex part's attribute (UPPER names, sorted).
#[derive(Debug, Clone, Default)]
pub struct PartDerivers {
    /// Derive it in every edition declaring them.
    pub always: BTreeSet<String>,
    /// Derive it in some edition.
    pub sometimes: BTreeSet<String>,
    /// Derive it in their latest declaration (the output edition's).
    pub latest: BTreeSet<String>,
}

/// A complex part entity (variant of the generic part-bag enum).
#[derive(Debug, Clone)]
pub struct PartEnt {
    pub name: String, // UPPER STEP keyword
    pub rust: String, // PascalCase variant name
    pub fields: Vec<Field>,
}

/// One complex-part redeclaration of another part's attribute.
#[derive(Debug, Clone)]
pub struct ComplexNarrowing {
    /// Index in `ModelIr::parts` of the part that declares the attribute.
    pub owner: usize,
    /// The attribute's position among the owner's own fields.
    pub idx: usize,
    /// Index in `ModelIr::parts` of the part that redeclares it.
    pub by: usize,
    /// Indices in `ModelIr::simples` of the simple entities it admits, sorted.
    pub allowed: Vec<usize>,
    /// The complex parts (UPPER names) that make a complex target fit, sorted.
    pub fits: Vec<String>,
}

/// A discriminated ref enum over the concrete leaf entities a ref-target can be.
#[derive(Debug, Clone)]
pub struct RefEnum {
    pub rust: String, // e.g. CurveRef
    /// (variant ident, target simple-entity rust name) for simple arms.
    pub simple_arms: Vec<(String, String)>,
    /// Aggregate arms for `SELECT(.., named_list_type, ..)`: one per aggregate
    /// MEMBER — (variant ident, element ref-enum rust name e.g.
    /// `DatumReferenceElementRef`, UPPER wire type name e.g. `COMMON_DATUM_LIST`).
    /// The arm holds `Vec<{element}>`; on the wire a named aggregate select member
    /// is a Typed literal `WIRE((#a,#b))`, so the wire name is kept for read
    /// discrimination + write. A non-empty list makes this enum non-Copy.
    pub aggregate: Vec<(String, String, String)>,
    /// Enum arms for `SELECT(.., some_enum)`: (variant ident, generated enum rust
    /// name, UPPER wire type name e.g. `SIMPLE_DATUM_REFERENCE_MODIFIER`). A named
    /// enum select member is a Typed literal `WIRE(.TOKEN.)`, so the wire name is
    /// kept for read discrimination + write. The arm holds the (Copy) enum.
    pub enum_arms: Vec<(String, String, String)>,
    /// Scalar arms for `SELECT(.., parameter_value)`: (variant ident, scalar Kind
    /// [Real/Str], UPPER wire name). The arm payload is the bare scalar (`f64` /
    /// `String`) — the standard form is the Typed literal `WIRE(value)`, so write
    /// always emits typed via the wire name; read accepts both the typed and the
    /// (non-standard) bare form and keeps only the value (form is normalized).
    pub scalar_arms: Vec<(String, Kind, String)>,
    /// True when the target can resolve to a complex part-bag instance.
    pub has_complex: bool,
    /// The complex parts (UPPER names) that make a complex instance one of
    /// the target's types: a complex fits the reference when it has one.
    pub complex_parts: Vec<String>,
}

/// A generated Rust enum from an EXPRESS ENUM.
#[derive(Debug, Clone)]
pub struct GenEnum {
    pub rust: String,                   // PascalCase
    pub members: Vec<(String, String)>, // (TOKEN upper, Variant)
}

pub struct ModelIr {
    pub simples: Vec<SimpleEnt>,
    pub parts: Vec<PartEnt>,
    /// Redeclarations by one complex part of an attribute another part owns,
    /// that every edition shares (`union_safe`): a complex instance holding
    /// both parts must satisfy them on read. Sorted by (owner, idx).
    pub complex_narrowings: Vec<ComplexNarrowing>,
    pub ref_enums: BTreeMap<String, RefEnum>, // keyed by ref-target ty name
    pub enums: BTreeMap<String, GenEnum>,     // keyed by ENUM alias
    /// True when any complex part-bag instances exist (units).
    pub has_part_bag: bool,
    /// The bounds of each named aggregation an aggregate arm reads (`SET` or
    /// not, lower, upper), by UPPER wire name.
    pub aggregate_types: BTreeMap<String, (bool, u32, Option<u32>)>,
    /// The parts deriving each `derivable` part field, by (UPPER part name,
    /// field name).
    pub part_derivers: BTreeMap<(String, String), PartDerivers>,
    /// The number base (`"Real"`, `"Int"`, `"Num"`) of every defined type
    /// whose underlying type, through defined types, is REAL, INTEGER or
    /// NUMBER, by UPPER name.
    pub number_types: BTreeMap<String, &'static str>,
    /// Redeclarations by one complex part of a numeric attribute another
    /// part owns to another number base, that every edition shares
    /// (`union_safe`): (UPPER owner part, the attribute's position among the
    /// owner's own fields, UPPER redeclaring part, number base). Sorted.
    pub number_narrowings: Vec<(String, usize, String, &'static str)>,
    /// The number base a bare number of a numeric SELECT a field reads is
    /// taken by, by alias: the one its numeric leaf members share, or
    /// `"Num"` for REALs beside NUMBERs, as Part 21 writes both as a real.
    /// No SELECT holds INTEGERs beside either.
    pub select_number_bases: BTreeMap<String, &'static str>,
    /// The members of each SELECT of scalars a field reads, in the output
    /// edition, nested SELECTs flattened: (UPPER name, what it holds:
    /// `"Real"`, `"Int"`, `"Num"`, `"Text"` or `"Other"`), by alias. A SELECT
    /// the output edition lacks is absent.
    pub output_select_members: BTreeMap<String, Vec<(String, &'static str)>>,
    /// The members of each SELECT of scalars a field reads, in the union of
    /// editions, nested SELECTs flattened: UPPER names, sorted, by alias.
    pub read_select_members: BTreeMap<String, Vec<String>>,
}

/// The number base of the defined type or base type `ty`, through defined
/// types: `"Real"`, `"Int"` or `"Num"`; `None` for any other type.
pub fn number_base_of(schema: &Schema, ty: &str) -> Option<&'static str> {
    let mut t = ty.trim();
    for _ in 0..crate::classify::MAX_DEPTH {
        match t {
            "real" => return Some("Real"),
            "integer" => return Some("Int"),
            "number" => return Some("Num"),
            _ => {}
        }
        t = schema.types.get(t)?.aliased.trim();
    }
    panic!("number_base_of: `{ty}` too deep (cycle?)")
}

/// Build the schema closure from the domain seeds (fixed point).
///
/// An entity brings its parents and what its attributes name, but for the
/// members of the SELECTs `no_pull`. Subtypes are seeded, not followed (see
/// [`collect_ref_targets`]).
pub fn build_closure(
    schema: &Schema,
    res: &Resolver,
    seeds: &[String],
    exclude: &BTreeSet<String>,
    no_pull: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut set: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<String> = seeds.to_vec();
    while let Some(name) = stack.pop() {
        // Excluded entities never enter the closure (not generated); referrers
        // escape via the round-trip filter. Deferral knob, not a model bend.
        if exclude.contains(&name) {
            continue;
        }
        if !set.insert(name.clone()) {
            continue;
        }
        let Some(ent) = schema.entity.get(&name) else {
            continue; // synthetic / dangling — nothing to expand
        };
        // parents (supertype attrs flatten into this entity)
        for p in &ent.parents {
            if !set.contains(p) {
                stack.push(p.clone());
            }
        }
        // reachable via flattened attrs (own + inherited): Ref / SELECT / Vec(Ref).
        for a in schema.flattened_attrs(&name) {
            let (_, inner) = strip_optional(&a.ty);
            collect_ref_targets(res, no_pull, inner, &mut stack);
        }
    }
    set
}

/// Push every entity reachable through a ty's Ref / SELECT / Vec(Ref).
///
/// Ref-targets are added as the named entity / SELECT members only — NOT their
/// full subtype trees (blanket subtype expansion of abstract supertypes like
/// `curve`/`surface` leaks into out-of-domain PMI/maths entities with mixed
/// SELECTs). Concrete subtypes that actually appear in real-world input (e.g.
/// vertex_loop) are listed in the committed domain seeds instead — the seed
/// list IS the scoping mechanism. An instance of an un-seeded subtype panics
/// loudly at read (surfaced, not silently dropped).
fn collect_ref_targets(
    res: &Resolver,
    no_pull: &BTreeSet<String>,
    ty: &str,
    out: &mut Vec<String>,
) {
    let k = res.classify(ty, 0);
    push_kind_targets(res, no_pull, &k, out);
}

fn push_kind_targets(res: &Resolver, no_pull: &BTreeSet<String>, k: &Kind, out: &mut Vec<String>) {
    match k {
        Kind::Ref(target) => {
            for e in concrete_or_self(res, no_pull, target) {
                out.push(e);
            }
        }
        Kind::Vec(inner) => push_kind_targets(res, no_pull, inner, out),
        _ => {}
    }
}

/// Expand a ref-target ty (entity OR all-entity SELECT) to the entity names it
/// can name (the SELECT's direct entity members, or the entity itself).
fn concrete_or_self(res: &Resolver, no_pull: &BTreeSet<String>, target: &str) -> Vec<String> {
    if res.schema.entity.contains_key(target) {
        return vec![target.to_string()];
    }
    // SELECT alias: gather member entity names (recursing through nested selects).
    let mut out = Vec::new();
    select_entity_members(res, no_pull, target, &mut out, 0);
    out
}

/// The entities the SELECT `alias` names, nested SELECTs and aggregates
/// included, but for the members of the SELECTs `skip`.
fn select_entity_members(
    res: &Resolver,
    skip: &BTreeSet<String>,
    alias: &str,
    out: &mut Vec<String>,
    depth: u32,
) {
    if depth > 32 || skip.contains(alias) {
        return;
    }
    if !res.schema.types.contains_key(alias) {
        if res.schema.entity.contains_key(alias) {
            out.push(alias.to_string());
        }
        return;
    }
    if let Some(members) = res.select_members(alias) {
        for m in members {
            if res.schema.entity.contains_key(m) {
                out.push(m.to_string());
            } else if let Some(e) = res.agg_element(m) {
                // aggregate member (LIST/SET OF E) -> pull E's entities so the
                // aggregate arm's element ref-enum is generated and non-empty.
                if res.schema.entity.contains_key(&e) {
                    out.push(e);
                } else {
                    select_entity_members(res, skip, &e, out, depth + 1);
                }
            } else {
                select_entity_members(res, skip, m, out, depth + 1);
            }
        }
    }
}

/// Aggregate arms of a ref-target: for a SELECT with `LIST/SET OF E` members,
/// one arm per distinct element E -> (variant ident, element ref-enum rust name).
/// Empty for entities and non-aggregate selects.
fn aggregate_arms(res: &Resolver, target: &str) -> Vec<(String, String, String)> {
    let Some(members) = res.leaf_members(target) else {
        return Vec::new();
    };
    // One arm per aggregate MEMBER (named list/set types are wire-distinct via
    // their Typed literal name, so do NOT collapse by element type).
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for m in members {
        if let Some(e) = res.agg_element(m)
            && res.ref_like(&e, 0)
            && seen.insert(m.to_string())
        {
            out.push((pascal(m), format!("{}Ref", pascal(&e)), m.to_uppercase()));
        }
    }
    out
}

/// Scalar arms of a ref-target: for a SELECT with named-scalar members, one arm
/// per member -> (variant ident, scalar Kind, UPPER wire name). Empty otherwise.
fn scalar_arms(res: &Resolver, target: &str) -> Vec<(String, Kind, String)> {
    let Some(members) = res.leaf_members(target) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for m in members {
        if res.is_scalar_member(m) {
            // (variant ident, scalar Kind, UPPER wire name) — same wire rule as
            // aggregate_arms. A named scalar select member is written as a Typed
            // literal `WIRE(value)` (the standard form); the bare form `value` is
            // accepted on read but normalized to typed on write.
            out.push((pascal(m), res.classify(m, 0), m.to_uppercase()));
        }
    }
    out
}

/// Enum arms of a ref-target: for a SELECT with ENUM members, one arm per
/// distinct enum alias -> (variant ident, generated enum rust name). The enum
/// alias is also returned so the caller can add it to `want_enums`. Empty for
/// entities and selects without enum members.
fn enum_arms(res: &Resolver, target: &str) -> Vec<(String, String, String)> {
    let Some(members) = res.leaf_members(target) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for m in members {
        if let Some(alias) = res.enum_alias(m, 0)
            && seen.insert(alias.clone())
        {
            // (variant ident, enum rust name, enum alias for want_enums)
            out.push((pascal(&alias), pascal(&alias), alias));
        }
    }
    out
}

/// All closure entities a ref-target ty can name. The target is either an
/// entity (-> itself + transitive subtypes) or an all-entity SELECT alias (->
/// each member's entities + their subtypes). Result is intersected with the
/// closure (so only generated entities become arms).
fn subtypes_in_closure(
    schema: &Schema,
    res: &Resolver,
    closure: &BTreeSet<String>,
    children: &BTreeMap<String, Vec<String>>,
    target: &str,
) -> BTreeSet<String> {
    // Seed roots: the target entity, or the SELECT alias's member entities.
    let mut roots: Vec<String> = Vec::new();
    if schema.entity.contains_key(target) {
        roots.push(target.to_string());
    } else {
        select_entity_members(res, &BTreeSet::new(), target, &mut roots, 0);
    }
    let mut out = BTreeSet::new();
    let mut stack = roots;
    while let Some(n) = stack.pop() {
        if !out.insert(n.clone()) {
            continue;
        }
        if let Some(kids) = children.get(&n) {
            for k in kids {
                stack.push(k.clone());
            }
        }
    }
    out.intersection(closure).cloned().collect()
}

/// Invert `parents` into a child-list map.
pub fn build_children(schema: &Schema) -> BTreeMap<String, Vec<String>> {
    let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, ent) in &schema.entity {
        for p in &ent.parents {
            m.entry(p.clone()).or_default().push(name.clone());
        }
    }
    m
}

impl ModelIr {
    /// Build the full IR from the closure.
    pub fn build(
        schema: &Schema,
        res: &Resolver,
        closure: &BTreeSet<String>,
        complex_parts: &BTreeSet<String>,
        derived: &BTreeMap<String, Vec<(String, String)>>,
        derivable: &BTreeMap<String, BTreeSet<String>>,
    ) -> ModelIr {
        let children = build_children(schema);
        let has_part_bag = !complex_parts.is_empty();

        // Simple entities = EVERY closure entity gets a simple arena (flattened
        // attrs). dual-appearance: a complex-part entity ALSO gets a SimpleEnt
        // here AND a PartEnt below — the two are no longer mutually exclusive.
        // always-complex entities (units, rational b_spline) get an unused empty
        // arena (harmless); they are read via the complex path.
        let mut simples: Vec<SimpleEnt> = Vec::new();
        for name in closure {
            // Skip pure synthetic / non-entity names.
            if !schema.entity.contains_key(name) {
                continue;
            }
            let empty = BTreeSet::new();
            let fields = build_fields(
                schema,
                res,
                name,
                derived,
                derivable.get(name).unwrap_or(&empty),
            );
            simples.push(SimpleEnt {
                name: name.to_uppercase(),
                rust: pascal(name),
                fields,
            });
        }

        // Complex part entities -> part-bag variants (own_attrs only).
        let mut parts: Vec<PartEnt> = Vec::new();
        for name in complex_parts {
            let empty = BTreeSet::new();
            let fields = build_own_fields(
                schema,
                res,
                name,
                derived,
                derivable.get(name).unwrap_or(&empty),
            );
            parts.push(PartEnt {
                name: name.to_uppercase(),
                rust: pascal(name),
                fields,
            });
        }

        // Discriminated ref enums for every Ref(target) used by an emitted field.
        let mut ref_enums: BTreeMap<String, RefEnum> = BTreeMap::new();
        let mut enums: BTreeMap<String, GenEnum> = BTreeMap::new();
        let mut want_refs: BTreeSet<String> = BTreeSet::new();
        let mut want_enums: BTreeSet<String> = BTreeSet::new();
        for s in &simples {
            for f in &s.fields {
                collect_field_wants(&f.kind, &mut want_refs, &mut want_enums);
            }
        }
        for p in &parts {
            for f in &p.fields {
                collect_field_wants(&f.kind, &mut want_refs, &mut want_enums);
            }
        }
        // Expand: an aggregate-mixed SELECT needs its element E's ref-enum too
        // (the Agg arm holds Vec<{E}Ref>). Fixpoint in case E is itself such.
        let mut queue: Vec<String> = want_refs.iter().cloned().collect();
        while let Some(t) = queue.pop() {
            if let Some(members) = res.leaf_members(&t) {
                for m in members {
                    if let Some(e) = res.agg_element(m)
                        && res.ref_like(&e, 0)
                        && want_refs.insert(e.clone())
                    {
                        queue.push(e);
                    }
                }
            }
        }

        for target in &want_refs {
            let leaves = subtypes_in_closure(schema, res, closure, &children, target);
            let mut simple_arms: Vec<(String, String)> = Vec::new();
            let mut has_complex = false;
            let mut fitting_parts: Vec<String> = Vec::new();
            for leaf in &leaves {
                // dual-appearance: a leaf can be BOTH a simple arm (standalone
                // `#1=FOO(..)`) and resolve to a complex (`#2=(.. FOO(..) ..)`),
                // so set both independently (not else-if).
                if schema.entity.contains_key(leaf) {
                    simple_arms.push((pascal(leaf), pascal(leaf)));
                }
                if complex_parts.contains(leaf) {
                    has_complex = true;
                    fitting_parts.push(leaf.to_uppercase());
                }
            }
            simple_arms.sort();
            simple_arms.dedup();
            // enum arms (SELECT with ENUM members); register each enum for
            // generation via want_enums.
            let earms = enum_arms(res, target);
            for (_, _, alias) in &earms {
                want_enums.insert(alias.clone());
            }
            ref_enums.insert(
                target.clone(),
                RefEnum {
                    rust: format!("{}Ref", pascal(target)),
                    simple_arms,
                    aggregate: aggregate_arms(res, target),
                    enum_arms: earms
                        .into_iter()
                        .map(|(v, r, alias)| (v, r, alias.to_uppercase()))
                        .collect(),
                    scalar_arms: scalar_arms(res, target),
                    has_complex,
                    complex_parts: fitting_parts,
                },
            );
        }

        for alias in &want_enums {
            if let Some(ge) = build_enum(res, alias) {
                enums.insert(alias.clone(), ge);
            }
        }

        let mut aggregate_types = BTreeMap::new();
        for re in ref_enums.values() {
            for (_, _, wire) in &re.aggregate {
                let name = wire.to_lowercase();
                let ty = aggregate_repr(schema, &name);
                let keyword = crate::schema::agg_keyword(ty);
                let inner = crate::schema::agg_inner(ty).unwrap_or("");
                assert!(
                    matches!(keyword, Some("LIST" | "SET" | "BAG"))
                        && crate::schema::agg_keyword(aggregate_repr(schema, inner)).is_none(),
                    "aggregate arm `{wire}` = `{ty}` is not checked on read"
                );
                let (lo, hi) = crate::schema::agg_bounds(ty).unwrap_or((0, None));
                aggregate_types.insert(wire.clone(), (keyword == Some("SET"), lo, hi));
            }
        }

        let mut number_narrowings = Vec::new();
        for by in complex_parts {
            let Some(ent) = schema.entity.get(by) else {
                continue;
            };
            for r in &ent.redeclared_attrs {
                let (Some(owner), Some(true)) = (r.owner.as_deref(), r.union_safe) else {
                    continue;
                };
                if owner == by || !complex_parts.contains(owner) {
                    continue;
                }
                let own = schema.own_attrs(owner);
                let Some(idx) = own.iter().position(|a| a.name == r.name) else {
                    continue;
                };
                let narrowed = number_base_of(schema, strip_optional(&r.ty).1);
                let declared = number_base_of(schema, strip_optional(&own[idx].ty).1);
                if let (Some(b), Some(_)) = (narrowed, declared)
                    && narrowed != declared
                {
                    number_narrowings.push((owner.to_uppercase(), idx, by.to_uppercase(), b));
                }
            }
        }
        number_narrowings.sort();

        let complex_narrowings = complex_narrowings(
            schema,
            res,
            closure,
            &children,
            complex_parts,
            &simples,
            &parts,
        );
        ModelIr {
            simples,
            parts,
            complex_narrowings,
            ref_enums,
            enums,
            has_part_bag,
            aggregate_types,
            part_derivers: BTreeMap::new(),
            number_types: schema
                .types
                .keys()
                .filter_map(|t| number_base_of(schema, t).map(|b| (t.to_uppercase(), b)))
                .collect(),
            number_narrowings,
            select_number_bases: BTreeMap::new(),
            output_select_members: BTreeMap::new(),
            read_select_members: BTreeMap::new(),
        }
    }
}

impl ModelIr {
    /// The numeric SELECTs the fields read (`MeasureSelect`, `IntSelect`,
    /// inside lists too), by alias.
    fn numeric_selects(&self) -> Vec<&str> {
        self.scalar_selects(false)
    }

    /// The SELECTs of scalars the fields read (`MeasureSelect`, `IntSelect`,
    /// and with `strings` `StringSelect`, inside lists too), by alias.
    fn scalar_selects(&self, strings: bool) -> Vec<&str> {
        fn selects<'k>(k: &'k Kind, strings: bool, out: &mut Vec<&'k str>) {
            match k {
                Kind::MeasureSelect(a) | Kind::IntSelect(a) => out.push(a),
                Kind::StringSelect(a) if strings => out.push(a),
                Kind::Vec(inner) => selects(inner, strings, out),
                _ => {}
            }
        }
        let mut aliases = Vec::new();
        for f in self
            .simples
            .iter()
            .flat_map(|e| &e.fields)
            .chain(self.parts.iter().flat_map(|p| &p.fields))
        {
            selects(&f.kind, strings, &mut aliases);
        }
        aliases.sort_unstable();
        aliases.dedup();
        aliases
    }

    /// Fill [`ModelIr::output_select_members`] from the output edition
    /// `target`.
    pub fn fill_output_select_members(&mut self, target: &Schema) {
        fn held(target: &Schema, ty: &str) -> &'static str {
            let mut t = ty.trim();
            for _ in 0..crate::classify::MAX_DEPTH {
                match t {
                    "real" => return "Real",
                    "integer" => return "Int",
                    "number" => return "Num",
                    _ if t == "string" || t.starts_with("string(") => return "Text",
                    _ => {}
                }
                match target.types.get(t) {
                    Some(td) => t = td.aliased.trim(),
                    None => return "Other",
                }
            }
            panic!("held: `{ty}` too deep (cycle?)")
        }
        fn leaves(target: &Schema, alias: &str, out: &mut Vec<(String, &'static str)>, depth: u32) {
            assert!(depth < crate::classify::MAX_DEPTH, "`{alias}` too deep");
            let Some(members) = target
                .types
                .get(alias)
                .and_then(|td| crate::schema::select_members(td.aliased.trim()))
            else {
                return;
            };
            for m in members {
                let nested = target
                    .types
                    .get(m)
                    .is_some_and(|td| td.aliased.trim().starts_with("SELECT("));
                if nested {
                    leaves(target, m, out, depth + 1);
                } else if !out.iter().any(|(n, _)| *n == m.to_uppercase()) {
                    out.push((m.to_uppercase(), held(target, m)));
                }
            }
        }
        let mut map = BTreeMap::new();
        for alias in self.scalar_selects(true) {
            if !target.types.contains_key(alias) {
                continue;
            }
            let mut out = Vec::new();
            leaves(target, alias, &mut out, 0);
            map.insert(alias.to_owned(), out);
        }
        self.output_select_members = map;
    }

    /// Fill [`ModelIr::read_select_members`].
    pub fn fill_read_select_members(&mut self, res: &Resolver) {
        self.read_select_members = self
            .scalar_selects(true)
            .into_iter()
            .map(|alias| {
                let mut members: Vec<String> = res
                    .leaf_members(alias)
                    .unwrap_or_default()
                    .iter()
                    .map(|m| m.to_uppercase())
                    .collect();
                members.sort_unstable();
                (alias.to_owned(), members)
            })
            .collect();
    }

    /// Fill [`ModelIr::select_number_bases`].
    pub fn fill_select_number_bases(&mut self, res: &Resolver) {
        let mut out = BTreeMap::new();
        for alias in self.numeric_selects() {
            let bases: BTreeSet<_> = res
                .leaf_members(alias)
                .unwrap_or_default()
                .into_iter()
                .filter(|m| matches!(res.classify(m, 0), Kind::Real | Kind::Int | Kind::Number))
                .map(|m| self.number_types[&m.to_uppercase()])
                .collect();
            let b = match bases.len() {
                0 => continue,
                1 => bases.first().expect("one base"),
                _ => {
                    assert!(
                        !bases.contains("Int"),
                        "{alias}: a bare integer may be an INTEGER or a real"
                    );
                    "Num"
                }
            };
            out.insert(alias.to_owned(), b);
        }
        self.select_number_bases = out;
    }

    /// Assert that [`ModelIr::number_types`] covers every numeric member a
    /// numeric SELECT field reads and every scalar arm, and that each numeric
    /// scalar arm is a REAL (its reader takes a real only).
    pub fn check_number_types(&self, res: &Resolver) {
        for alias in self.numeric_selects() {
            for m in res.leaf_members(alias).unwrap_or_default() {
                if matches!(res.classify(m, 0), Kind::Real | Kind::Int | Kind::Number) {
                    assert!(
                        self.number_types.contains_key(&m.to_uppercase()),
                        "numeric member `{m}` of `{alias}` has no number base"
                    );
                }
            }
        }
        for re in self.ref_enums.values() {
            for (_, k, wire) in &re.scalar_arms {
                if matches!(k, Kind::Str) {
                    continue;
                }
                assert_eq!(
                    self.number_types.get(wire).copied(),
                    Some("Real"),
                    "scalar arm `{wire}` of `{}` is no REAL",
                    re.rust
                );
            }
        }
    }
}

fn collect_field_wants(k: &Kind, refs: &mut BTreeSet<String>, enums: &mut BTreeSet<String>) {
    match k {
        Kind::Ref(t) => {
            refs.insert(t.clone());
        }
        Kind::Enum(a) => {
            enums.insert(a.clone());
        }
        Kind::Vec(inner) => collect_field_wants(inner, refs, enums),
        _ => {}
    }
}

fn build_fields(
    schema: &Schema,
    res: &Resolver,
    name: &str,
    derived: &BTreeMap<String, Vec<(String, String)>>,
    derivable: &BTreeSet<String>,
) -> Vec<Field> {
    let dset = derived_set(schema, derived, name, /*flattened=*/ true);
    schema
        .flattened_attrs_with_origin(name)
        .iter()
        .map(|(origin, a)| {
            make_field(
                res,
                origin,
                a,
                is_derived(schema, &dset, origin, a),
                derivable,
            )
        })
        .collect()
}

fn build_own_fields(
    schema: &Schema,
    res: &Resolver,
    name: &str,
    derived: &BTreeMap<String, Vec<(String, String)>>,
    derivable: &BTreeSet<String>,
) -> Vec<Field> {
    let dset = derived_set(schema, derived, name, /*flattened=*/ false);
    schema
        .own_attrs(name)
        .iter()
        .map(|a| make_field(res, name, a, is_derived(schema, &dset, name, a), derivable))
        .collect()
}

/// Whether a DERIVE in `dset` covers attribute `a` that `origin` declares:
/// the DERIVE names it through `origin` or a subtype inheriting it, so an
/// attribute of the same name from another supertype stays explicit.
fn is_derived(
    schema: &Schema,
    dset: &BTreeSet<(String, String)>,
    origin: &str,
    a: &crate::schema::Attr,
) -> bool {
    dset.iter()
        .any(|(owner, attr)| *attr == a.name && schema.is_a(owner, origin))
}

/// Collect the derived (`*`) attributes, as (owner, name), that apply to an
/// entity. For flattened (simple) entities, also pull in ancestors' derived
/// hints.
fn derived_set(
    schema: &Schema,
    derived: &BTreeMap<String, Vec<(String, String)>>,
    name: &str,
    flattened: bool,
) -> BTreeSet<(String, String)> {
    let mut out: BTreeSet<(String, String)> = BTreeSet::new();
    if let Some(ds) = derived.get(name) {
        out.extend(ds.iter().cloned());
    }
    if flattened {
        // walk ancestors
        let mut stack = vec![name.to_string()];
        let mut seen = BTreeSet::new();
        while let Some(n) = stack.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            if let Some(ds) = derived.get(&n) {
                out.extend(ds.iter().cloned());
            }
            if let Some(ent) = schema.entity.get(&n) {
                for p in &ent.parents {
                    stack.push(p.clone());
                }
            }
        }
    }
    out
}

fn make_field(
    res: &Resolver,
    origin: &str,
    a: &crate::schema::Attr,
    hard: bool,
    derivable: &BTreeSet<String>,
) -> Field {
    let (optional, kind) = res.classify_attr(&a.ty);
    let narrowed_number = narrowed_number(res.schema, origin, a, &kind);
    // A flat `[derived]` entry hard-drops the slot; a complex-case `derived`
    // entry makes it conditionally `*` (kept as Option). The latter only
    // applies when not already a hard drop.
    let ty = aggregate_repr(res.schema, crate::schema::strip_optional(&a.ty).1);
    let (min, max) = crate::schema::agg_bounds(ty).unwrap_or((0, None));
    let keyword = crate::schema::agg_keyword(ty);
    let mut nested = Vec::new();
    let mut level = crate::schema::agg_inner(ty);
    while let Some(inner) = level {
        // Read checks each level's size; a level whose elements cannot be told
        // apart by size alone would pass unchecked.
        assert!(
            !matches!(crate::schema::agg_keyword(inner), Some("SET" | "ARRAY"))
                && aggregate_repr(res.schema, inner) == inner,
            "{}: nested aggregate `{inner}` is not checked on read",
            a.name
        );
        let Some(bounds) = crate::schema::agg_bounds(inner) else {
            break;
        };
        nested.push(bounds);
        level = crate::schema::agg_inner(inner);
    }
    assert!(
        keyword != Some("ARRAY"),
        "{}: ARRAY bounds are indices, not checked on read",
        a.name
    );
    Field {
        name: a.name.clone(),
        origin: origin.to_string(),
        kind,
        narrowed_number,
        optional,
        derived: hard,
        derivable: !hard && derivable.contains(&a.name),
        min,
        max,
        set: keyword == Some("SET"),
        nested,
    }
}

/// Whether `origin` declares `a` NUMBER and `a`, its type here, is INTEGER.
fn narrowed_number(schema: &Schema, origin: &str, a: &crate::schema::Attr, kind: &Kind) -> bool {
    let own = schema.own_attrs(origin);
    let declared = own.iter().find(|o| o.name == a.name).map_or("", |o| &o.ty);
    let declared = strip_optional(declared).1;
    // Down to what an aggregate, or an aggregate of them, holds.
    let (mut ty, mut held) = (declared, kind);
    while let Some(element) = crate::schema::agg_inner(aggregate_repr(schema, ty)) {
        ty = element;
        if let Kind::Vec(k) = held {
            held = k;
        }
    }
    let number = number_base_of(schema, ty) == Some("Num");
    // The writer and the reader narrow a single NUMBER, no list of them.
    assert!(
        ty == declared || !number || *held == Kind::Number,
        "{origin}.{}: a narrowed aggregate of NUMBER",
        a.name
    );
    number && *kind == Kind::Int
}

/// `ty`, or the aggregation a named aggregation type (`TYPE x = LIST [2:?] OF
/// y`) it names stands for, through any chain of type names.
fn aggregate_repr<'a>(schema: &'a Schema, ty: &'a str) -> &'a str {
    let mut t = ty;
    while crate::schema::agg_keyword(t).is_none() {
        match schema.types.get(t) {
            Some(td) => t = td.aliased.trim(),
            None => return ty,
        }
    }
    t
}

fn build_enum(res: &Resolver, alias: &str) -> Option<GenEnum> {
    let td = res.schema.types.get(alias)?;
    let members = crate::schema::enum_members(td.aliased.trim())?;
    Some(GenEnum {
        rust: pascal(alias),
        members: members
            .iter()
            .map(|m| (m.to_uppercase(), pascal(m)))
            .collect(),
    })
}

/// The union-safe redeclarations one complex part makes of an attribute
/// another complex part owns (see `ModelIr::complex_narrowings`).
fn complex_narrowings(
    schema: &Schema,
    res: &Resolver,
    closure: &BTreeSet<String>,
    children: &BTreeMap<String, Vec<String>>,
    complex_parts: &BTreeSet<String>,
    simples: &[SimpleEnt],
    parts: &[PartEnt],
) -> Vec<ComplexNarrowing> {
    let part_index = |name: &str| parts.iter().position(|p| p.name.eq_ignore_ascii_case(name));
    let simple_index = |name: &str| {
        simples
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(name))
    };
    let mut out = Vec::new();
    for by_name in complex_parts {
        let Some(ent) = schema.entity.get(by_name) else {
            continue;
        };
        for r in &ent.redeclared_attrs {
            let (Some(owner_name), Some(true)) = (r.owner.as_deref(), r.union_safe) else {
                continue;
            };
            if owner_name == by_name || !complex_parts.contains(owner_name) {
                continue;
            }
            let (Some(owner), Some(by)) = (part_index(owner_name), part_index(by_name)) else {
                continue;
            };
            let Some(idx) = schema
                .own_attrs(owner_name)
                .iter()
                .position(|a| a.name == r.name)
            else {
                continue;
            };
            let (_, inner) = strip_optional(&r.ty);
            let target = match res.classify(inner, 0) {
                Kind::Ref(t) => t,
                Kind::Vec(k) => match *k {
                    Kind::Ref(t) => t,
                    _ => continue,
                },
                _ => continue,
            };
            let leaves = subtypes_in_closure(schema, res, closure, children, &target);
            let mut allowed: Vec<usize> = leaves.iter().filter_map(|l| simple_index(l)).collect();
            allowed.sort_unstable();
            let mut fits: Vec<String> = leaves
                .iter()
                .filter(|l| complex_parts.contains(*l))
                .map(|l| l.to_uppercase())
                .collect();
            fits.sort_unstable();
            out.push(ComplexNarrowing {
                owner,
                idx,
                by,
                allowed,
                fits,
            });
        }
    }
    out.sort_by_key(|n| (n.owner, n.idx, n.by));
    out
}
