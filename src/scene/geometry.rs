//! Read-only b-rep geometry navigation handles over a [`Scene`].
//!
//! The walk is `Solid` or `SurfaceModel → Shell → Face → Surface` and `Face →
//! Bound → Edge → Curve / Vertex → Point`. Surfaces and curves report their analytic kind
//! (`Plane`, `Cylindrical`, …); a shape outside the handled set comes back
//! as `SurfaceKind::Other` / `CurveKind::Other` carrying the raw STEP
//! keyword, never hidden.

// Every public method here is a pure read accessor; `#[must_use]` on each would be
// pure noise, so allow the pedantic lint module-wide.
#![allow(clippy::must_use_candidate)]

use crate::Orientation;
use crate::RefGraph;
use crate::scene::{Ctx, Scene};
// Alias the generated model module: bare supertype structs (`Face`, `Surface`,
// `Curve`, `Edge`, `Vertex`, `Point`, `Loop`) would shadow our handle names, so we
// never import them by bare name — everything generated is reached via `m::`.
use crate::generated::model as m;

/// Model-wide by-type queries. Naming convention: `all_*` returns every instance
/// of a type in the whole model (the storage is flat — one arena per type — so a
/// model-level query is always "find all of this type"); navigating *from* a
/// handle (e.g. `solid.faces()`) is unprefixed and scoped to that element.
/// `Scene::root_definitions` is unprefixed too: it filters the definitions
/// rather than listing a type. A move from a handle to any number of other
/// handles returns an iterator, a move to at most one an `Option`, and a move
/// to exactly one the handle itself (`face.surface()`); computed data (a
/// mesh's points, the warnings so far) comes as a `Vec`.
impl Scene<'_> {
    /// Every b-rep solid in the model — `MANIFOLD_SOLID_BREP` and
    /// `BREP_WITH_VOIDS` (solids with internal cavities).
    pub fn all_solids(&self) -> impl Iterator<Item = Solid<'_>> + '_ {
        let cx = self.ctx();
        let manifold = cx
            .model
            .manifold_solid_brep_arena
            .indices()
            .map(move |i| Solid::from_id(cx, m::ManifoldSolidBrepId(i)));
        let with_voids = cx
            .model
            .brep_with_voids_arena
            .indices()
            .map(move |i| Solid::from_void_id(cx, m::BrepWithVoidsId(i)));
        manifold.chain(with_voids)
    }

    /// Every surface model in the model (`SHELL_BASED_SURFACE_MODEL`).
    pub fn all_surface_models(&self) -> impl Iterator<Item = SurfaceModel<'_>> + '_ {
        let cx = self.ctx();
        cx.model
            .shell_based_surface_model_arena
            .indices()
            .map(move |i| SurfaceModel::from_id(cx, m::ShellBasedSurfaceModelId(i)))
    }

    /// Every face in the model (`ADVANCED_FACE` and `FACE_SURFACE`).
    pub fn all_faces(&self) -> impl Iterator<Item = Face<'_>> + '_ {
        let cx = self.ctx();
        let advanced = cx.model.advanced_face_arena.indices().map(move |i| Face {
            cx,
            which: FaceImpl::Advanced(m::AdvancedFaceId(i)),
        });
        let surfaces = cx.model.face_surface_arena.indices().map(move |i| Face {
            cx,
            which: FaceImpl::Surface(m::FaceSurfaceId(i)),
        });
        advanced.chain(surfaces)
    }

    /// Every edge in the model (`EDGE_CURVE`).
    pub fn all_edges(&self) -> impl Iterator<Item = Edge<'_>> + '_ {
        let cx = self.ctx();
        cx.model.edge_curve_arena.indices().map(move |i| Edge {
            cx,
            id: m::EdgeCurveId(i),
        })
    }

    /// Every vertex in the model (`VERTEX_POINT`).
    pub fn all_vertices(&self) -> impl Iterator<Item = Vertex<'_>> + '_ {
        let cx = self.ctx();
        cx.model.vertex_point_arena.indices().map(move |i| Vertex {
            cx,
            id: m::VertexPointId(i),
        })
    }

    /// Every geometric point in the model: each `CARTESIAN_POINT`, each of its
    /// subtypes `APLL_POINT` and `APLL_POINT_WITH_SURFACE` (the points of a
    /// PMI annotation's leader lines), and each complex instance with a
    /// `CARTESIAN_POINT` part.
    pub fn all_points(&self) -> impl Iterator<Item = Point<'_>> + '_ {
        let cx = self.ctx();
        let model = cx.model;
        let point = move |which| Point { cx, which };
        let cartesian = model
            .cartesian_point_arena
            .indices()
            .map(move |i| point(PointImpl::Cartesian(m::CartesianPointId(i))));
        let apll = model
            .apll_point_arena
            .indices()
            .map(move |i| point(PointImpl::Apll(m::ApllPointId(i))));
        let apll_with_surface = model
            .apll_point_with_surface_arena
            .indices()
            .map(move |i| point(PointImpl::ApllWithSurface(m::ApllPointWithSurfaceId(i))));
        let complex = model
            .complex_entity_arena
            .indices()
            .map(m::ComplexEntityId)
            .filter(move |&id| complex_point_coords(model, id).is_some())
            .map(move |id| point(PointImpl::Complex(id)));
        cartesian
            .chain(apll)
            .chain(apll_with_surface)
            .chain(complex)
    }
}

// ---------------------------------------------------------------------------
// Solid
// ---------------------------------------------------------------------------

/// A b-rep solid — a `MANIFOLD_SOLID_BREP`, or a `BREP_WITH_VOIDS` (a body with
/// internal cavities). Use [`voids`](Solid::voids) to reach the cavity shells.
#[derive(Clone, Copy)]
pub struct Solid<'m> {
    cx: Ctx<'m>,
    which: SolidImpl,
}

#[derive(Clone, Copy)]
enum SolidImpl {
    Manifold(m::ManifoldSolidBrepId),
    WithVoids(m::BrepWithVoidsId),
}

impl<'m> Solid<'m> {
    /// Construct a solid handle from a `MANIFOLD_SOLID_BREP` id — used by other
    /// scene modules (e.g. `product`) to bridge into geometry; the fields are
    /// otherwise private.
    pub(crate) fn from_id(cx: Ctx<'m>, id: m::ManifoldSolidBrepId) -> Self {
        Solid {
            cx,
            which: SolidImpl::Manifold(id),
        }
    }

    /// Construct a solid handle from a `BREP_WITH_VOIDS` id.
    pub(crate) fn from_void_id(cx: Ctx<'m>, id: m::BrepWithVoidsId) -> Self {
        Solid {
            cx,
            which: SolidImpl::WithVoids(id),
        }
    }

    /// The solid whose outer shell or void is the closed shell `cs`.
    pub(crate) fn of_closed_shell(cx: Ctx<'m>, cs: m::ClosedShellId) -> Option<Self> {
        let which = closed_shell_to_solid(cx.ref_graph(), cs)?;
        Some(Solid { cx, which })
    }

    /// (`name`, `outer` shell) — `MANIFOLD_SOLID_BREP` and `BREP_WITH_VOIDS`
    /// share this layout.
    fn name_and_outer(&self) -> (&'m str, &'m m::ClosedShellRef) {
        match self.which {
            SolidImpl::Manifold(i) => {
                let s = self.cx.model.manifold_solid_brep_arena.get(i.0);
                (self.cx.model.text(s.name), &s.outer)
            }
            SolidImpl::WithVoids(i) => {
                let s = self.cx.model.brep_with_voids_arena.get(i.0);
                (self.cx.model.text(s.name), &s.outer)
            }
        }
    }

    pub fn name(&self) -> &'m str {
        self.name_and_outer().0
    }

    /// This solid's global identity (a `Copy` key for maps / deduplication; two
    /// handles to the same entity share one `key()`).
    pub fn key(&self) -> m::EntityKey {
        match self.which {
            SolidImpl::Manifold(i) => m::EntityKey::ManifoldSolidBrep(i),
            SolidImpl::WithVoids(i) => m::EntityKey::BrepWithVoids(i),
        }
    }

    /// The colour styled onto this solid, if any.
    pub fn color(&self) -> Option<crate::scene::presentation::Rgb> {
        let this = self.about();
        crate::scene::presentation::colour_of(this.cx, this.key())
    }

    /// The transparency styled onto this solid (`0.0` opaque … `1.0` fully
    /// transparent), if any.
    pub fn transparency(&self) -> Option<f64> {
        let this = self.about();
        crate::scene::presentation::transparency_of(this.cx, this.key())
    }

    /// The name of the presentation layer this solid belongs to, if any.
    pub fn layer(&self) -> Option<&'m str> {
        crate::scene::presentation::layer_of(self.cx, self.key())
    }

    /// Whether this solid is visible — `false` if an `INVISIBILITY` hides it (via
    /// its styled item or its layer). Defaults to visible.
    pub fn is_visible(&self) -> bool {
        crate::scene::presentation::is_visible(self.cx, self.key())
    }

    /// The solid's outer shell and the way the solid uses it: `Reversed` when
    /// the shell is reached through an `ORIENTED_CLOSED_SHELL` with `.F.`
    /// (wrappers compose). `None` for a shell the scene cannot resolve (a
    /// complex instance, reported in [`Scene::warnings`]).
    pub fn outer(&self) -> Option<(Shell<'m>, Orientation)> {
        let this = self.about();
        let cx = this.cx;
        let (id, orientation) = resolve_closed_shell(cx, this.name_and_outer().1)?;
        Some((Shell::closed(cx, id), orientation))
    }

    /// Faces of the solid's outer shell — [`outer`](Self::outer)'s faces. A
    /// face points the way its own [`orientation`](Face::orientation) and the
    /// shell's orientation in [`outer`](Self::outer) give together.
    pub fn faces(&self) -> impl Iterator<Item = Face<'m>> + 'm {
        let this = self.about();
        this.outer()
            .into_iter()
            .flat_map(|(shell, _)| shell.faces())
    }

    /// The internal void shells of a `BREP_WITH_VOIDS`, one per cavity, each
    /// with the way the solid uses it. Writers differ: Open CASCADE writes a
    /// cavity's faces as an ordinary outward shell and reverses it with
    /// `.F.` (`Reversed` here); others write the faces already pointing into
    /// the hole and keep `.T.` (`Forward`). A face of a cavity points the way
    /// its own [`orientation`](Face::orientation) and the shell's orientation
    /// give together. Empty for a plain `MANIFOLD_SOLID_BREP`.
    pub fn voids(&self) -> impl Iterator<Item = (Shell<'m>, Orientation)> + 'm {
        let this = self.about();
        let cx = this.cx;
        let voids: &'m [m::OrientedClosedShellRef] = match this.which {
            SolidImpl::WithVoids(id) => &cx.model.brep_with_voids_arena.get(id.0).voids,
            SolidImpl::Manifold(_) => &[],
        };
        voids.iter().filter_map(move |ocs| {
            let m::OrientedClosedShellRef::OrientedClosedShell(o) = ocs else {
                cx.warn("BREP_WITH_VOIDS: void shell is a complex instance".to_owned());
                return None;
            };
            let (id, orientation) =
                resolve_oriented_closed_shell(cx, cx.model.oriented_closed_shell_arena.get(o.0))?;
            Some((Shell::closed(cx, id), orientation))
        })
    }
}

// ---------------------------------------------------------------------------
// Shell
// ---------------------------------------------------------------------------

/// A shell: a closed shell (`CLOSED_SHELL`) bounding a [`Solid`] — its outer
/// boundary or a cavity — or a closed or open shell (`OPEN_SHELL`) of a
/// [`SurfaceModel`]. How the solid or surface model uses the shell (forward or
/// reversed) comes with it from [`Solid::outer`], [`Solid::voids`] and
/// [`SurfaceModel::shells`], as an edge's direction in a loop comes with it
/// from [`Bound::oriented_edges`].
#[derive(Clone, Copy)]
pub struct Shell<'m> {
    cx: Ctx<'m>,
    which: ShellImpl,
}

#[derive(Clone, Copy)]
enum ShellImpl {
    Closed(m::ClosedShellId),
    Open(m::OpenShellId),
}

impl<'m> Shell<'m> {
    fn closed(cx: Ctx<'m>, id: m::ClosedShellId) -> Self {
        Shell {
            cx,
            which: ShellImpl::Closed(id),
        }
    }

    /// This shell's global identity (a `Copy` key for maps / deduplication;
    /// the `CLOSED_SHELL` or `OPEN_SHELL`, however it is wrapped).
    pub fn key(&self) -> m::EntityKey {
        match self.which {
            ShellImpl::Closed(i) => m::EntityKey::ClosedShell(i),
            ShellImpl::Open(i) => m::EntityKey::OpenShell(i),
        }
    }

    /// `true` for a `CLOSED_SHELL`, `false` for an `OPEN_SHELL`.
    pub fn is_closed(&self) -> bool {
        matches!(self.which, ShellImpl::Closed(_))
    }

    /// (`name`, `cfs_faces`) — the two shells share this layout.
    fn parts(&self) -> (&'m str, &'m [m::FaceRef]) {
        let model = self.cx.model;
        match self.which {
            ShellImpl::Closed(i) => {
                let s = model.closed_shell_arena.get(i.0);
                (model.text(s.name), &s.cfs_faces)
            }
            ShellImpl::Open(i) => {
                let s = model.open_shell_arena.get(i.0);
                (model.text(s.name), &s.cfs_faces)
            }
        }
    }

    pub fn name(&self) -> &'m str {
        self.parts().0
    }

    /// The faces of this shell, as stored (each with its own
    /// [`orientation`](Face::orientation)).
    pub fn faces(&self) -> impl Iterator<Item = Face<'m>> + use<'m> {
        let this = self.about();
        let cx = this.cx;
        this.parts()
            .1
            .iter()
            .filter_map(move |fr| Face::from_ref(cx, fr))
    }

    /// The solid this closed shell bounds, as its outer shell or a cavity —
    /// directly or through `ORIENTED_CLOSED_SHELL` wrappers. `None` for an
    /// open shell or a shell of a surface model.
    pub fn solid(&self) -> Option<Solid<'m>> {
        let ShellImpl::Closed(id) = self.which else {
            return None;
        };
        Solid::of_closed_shell(self.cx, id)
    }

    /// The surface model this shell belongs to — directly or, for a closed
    /// shell, through `ORIENTED_CLOSED_SHELL` wrappers. `None` for a shell of a
    /// solid.
    pub fn surface_model(&self) -> Option<SurfaceModel<'m>> {
        let cx = self.cx;
        let rg = cx.ref_graph();
        let pick = |r: m::EntityKey| match r {
            m::EntityKey::ShellBasedSurfaceModel(id) => Some(SurfaceModel { cx, id }),
            _ => None,
        };
        match self.which {
            ShellImpl::Closed(id) => closed_shell_user(rg, id, pick),
            ShellImpl::Open(_) => rg.referrers(self.key()).iter().find_map(|&r| pick(r)),
        }
    }

    /// The colour styled onto this shell, if any.
    pub fn color(&self) -> Option<crate::scene::presentation::Rgb> {
        let this = self.about();
        crate::scene::presentation::colour_of(this.cx, this.key())
    }

    /// The transparency styled onto this shell (`0.0` opaque … `1.0` fully
    /// transparent), if any.
    pub fn transparency(&self) -> Option<f64> {
        let this = self.about();
        crate::scene::presentation::transparency_of(this.cx, this.key())
    }

    /// The name of the presentation layer this shell belongs to, if any.
    pub fn layer(&self) -> Option<&'m str> {
        crate::scene::presentation::layer_of(self.cx, self.key())
    }

    /// Whether this shell is visible — `false` if an `INVISIBILITY` hides it
    /// (via its styled item or its layer). Defaults to visible.
    pub fn is_visible(&self) -> bool {
        crate::scene::presentation::is_visible(self.cx, self.key())
    }
}

// ---------------------------------------------------------------------------
// Surface model
// ---------------------------------------------------------------------------

/// A surface body (`SHELL_BASED_SURFACE_MODEL`): faces in open or closed shells
/// that bound no solid — a sheet, or a closed skin kept as surfaces.
#[derive(Clone, Copy)]
pub struct SurfaceModel<'m> {
    cx: Ctx<'m>,
    id: m::ShellBasedSurfaceModelId,
}

impl<'m> SurfaceModel<'m> {
    /// Construct a surface model handle from its id — used by other scene
    /// modules (e.g. `product`) to bridge into geometry.
    pub(crate) fn from_id(cx: Ctx<'m>, id: m::ShellBasedSurfaceModelId) -> Self {
        SurfaceModel { cx, id }
    }

    /// This surface model's global identity (a `Copy` key for maps /
    /// deduplication).
    pub fn key(&self) -> m::EntityKey {
        m::EntityKey::ShellBasedSurfaceModel(self.id)
    }

    pub fn name(&self) -> &'m str {
        let model = self.cx.model;
        model.text(model.shell_based_surface_model_arena.get(self.id.0).name)
    }

    /// The shells of this surface model, each with the way the model uses it:
    /// `Reversed` for a closed shell reached through an `ORIENTED_CLOSED_SHELL`
    /// with `.F.`. A vertex or wire shell, which has no faces, is reported in
    /// [`Scene::warnings`] and skipped.
    pub fn shells(&self) -> impl Iterator<Item = (Shell<'m>, Orientation)> + 'm {
        let this = self.about();
        let cx = this.cx;
        cx.model
            .shell_based_surface_model_arena
            .get(this.id.0)
            .sbsm_boundary
            .iter()
            .filter_map(move |b| match b {
                m::ShellRef::ClosedShell(i) => Some((Shell::closed(cx, *i), Orientation::Forward)),
                m::ShellRef::OpenShell(i) => Some((
                    Shell {
                        cx,
                        which: ShellImpl::Open(*i),
                    },
                    Orientation::Forward,
                )),
                m::ShellRef::OrientedClosedShell(i) => {
                    let oc = cx.model.oriented_closed_shell_arena.get(i.0);
                    let (id, orientation) = resolve_oriented_closed_shell(cx, oc)?;
                    Some((Shell::closed(cx, id), orientation))
                }
                m::ShellRef::VertexShell(_) | m::ShellRef::WireShell(_) => {
                    cx.warn(
                        "SHELL_BASED_SURFACE_MODEL: a vertex or wire shell is not read".to_owned(),
                    );
                    None
                }
                m::ShellRef::Complex(_) => {
                    cx.warn("SHELL_BASED_SURFACE_MODEL: shell is a complex instance".to_owned());
                    None
                }
            })
    }

    /// The faces of all this surface model's shells. A face points the way its
    /// own [`orientation`](Face::orientation) and its shell's orientation in
    /// [`shells`](Self::shells) give together.
    pub fn faces(&self) -> impl Iterator<Item = Face<'m>> + 'm {
        self.shells().flat_map(|(shell, _)| shell.faces())
    }

    /// The colour styled onto this surface model, if any.
    pub fn color(&self) -> Option<crate::scene::presentation::Rgb> {
        let this = self.about();
        crate::scene::presentation::colour_of(this.cx, this.key())
    }

    /// The transparency styled onto this surface model (`0.0` opaque … `1.0`
    /// fully transparent), if any.
    pub fn transparency(&self) -> Option<f64> {
        let this = self.about();
        crate::scene::presentation::transparency_of(this.cx, this.key())
    }

    /// The name of the presentation layer this surface model belongs to, if
    /// any.
    pub fn layer(&self) -> Option<&'m str> {
        crate::scene::presentation::layer_of(self.cx, self.key())
    }

    /// Whether this surface model is visible — `false` if an `INVISIBILITY`
    /// hides it (via its styled item or its layer). Defaults to visible.
    pub fn is_visible(&self) -> bool {
        crate::scene::presentation::is_visible(self.cx, self.key())
    }
}

// ---------------------------------------------------------------------------
// Face
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum FaceImpl {
    Advanced(m::AdvancedFaceId),
    Surface(m::FaceSurfaceId),
}

/// A bounded face of a solid or surface model (`ADVANCED_FACE` /
/// `FACE_SURFACE`) — a surface
/// trimmed by boundary loops, with an orientation.
#[derive(Clone, Copy)]
pub struct Face<'m> {
    cx: Ctx<'m>,
    which: FaceImpl,
}

impl<'m> Face<'m> {
    /// Construct a face handle from an `ADVANCED_FACE` id — used by other scene
    /// modules (e.g. `pmi` feature geometry) to bridge into geometry.
    pub(crate) fn from_advanced_face(cx: Ctx<'m>, id: m::AdvancedFaceId) -> Self {
        Face {
            cx,
            which: FaceImpl::Advanced(id),
        }
    }

    pub(crate) fn from_face_surface(cx: Ctx<'m>, id: m::FaceSurfaceId) -> Self {
        Face {
            cx,
            which: FaceImpl::Surface(id),
        }
    }

    fn from_ref(cx: Ctx<'m>, r: &m::FaceRef) -> Option<Self> {
        match r {
            m::FaceRef::AdvancedFace(i) => Some(Face {
                cx,
                which: FaceImpl::Advanced(*i),
            }),
            m::FaceRef::FaceSurface(i) => Some(Face {
                cx,
                which: FaceImpl::Surface(*i),
            }),
            m::FaceRef::Face(_) => {
                cx.warn("a bare FACE has no surface geometry; not read".to_owned());
                None
            }
            m::FaceRef::Complex(_) => {
                cx.warn("face is a complex instance; not read".to_owned());
                None
            }
        }
    }

    /// (`name`, `bounds`, `face_geometry`, `same_sense`) — `ADVANCED_FACE` and
    /// `FACE_SURFACE` share this layout.
    fn parts(&self) -> (&'m str, &'m [m::FaceBoundRef], &'m m::SurfaceRef, bool) {
        match self.which {
            FaceImpl::Advanced(i) => {
                let f = self.cx.model.advanced_face_arena.get(i.0);
                (
                    self.cx.model.text(f.name),
                    &f.bounds,
                    &f.face_geometry,
                    f.same_sense,
                )
            }
            FaceImpl::Surface(i) => {
                let f = self.cx.model.face_surface_arena.get(i.0);
                (
                    self.cx.model.text(f.name),
                    &f.bounds,
                    &f.face_geometry,
                    f.same_sense,
                )
            }
        }
    }

    pub fn name(&self) -> &'m str {
        self.parts().0
    }

    /// Whether this face's normal is its surface's normal
    /// ([`Forward`](Orientation::Forward)) or against it — the face's
    /// `same_sense` flag.
    pub fn orientation(&self) -> Orientation {
        Orientation::from_flag(self.parts().3)
    }

    /// The underlying (unbounded) surface this face sits on.
    pub fn surface(&self) -> Surface<'m> {
        Surface {
            cx: self.cx,
            r: self.parts().2,
        }
    }

    /// The boundary loops trimming this face.
    pub fn bounds(&self) -> impl Iterator<Item = Bound<'m>> + 'm {
        let this = self.about();
        let cx = this.cx;
        this.parts()
            .1
            .iter()
            .filter_map(move |br| Bound::from_ref(cx, br))
    }

    /// The point set used to size a bounded patch for an unbounded surface:
    /// the control points of every boundary edge's NURBS form and the vertex
    /// loops' vertices. The control hull contains the curve, so extents taken
    /// from these points are a *guaranteed* cover — a curved edge bulging past
    /// its vertices is included (vertices alone could under-cover). An edge
    /// that does not convert falls back to its two vertex points, or, closed on
    /// a curve that does not close, to that curve.
    fn boundary_points(&self) -> Vec<[f64; 3]> {
        let mut points = Vec::new();
        for bound in self.bounds() {
            if let Some(pt) = bound.vertex().and_then(|v| v.point()) {
                points.push(pt.xyz());
            }
            for edge in bound.edges() {
                let ends = edge.vertex_points();
                let closed = || crate::scene::nurbs::is_closed(&ends);
                let whole = || closed().then(|| edge.curve().to_nurbs()).flatten();
                match edge.to_nurbs().or_else(whole) {
                    Some(n) => points.extend(n.control_points),
                    None => points.extend(ends),
                }
            }
        }
        points
    }

    /// Whether this face, on a surface that closes at a point of the axis
    /// through `center` along `z`, holds that point inside: its loops run round
    /// the axis an odd number of times in all. The one rim of a cone's tip
    /// does; the two rims of a frustum do not, nor does a loop beside the axis.
    /// True where an edge that does not convert leaves the count open: a patch
    /// that reaches too far still covers the face.
    fn holds_point_on_axis(&self, center: [f64; 3], z: [f64; 3]) -> bool {
        let turns = |bound: Bound<'m>| {
            let edges = bound.oriented_edges().map(|(edge, orientation)| {
                let turns = crate::scene::nurbs::turns_about(&edge.to_nurbs()?, center, z);
                Some(match orientation {
                    Orientation::Forward => turns,
                    Orientation::Reversed => -turns,
                })
            });
            Some(edges.sum::<Option<f64>>()?.round().abs())
        };
        let turns = self.bounds().map(turns).sum::<Option<f64>>();
        turns.is_none_or(|n| n % 2.0 != 0.0)
    }

    /// The NURBS ([`NurbsSurface`](crate::scene::NurbsSurface)) form of this
    /// face's geometry. A surface that converts on its own (B-spline, sphere,
    /// torus, degenerate torus, an offset of a sphere or torus, a surface of
    /// revolution over a bounded profile) is returned whole via
    /// [`Surface::to_nurbs`]. An *unbounded* surface (plane, cylinder, cone,
    /// linear extrusion, a surface of revolution over a line, an offset of a
    /// plane, cylinder or cone — see [`Surface::to_nurbs`] for which offsets
    /// convert) is sized to the control points of its boundary edges' NURBS
    /// forms and to the vertices of its vertex loops — a guaranteed cover of
    /// the boundary where every edge converts (one that does not is covered by
    /// its two vertices only, or, closed on a curve that is not, by that
    /// curve); a cone, or the cone a line that meets the axis sweeps, reaches
    /// its apex where the boundary goes round it —
    /// and is the untrimmed base patch (the edge loops trim it separately).
    /// `None` if the kind is unsupported or the bounds are degenerate, or for a
    /// B-spline [`Surface::to_nurbs`] does not convert.
    pub fn to_nurbs(&self) -> Option<crate::scene::nurbs::NurbsSurface> {
        let this = self.about();
        if let Some(n) = this.surface().to_nurbs() {
            return Some(n);
        }
        let cx = this.cx;
        let pts = this.boundary_points();
        let holds = |center, z| this.holds_point_on_axis(center, z);
        let patch = match this.surface().kind() {
            SurfaceKind::Plane(p) => crate::scene::nurbs::plane_patch(cx, &p.position, 0.0, &pts),
            SurfaceKind::Cylindrical(c) => crate::scene::nurbs::cylinder_cone_patch(
                cx,
                &c.position,
                c.radius,
                0.0,
                &pts,
                holds,
            ),
            SurfaceKind::Conical(c) => crate::scene::nurbs::cylinder_cone_patch(
                cx,
                &c.position,
                c.radius,
                c.semi_angle,
                &pts,
                holds,
            ),
            SurfaceKind::LinearExtrusion(s) => {
                let curve = Curve::from_curve_ref(cx, &s.swept_curve);
                // An unbounded line profile is bounded by the face's points.
                let profile = if let CurveKind::Line(line) = curve.kind() {
                    crate::scene::nurbs::extruded_line_segment(cx, line, &s.extrusion_axis, &pts)?
                } else {
                    let profile = curve.to_nurbs();
                    if profile.is_none() && is_open_conic(&curve) {
                        cx.warn(format!(
                            "SURFACE_OF_LINEAR_EXTRUSION face.to_nurbs: profile {} is unbounded",
                            Ctx::keyword(curve.key())
                        ));
                    }
                    profile?
                };
                crate::scene::nurbs::extrude_patch(cx, &profile, &s.extrusion_axis, &pts)
            }
            // Bounded profiles were already handled whole by the surface-level
            // conversion above; what remains is the unbounded LINE profile
            // (a lathe-style cylinder/cone/hyperboloid), bounded here by the
            // face's vertices.
            SurfaceKind::Revolution(s) => {
                let curve = Curve::from_curve_ref(cx, &s.swept_curve);
                let CurveKind::Line(line) = curve.kind() else {
                    if is_open_conic(&curve) {
                        cx.warn(format!(
                            "SURFACE_OF_REVOLUTION face.to_nurbs: profile {} is unbounded",
                            Ctx::keyword(curve.key())
                        ));
                    }
                    return None;
                };
                let frame = crate::scene::nurbs::axis1_frame(cx, &s.axis_position)?;
                let seg = crate::scene::nurbs::revolved_line_segment(cx, line, frame, &pts, holds)?;
                Some(crate::scene::nurbs::revolve_curve(&seg, frame))
            }
            SurfaceKind::Offset(o) => crate::scene::nurbs::offset_patch(cx, o, &pts, holds),
            _ => None,
        };
        crate::scene::nurbs::finite_surface(cx, patch?)
    }

    /// This face's global identity (a `Copy` key for maps / deduplication; two
    /// handles to the same entity share one `key()`).
    pub fn key(&self) -> m::EntityKey {
        match self.which {
            FaceImpl::Advanced(i) => m::EntityKey::AdvancedFace(i),
            FaceImpl::Surface(i) => m::EntityKey::FaceSurface(i),
        }
    }

    /// The colour styled onto this face, if any.
    pub fn color(&self) -> Option<crate::scene::presentation::Rgb> {
        let this = self.about();
        crate::scene::presentation::colour_of(this.cx, this.key())
    }

    /// The transparency styled onto this face (`0.0` opaque … `1.0` fully
    /// transparent), if any.
    pub fn transparency(&self) -> Option<f64> {
        let this = self.about();
        crate::scene::presentation::transparency_of(this.cx, this.key())
    }

    /// The name of the presentation layer this face belongs to, if any.
    pub fn layer(&self) -> Option<&'m str> {
        crate::scene::presentation::layer_of(self.cx, self.key())
    }

    /// Whether this face is visible — `false` if an `INVISIBILITY` hides it (via
    /// its styled item or its layer). Defaults to visible.
    pub fn is_visible(&self) -> bool {
        crate::scene::presentation::is_visible(self.cx, self.key())
    }

    /// The b-rep solid this face belongs to, if any (reverse: a `CLOSED_SHELL`
    /// listing this face → a `MANIFOLD_SOLID_BREP` or `BREP_WITH_VOIDS` whose
    /// shell is that shell, directly or through an `ORIENTED_CLOSED_SHELL`).
    pub fn solid(&self) -> Option<Solid<'m>> {
        let rg = self.cx.ref_graph();
        for &r in rg.referrers(self.key()) {
            if let m::EntityKey::ClosedShell(cs) = r {
                if let Some(which) = closed_shell_to_solid(rg, cs) {
                    return Some(Solid { cx: self.cx, which });
                }
            }
        }
        None
    }

    /// The shell listing this face — a `CLOSED_SHELL` of a solid or surface
    /// model, or an `OPEN_SHELL` of a surface model.
    pub fn shell(&self) -> Option<Shell<'m>> {
        let cx = self.cx;
        cx.ref_graph()
            .referrers(self.key())
            .iter()
            .find_map(|r| match r {
                m::EntityKey::ClosedShell(i) => Some(Shell::closed(cx, *i)),
                m::EntityKey::OpenShell(i) => Some(Shell {
                    cx,
                    which: ShellImpl::Open(*i),
                }),
                _ => None,
            })
    }
}

// ---------------------------------------------------------------------------
// Surface
// ---------------------------------------------------------------------------

/// The geometry under a [`Face`]. Call [`Surface::kind`] to dispatch.
#[derive(Clone, Copy)]
pub struct Surface<'m> {
    cx: Ctx<'m>,
    r: &'m m::SurfaceRef,
}

/// The concrete surface geometry. Common kinds are typed; everything else is
/// `Other(keyword)` (the surface still exists — it is surfaced, not dropped).
/// A complex instance is `Other("COMPLEX")`: a rational B-spline surface
/// arrives this way, and [`Surface::to_nurbs`] still converts it.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum SurfaceKind<'m> {
    Plane(&'m m::Plane),
    Cylindrical(&'m m::CylindricalSurface),
    Conical(&'m m::ConicalSurface),
    Spherical(&'m m::SphericalSurface),
    Toroidal(&'m m::ToroidalSurface),
    /// A torus whose minor radius exceeds its major one: `select_outer`
    /// picks the outer lobe (the "apple") or the inner spindle (the "lemon").
    DegenerateToroidal(&'m m::DegenerateToroidalSurface),
    /// A surface at a constant `distance` along the normal of its basis
    /// surface, which [`Surface::basis_surface`] gives as a handle.
    Offset(&'m m::OffsetSurface),
    BSpline(&'m m::BSplineSurface),
    BSplineWithKnots(&'m m::BSplineSurfaceWithKnots),
    LinearExtrusion(&'m m::SurfaceOfLinearExtrusion),
    Revolution(&'m m::SurfaceOfRevolution),
    QuasiUniform(&'m m::QuasiUniformSurface),
    Uniform(&'m m::UniformSurface),
    Bezier(&'m m::BezierSurface),
    Other(&'static str),
}

impl<'m> Surface<'m> {
    /// This surface's global identity (a `Copy` key for maps / deduplication; a
    /// surface shared by several faces yields the same `key()`).
    pub fn key(&self) -> m::EntityKey {
        self.r.entity_key()
    }

    /// The rational-B-spline ([`NurbsSurface`](crate::scene::NurbsSurface))
    /// form of this surface, if the kind is supported and needs no bounds: a
    /// B-spline surface (with knots, rational, uniform, quasi-uniform,
    /// Bézier), a full sphere or torus, the part of a degenerate torus its
    /// `select_outer` picks, an offset of a sphere or torus, or a full
    /// revolution of a bounded profile. Open surfaces
    /// (plane, cylinder, cone, linear extrusion, a revolved line, and offsets
    /// of the first three) are unbounded and need a face's bounds, so they
    /// return `None` here — use [`Face::to_nurbs`] instead, which has the
    /// bounds. A B-spline whose
    /// degree is outside 1–60, whose knots decrease (by more than a rounding
    /// error, which is evened out) or are all equal, or whose knot
    /// multiplicities do not match its control points is `None` too, and so is
    /// a form with a number that is not finite, or a bare `B_SPLINE_SURFACE` or
    /// `RATIONAL_B_SPLINE_SURFACE` instance, which has no knots.
    ///
    /// An offset converts only over a plane, cylinder, cone, sphere or torus,
    /// and only where it keeps the surface's sense: not past a cylinder's axis or
    /// a sphere's centre, not with a torus tube shrunk past its centre circle
    /// or grown past the axis, not through a cone's apex. An offset of a
    /// free-form surface has no exact rational form; build it from
    /// [`basis_surface`](Self::basis_surface) and the distance.
    pub fn to_nurbs(&self) -> Option<crate::scene::nurbs::NurbsSurface> {
        let this = self.about();
        let cx = this.cx;
        let converted = match this.r {
            m::SurfaceRef::SphericalSurface(i) => {
                crate::scene::nurbs::sphere_to_nurbs(cx, cx.model.spherical_surface_arena.get(i.0))
            }
            m::SurfaceRef::ToroidalSurface(i) => {
                crate::scene::nurbs::torus_to_nurbs(cx, cx.model.toroidal_surface_arena.get(i.0))
            }
            m::SurfaceRef::DegenerateToroidalSurface(i) => {
                crate::scene::nurbs::degenerate_torus_to_nurbs(
                    cx,
                    cx.model.degenerate_toroidal_surface_arena.get(i.0),
                )
            }
            m::SurfaceRef::OffsetSurface(i) => {
                crate::scene::nurbs::offset_to_nurbs(cx, cx.model.offset_surface_arena.get(i.0))
            }
            m::SurfaceRef::BSplineSurfaceWithKnots(i) => {
                crate::scene::nurbs::bspline_surf_wk_to_nurbs(
                    cx,
                    cx.model.b_spline_surface_with_knots_arena.get(i.0),
                )
            }
            // A rational B-spline surface arrives as a complex instance.
            m::SurfaceRef::Complex(i) => crate::scene::nurbs::complex_bspline_surface_to_nurbs(
                cx,
                &cx.model.complex_entity_arena.get(i.0).parts,
            ),
            // A full revolution is closed in u, so a bounded profile gives the
            // whole surface (an unbounded LINE profile needs a face's bounds).
            m::SurfaceRef::SurfaceOfRevolution(i) => {
                let s = cx.model.surface_of_revolution_arena.get(i.0);
                let profile = Curve::from_curve_ref(cx, &s.swept_curve).to_nurbs()?;
                let frame = crate::scene::nurbs::axis1_frame(cx, &s.axis_position)?;
                Some(crate::scene::nurbs::revolve_curve(&profile, frame))
            }
            // Subtypes whose knot vectors are derived by a standard rule.
            m::SurfaceRef::UniformSurface(i) => {
                let s = cx.model.uniform_surface_arena.get(i.0);
                crate::scene::nurbs::uniform_family_surface_to_nurbs(
                    cx,
                    (s.u_degree, s.v_degree),
                    &s.control_points_list,
                    crate::scene::nurbs::KnotFamily::Uniform,
                )
            }
            m::SurfaceRef::QuasiUniformSurface(i) => {
                let s = cx.model.quasi_uniform_surface_arena.get(i.0);
                crate::scene::nurbs::uniform_family_surface_to_nurbs(
                    cx,
                    (s.u_degree, s.v_degree),
                    &s.control_points_list,
                    crate::scene::nurbs::KnotFamily::QuasiUniform,
                )
            }
            m::SurfaceRef::BezierSurface(i) => {
                let s = cx.model.bezier_surface_arena.get(i.0);
                crate::scene::nurbs::uniform_family_surface_to_nurbs(
                    cx,
                    (s.u_degree, s.v_degree),
                    &s.control_points_list,
                    crate::scene::nurbs::KnotFamily::Bezier,
                )
            }
            // Open surfaces: unbounded without a face (see above).
            m::SurfaceRef::Plane(_)
            | m::SurfaceRef::CylindricalSurface(_)
            | m::SurfaceRef::ConicalSurface(_)
            | m::SurfaceRef::SurfaceOfLinearExtrusion(_) => None,
            // The knots are on a subtype; a bare instance has none.
            m::SurfaceRef::BSplineSurface(_) | m::SurfaceRef::RationalBSplineSurface(_) => {
                let kw = crate::scene::Ctx::keyword(this.key());
                cx.warn(format!(
                    "{kw}.to_nurbs: a bare {kw} has no knots to convert"
                ));
                None
            }
            // A bare supertype instance carries no geometry to convert.
            _ => {
                let kw = crate::scene::Ctx::keyword(this.key());
                cx.warn(format!(
                    "{kw}.to_nurbs: a bare {kw} has no geometry to convert"
                ));
                None
            }
        };
        crate::scene::nurbs::finite_surface(cx, converted?)
    }

    /// The surface an `OFFSET_SURFACE` is offset from (its `basis_surface`);
    /// `None` for any other surface. The distance is on
    /// [`SurfaceKind::Offset`].
    pub fn basis_surface(&self) -> Option<Surface<'m>> {
        let m::SurfaceRef::OffsetSurface(i) = self.r else {
            return None;
        };
        Some(Surface {
            cx: self.cx,
            r: &self.cx.model.offset_surface_arena.get(i.0).basis_surface,
        })
    }

    pub fn kind(&self) -> SurfaceKind<'m> {
        let model = self.cx.model;
        match self.r {
            m::SurfaceRef::Plane(i) => SurfaceKind::Plane(model.plane_arena.get(i.0)),
            m::SurfaceRef::CylindricalSurface(i) => {
                SurfaceKind::Cylindrical(model.cylindrical_surface_arena.get(i.0))
            }
            m::SurfaceRef::ConicalSurface(i) => {
                SurfaceKind::Conical(model.conical_surface_arena.get(i.0))
            }
            m::SurfaceRef::SphericalSurface(i) => {
                SurfaceKind::Spherical(model.spherical_surface_arena.get(i.0))
            }
            m::SurfaceRef::ToroidalSurface(i) => {
                SurfaceKind::Toroidal(model.toroidal_surface_arena.get(i.0))
            }
            m::SurfaceRef::BSplineSurface(i) => {
                SurfaceKind::BSpline(model.b_spline_surface_arena.get(i.0))
            }
            m::SurfaceRef::BSplineSurfaceWithKnots(i) => {
                SurfaceKind::BSplineWithKnots(model.b_spline_surface_with_knots_arena.get(i.0))
            }
            m::SurfaceRef::BezierSurface(i) => {
                SurfaceKind::Bezier(model.bezier_surface_arena.get(i.0))
            }
            m::SurfaceRef::BoundedSurface(_) => SurfaceKind::Other("BOUNDED_SURFACE"),
            m::SurfaceRef::DegenerateToroidalSurface(i) => {
                SurfaceKind::DegenerateToroidal(model.degenerate_toroidal_surface_arena.get(i.0))
            }
            m::SurfaceRef::ElementarySurface(_) => SurfaceKind::Other("ELEMENTARY_SURFACE"),
            m::SurfaceRef::OffsetSurface(i) => {
                SurfaceKind::Offset(model.offset_surface_arena.get(i.0))
            }
            m::SurfaceRef::QuasiUniformSurface(i) => {
                SurfaceKind::QuasiUniform(model.quasi_uniform_surface_arena.get(i.0))
            }
            m::SurfaceRef::RationalBSplineSurface(_) => {
                SurfaceKind::Other("RATIONAL_B_SPLINE_SURFACE")
            }
            m::SurfaceRef::Surface(_) => SurfaceKind::Other("SURFACE"),
            m::SurfaceRef::SurfaceOfLinearExtrusion(i) => {
                SurfaceKind::LinearExtrusion(model.surface_of_linear_extrusion_arena.get(i.0))
            }
            m::SurfaceRef::SurfaceOfRevolution(i) => {
                SurfaceKind::Revolution(model.surface_of_revolution_arena.get(i.0))
            }
            m::SurfaceRef::SweptSurface(_) => SurfaceKind::Other("SWEPT_SURFACE"),
            m::SurfaceRef::UniformSurface(i) => {
                SurfaceKind::Uniform(model.uniform_surface_arena.get(i.0))
            }
            m::SurfaceRef::Complex(_) => SurfaceKind::Other("COMPLEX"),
        }
    }
}

// ---------------------------------------------------------------------------
// Bound (face boundary loop)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum BoundImpl {
    Inner(m::FaceBoundId),
    Outer(m::FaceOuterBoundId),
}

/// A boundary loop of a [`Face`] (`FACE_BOUND` / `FACE_OUTER_BOUND`).
#[derive(Clone, Copy)]
pub struct Bound<'m> {
    cx: Ctx<'m>,
    which: BoundImpl,
}

impl<'m> Bound<'m> {
    fn from_ref(cx: Ctx<'m>, r: &m::FaceBoundRef) -> Option<Self> {
        match r {
            m::FaceBoundRef::FaceBound(i) => Some(Bound {
                cx,
                which: BoundImpl::Inner(*i),
            }),
            m::FaceBoundRef::FaceOuterBound(i) => Some(Bound {
                cx,
                which: BoundImpl::Outer(*i),
            }),
            m::FaceBoundRef::Complex(_) => {
                cx.warn("face bound is a complex instance; not read".to_owned());
                None
            }
        }
    }

    /// `true` for `FACE_OUTER_BOUND`. The standard allows a face one at most,
    /// but some files mark several: both rims of a cylinder, say.
    pub fn is_outer(&self) -> bool {
        matches!(self.which, BoundImpl::Outer(_))
    }

    /// This bound's global identity (a `Copy` key for maps / deduplication).
    pub fn key(&self) -> m::EntityKey {
        match self.which {
            BoundImpl::Inner(i) => m::EntityKey::FaceBound(i),
            BoundImpl::Outer(i) => m::EntityKey::FaceOuterBound(i),
        }
    }

    fn loop_ref(&self) -> &'m m::LoopRef {
        match self.which {
            BoundImpl::Inner(i) => &self.cx.model.face_bound_arena.get(i.0).bound,
            BoundImpl::Outer(i) => &self.cx.model.face_outer_bound_arena.get(i.0).bound,
        }
    }

    /// Whether the face uses this loop as it runs
    /// ([`Forward`](Orientation::Forward)) or reversed — the `FACE_BOUND`
    /// `orientation` flag. One of the three orientation layers a kernel
    /// composes: [`Face::orientation`] (surface normal), this (whole loop),
    /// and the per-edge orientation of [`Bound::oriented_edges`].
    pub fn orientation(&self) -> Orientation {
        Orientation::from_flag(match self.which {
            BoundImpl::Inner(i) => self.cx.model.face_bound_arena.get(i.0).orientation,
            BoundImpl::Outer(i) => self.cx.model.face_outer_bound_arena.get(i.0).orientation,
        })
    }

    /// Edges of this boundary loop (only `EDGE_LOOP` loops carry edges; a
    /// `VERTEX_LOOP`, as at a cone's apex, has its one [`vertex`](Self::vertex)
    /// instead), without their per-edge orientation — use
    /// [`Bound::oriented_edges`] to assemble a wire.
    pub fn edges(&self) -> impl Iterator<Item = Edge<'m>> + 'm {
        self.oriented_edges().map(|(e, _)| e)
    }

    /// Edges of this boundary loop with each `ORIENTED_EDGE`'s orientation:
    /// [`Forward`](Orientation::Forward) means the edge is traversed in its
    /// own start → end direction at this position in the loop,
    /// [`Reversed`](Orientation::Reversed) end → start — what a kernel needs
    /// to assemble the loop into a wire without end-matching heuristics.
    pub fn oriented_edges(&self) -> impl Iterator<Item = (Edge<'m>, Orientation)> + 'm {
        let this = self.about();
        let cx = this.cx;
        resolve_edge_loop(cx, this.loop_ref())
            .into_iter()
            .flat_map(|el| el.edge_list.iter())
            .filter_map(move |oer| {
                let oe = resolve_oriented_edge(cx, oer)?;
                Some((
                    Edge::from_edge_ref(cx, &oe.edge_element)?,
                    Orientation::from_flag(oe.orientation),
                ))
            })
    }

    /// The one vertex of a `VERTEX_LOOP` boundary — a face that closes to a
    /// point, such as a cone at its apex. `None` for any other loop.
    pub fn vertex(&self) -> Option<Vertex<'m>> {
        let this = self.about();
        let m::LoopRef::VertexLoop(i) = this.loop_ref() else {
            return None;
        };
        Vertex::from_ref(
            this.cx,
            &this.cx.model.vertex_loop_arena.get(i.0).loop_vertex,
        )
    }
}

// ---------------------------------------------------------------------------
// Edge
// ---------------------------------------------------------------------------

/// An edge of a loop (`EDGE_CURVE`) — a curve bounded by two vertices.
#[derive(Clone, Copy)]
pub struct Edge<'m> {
    cx: Ctx<'m>,
    id: m::EdgeCurveId,
}

impl<'m> Edge<'m> {
    /// Construct an edge handle from an `EDGE_CURVE` id — used by other scene
    /// modules (e.g. `pmi` feature geometry) to bridge into geometry.
    pub(crate) fn from_id(cx: Ctx<'m>, id: m::EdgeCurveId) -> Self {
        Edge { cx, id }
    }

    fn from_edge_ref(cx: Ctx<'m>, r: &m::EdgeRef) -> Option<Self> {
        match r {
            m::EdgeRef::EdgeCurve(i) => Some(Edge { cx, id: *i }),
            m::EdgeRef::Edge(_) => {
                cx.warn("a bare EDGE has no curve; not read".to_owned());
                None
            }
            m::EdgeRef::OrientedEdge(_) => {
                cx.warn("an ORIENTED_EDGE's edge is another ORIENTED_EDGE; not read".to_owned());
                None
            }
            m::EdgeRef::Complex(_) => {
                cx.warn("edge is a complex instance; not read".to_owned());
                None
            }
        }
    }

    fn raw(&self) -> &'m m::EdgeCurve {
        self.cx.model.edge_curve_arena.get(self.id.0)
    }

    /// This edge's global identity (a `Copy` key for maps / deduplication; a
    /// shared edge reached from two faces yields the same `key()`).
    pub fn key(&self) -> m::EntityKey {
        m::EntityKey::EdgeCurve(self.id)
    }

    pub fn start(&self) -> Option<Vertex<'m>> {
        let this = self.about();
        Vertex::from_ref(this.cx, &this.raw().edge_start)
    }

    pub fn end(&self) -> Option<Vertex<'m>> {
        let this = self.about();
        Vertex::from_ref(this.cx, &this.raw().edge_end)
    }

    /// The underlying (unbounded) curve this edge lies on.
    pub fn curve(&self) -> Curve<'m> {
        Curve::from_curve_ref(self.cx, &self.raw().edge_geometry)
    }

    /// Whether the edge's start → end direction agrees with its curve's
    /// parameter direction (`EDGE_CURVE` `same_sense`). [`Edge::to_nurbs`]
    /// already accounts for it; an importer consuming the exact curve via
    /// [`Edge::curve`] composes it itself.
    pub fn same_sense(&self) -> bool {
        self.raw().same_sense
    }

    /// The colour of this edge's line style (`CURVE_STYLE.curve_colour`), if
    /// any.
    pub fn color(&self) -> Option<crate::scene::presentation::Rgb> {
        let this = self.about();
        crate::scene::presentation::curve_colour_of(this.cx, this.key())
    }

    /// The line width of this edge's style (`CURVE_STYLE.curve_width`, a raw
    /// measure value), if any; `None` for a width given as text
    /// (`DESCRIPTIVE_MEASURE`).
    pub fn width(&self) -> Option<f64> {
        let this = self.about();
        crate::scene::presentation::curve_width_of(this.cx, this.key())
    }

    /// The name of this edge's line font (`CURVE_STYLE.curve_font`) — a
    /// pre-defined name such as `continuous` or `dashed`, or a
    /// `CURVE_STYLE_FONT`'s own name — if any.
    pub fn line_font(&self) -> Option<&'m str> {
        let this = self.about();
        crate::scene::presentation::curve_font_of(this.cx, this.key())
    }

    /// The name of the presentation layer this edge belongs to, if any.
    pub fn layer(&self) -> Option<&'m str> {
        crate::scene::presentation::layer_of(self.cx, self.key())
    }

    /// Whether this edge is visible — `false` if an `INVISIBILITY` hides it
    /// (via its styled item or its layer). Defaults to visible.
    pub fn is_visible(&self) -> bool {
        crate::scene::presentation::is_visible(self.cx, self.key())
    }

    /// The NURBS ([`NurbsCurve`](crate::scene::NurbsCurve)) form of this
    /// edge: its geometry bounded between the two vertex points, in the edge's
    /// direction (start → end). Contrast with [`Curve::to_nurbs`], which
    /// converts the *whole* curve — here an unbounded line becomes the finite
    /// segment, a circle the arc between the vertices, a parabola or hyperbola
    /// the exact span between them, and an edge whose vertices coincide (a
    /// closed edge) the whole closed curve, in the edge's direction but
    /// starting at the curve's parameter origin, which need not be the vertex.
    /// An edge across the seam of a closed B-spline, where the B-spline starts
    /// and ends, converts to one curve, whose knots run on past the end of the
    /// B-spline's domain.
    /// `None` for a closed edge on a line,
    /// parabola or hyperbola or on a curve whose ends are apart, for a B-spline
    /// [`Curve::to_nurbs`] does not convert, for a circle or ellipse without a
    /// positive radius, for a form with a number that is not finite, and for
    /// vertices with no segment of the B-spline between them in the edge's
    /// direction, such as two that are off the curve and nearest to the same
    /// point of it; [`Scene::warnings`](crate::scene::Scene::warnings) says
    /// which.
    pub fn to_nurbs(&self) -> Option<crate::scene::nurbs::NurbsCurve> {
        let this = self.about();
        let cx = this.cx;
        let coords = |v: Option<Vertex<'m>>| Some(v?.point()?.xyz());
        let (Some(p0), Some(p1)) = (coords(this.start()), coords(this.end())) else {
            cx.warn("EDGE_CURVE.to_nurbs: unresolved edge vertex".to_owned());
            return None;
        };
        let raw = this.raw();
        let curve =
            crate::scene::nurbs::edge_to_nurbs(cx, &raw.edge_geometry, p0, p1, raw.same_sense)?;
        crate::scene::nurbs::finite_curve(cx, curve)
    }

    /// The positions of this edge's vertices that have one.
    fn vertex_points(&self) -> Vec<[f64; 3]> {
        let ends = [self.start(), self.end()].into_iter().flatten();
        ends.filter_map(|v| Some(v.point()?.xyz())).collect()
    }
}

// ---------------------------------------------------------------------------
// Curve
// ---------------------------------------------------------------------------

/// The geometry under an [`Edge`], or a curve a feature designates. Call
/// [`Curve::kind`] to dispatch.
#[derive(Clone, Copy)]
pub struct Curve<'m> {
    cx: Ctx<'m>,
    which: CurveImpl,
}

/// The concrete curve geometry. Common kinds are typed; everything else is
/// `Other(keyword)`. A complex instance is `Other("COMPLEX")`: a rational
/// B-spline curve arrives this way, and [`Curve::to_nurbs`] still converts it.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum CurveKind<'m> {
    Line(&'m m::Line),
    Circle(&'m m::Circle),
    Ellipse(&'m m::Ellipse),
    Parabola(&'m m::Parabola),
    Hyperbola(&'m m::Hyperbola),
    BSpline(&'m m::BSplineCurve),
    BSplineWithKnots(&'m m::BSplineCurveWithKnots),
    Trimmed(&'m m::TrimmedCurve),
    Polyline(&'m m::Polyline),
    Composite(&'m m::CompositeCurve),
    QuasiUniform(&'m m::QuasiUniformCurve),
    Uniform(&'m m::UniformCurve),
    Bezier(&'m m::BezierCurve),
    SurfaceCurve(&'m m::SurfaceCurve),
    SeamCurve(&'m m::SeamCurve),
    BoundedSurfaceCurve(&'m m::BoundedSurfaceCurve),
    IntersectionCurve(&'m m::IntersectionCurve),
    Other(&'static str),
}

// The curve reference is one id per curve subtype. An id-based cursor (like
// `Face`) keeps `Curve` `Copy` and lets it be built from an arena id — needed to
// reach a curve a feature's usage (GISU or IIRU) identifies, where only the id
// is available. This table generates the cursor enum, `key`, and the two
// constructors; `kind` is hand-written below.
macro_rules! curve_impl {
    ($( $V:ident, $id:ident );+ $(;)?) => {
        #[derive(Clone, Copy)]
        enum CurveImpl {
            $( $V(m::$id), )+
            Complex(m::ComplexEntityId),
        }

        impl<'m> Curve<'m> {
            /// This curve's global identity (a `Copy` key for maps / dedup; a
            /// curve shared by several edges yields the same `key()`).
            pub fn key(&self) -> m::EntityKey {
                match self.which {
                    $( CurveImpl::$V(i) => m::EntityKey::$V(i), )+
                    CurveImpl::Complex(i) => m::EntityKey::ComplexEntity(i),
                }
            }

            pub(crate) fn from_curve_ref(cx: Ctx<'m>, r: &m::CurveRef) -> Self {
                let which = match r {
                    $( m::CurveRef::$V(i) => CurveImpl::$V(*i), )+
                    m::CurveRef::Complex(i) => CurveImpl::Complex(*i),
                };
                Curve { cx, which }
            }

            /// A curve element of a `GEOMETRIC_SET`; `None` for any other element.
            pub(crate) fn from_set_select(
                cx: Ctx<'m>,
                r: &m::GeometricSetSelectRef,
            ) -> Option<Self> {
                let which = match r {
                    $( m::GeometricSetSelectRef::$V(i) => CurveImpl::$V(*i), )+
                    m::GeometricSetSelectRef::Complex(i) if is_complex_curve(cx.model, *i) => {
                        CurveImpl::Complex(*i)
                    }
                    _ => return None,
                };
                Some(Curve { cx, which })
            }

            /// A curve a feature's usage identifies (used by `pmi` feature
            /// geometry); `None` for a non-curve item.
            pub(crate) fn from_model_item(
                cx: Ctx<'m>,
                r: &m::GeometricModelItemRef,
            ) -> Option<Self> {
                let which = match r {
                    $( m::GeometricModelItemRef::$V(i) => CurveImpl::$V(*i), )+
                    m::GeometricModelItemRef::Complex(i) if is_complex_curve(cx.model, *i) => {
                        CurveImpl::Complex(*i)
                    }
                    _ => return None,
                };
                Some(Curve { cx, which })
            }
        }
    };
}

/// Whether a curve is a parabola or hyperbola, which no single NURBS covers.
fn is_open_conic(curve: &Curve<'_>) -> bool {
    matches!(
        curve.kind(),
        CurveKind::Parabola(_) | CurveKind::Hyperbola(_)
    )
}

/// Whether a complex instance is a curve (has a `CURVE` part), such as a
/// rational B-spline curve.
fn is_complex_curve(model: &m::StepModel, id: m::ComplexEntityId) -> bool {
    model
        .complex_entity_arena
        .get(id.0)
        .parts
        .iter()
        .any(|p| matches!(p, m::PartialEntity::Curve))
}

curve_impl! {
    BSplineCurve, BSplineCurveId;
    BSplineCurveWithKnots, BSplineCurveWithKnotsId;
    BezierCurve, BezierCurveId;
    BoundedCurve, BoundedCurveId;
    BoundedPcurve, BoundedPcurveId;
    BoundedSurfaceCurve, BoundedSurfaceCurveId;
    Circle, CircleId;
    CompositeCurve, CompositeCurveId;
    Conic, ConicId;
    Curve, CurveId;
    Ellipse, EllipseId;
    Hyperbola, HyperbolaId;
    IntersectionCurve, IntersectionCurveId;
    Line, LineId;
    Parabola, ParabolaId;
    Pcurve, PcurveId;
    Polyline, PolylineId;
    QuasiUniformCurve, QuasiUniformCurveId;
    RationalBSplineCurve, RationalBSplineCurveId;
    SeamCurve, SeamCurveId;
    SurfaceCurve, SurfaceCurveId;
    TrimmedCurve, TrimmedCurveId;
    UniformCurve, UniformCurveId;
}

impl<'m> Curve<'m> {
    /// The colour of this curve's line style (`CURVE_STYLE.curve_colour`), if any.
    pub fn color(&self) -> Option<crate::scene::presentation::Rgb> {
        let this = self.about();
        crate::scene::presentation::curve_colour_of(this.cx, this.key())
    }

    /// The line width of this curve's style (`CURVE_STYLE.curve_width`, a raw
    /// measure value), if any; `None` for a width given as text
    /// (`DESCRIPTIVE_MEASURE`).
    pub fn width(&self) -> Option<f64> {
        let this = self.about();
        crate::scene::presentation::curve_width_of(this.cx, this.key())
    }

    /// The name of this curve's line font (`CURVE_STYLE.curve_font`) — a
    /// pre-defined name such as `continuous` or `dashed`, or a
    /// `CURVE_STYLE_FONT`'s own name — if any.
    pub fn line_font(&self) -> Option<&'m str> {
        let this = self.about();
        crate::scene::presentation::curve_font_of(this.cx, this.key())
    }

    /// The name of the presentation layer this curve belongs to, if any.
    pub fn layer(&self) -> Option<&'m str> {
        crate::scene::presentation::layer_of(self.cx, self.key())
    }

    /// Whether this curve is visible — `false` if an `INVISIBILITY` hides it
    /// (via its styled item or its layer). Defaults to visible.
    pub fn is_visible(&self) -> bool {
        crate::scene::presentation::is_visible(self.cx, self.key())
    }

    /// The rational-B-spline ([`NurbsCurve`](crate::scene::NurbsCurve))
    /// form of this curve, if the kind is supported: a circle, an ellipse, the
    /// B-spline family (with knots, rational, uniform, quasi-uniform, Bézier),
    /// a polyline, a trimmed or composite curve, or the 3D curve of a curve on
    /// a surface. Returns the *full* analytic curve — trimming applied by an
    /// edge that uses this curve is **not** reflected here. `None` for a curve
    /// that needs bounds it alone lacks — an unbounded line, parabola or
    /// hyperbola; use [`Edge::to_nurbs`] there, or trim it — and for a B-spline
    /// whose degree is outside 1–60, whose knots decrease (by more than a
    /// rounding error, which is evened out) or are all equal, or whose knot
    /// multiplicities do not match its control points, for a circle or ellipse
    /// without a positive radius, for a form with a number that is not finite,
    /// or for a bare `B_SPLINE_CURVE` or
    /// `RATIONAL_B_SPLINE_CURVE` instance, which has no knots. A closed
    /// B-spline may be trimmed across its seam, as in [`Edge::to_nurbs`]. A
    /// trimmed parabola or hyperbola converts exactly; a
    /// trim given as a point is followed rather than its parameter, which
    /// writers disagree on for a parabola. A line, circle or ellipse follows
    /// the one its `master_representation` names, the point where that is
    /// `.UNSPECIFIED.`.
    pub fn to_nurbs(&self) -> Option<crate::scene::nurbs::NurbsCurve> {
        let this = self.about();
        let cx = this.cx;
        let converted = match this.which {
            CurveImpl::Circle(i) => {
                crate::scene::nurbs::circle_to_nurbs(cx, cx.model.circle_arena.get(i.0))
            }
            CurveImpl::Ellipse(i) => {
                crate::scene::nurbs::ellipse_to_nurbs(cx, cx.model.ellipse_arena.get(i.0))
            }
            CurveImpl::BSplineCurveWithKnots(i) => crate::scene::nurbs::bspline_wk_to_nurbs(
                cx,
                cx.model.b_spline_curve_with_knots_arena.get(i.0),
            ),
            // A rational B-spline arrives as a complex instance; dig its parts.
            CurveImpl::Complex(i) => crate::scene::nurbs::complex_bspline_curve_to_nurbs(
                cx,
                &cx.model.complex_entity_arena.get(i.0).parts,
            ),
            // A trimmed line/circle/ellipse/parabola/hyperbola → a bounded
            // segment/arc/span.
            CurveImpl::TrimmedCurve(i) => {
                crate::scene::nurbs::trimmed_to_nurbs(cx, cx.model.trimmed_curve_arena.get(i.0))
            }
            // Subtypes whose knot vector is derived by a standard rule.
            CurveImpl::UniformCurve(i) => {
                let c = cx.model.uniform_curve_arena.get(i.0);
                crate::scene::nurbs::uniform_family_curve_to_nurbs(
                    cx,
                    c.degree,
                    &c.control_points_list,
                    crate::scene::nurbs::KnotFamily::Uniform,
                )
            }
            CurveImpl::QuasiUniformCurve(i) => {
                let c = cx.model.quasi_uniform_curve_arena.get(i.0);
                crate::scene::nurbs::uniform_family_curve_to_nurbs(
                    cx,
                    c.degree,
                    &c.control_points_list,
                    crate::scene::nurbs::KnotFamily::QuasiUniform,
                )
            }
            CurveImpl::BezierCurve(i) => {
                let c = cx.model.bezier_curve_arena.get(i.0);
                crate::scene::nurbs::uniform_family_curve_to_nurbs(
                    cx,
                    c.degree,
                    &c.control_points_list,
                    crate::scene::nurbs::KnotFamily::Bezier,
                )
            }
            CurveImpl::Polyline(i) => {
                crate::scene::nurbs::polyline_to_nurbs(cx, cx.model.polyline_arena.get(i.0))
            }
            // A segment chain joined into one exact NURBS.
            CurveImpl::CompositeCurve(i) => {
                crate::scene::nurbs::composite_to_nurbs(cx, cx.model.composite_curve_arena.get(i.0))
            }
            // Surface-curve containers delegate to their 3D curve.
            CurveImpl::SurfaceCurve(i) => crate::scene::nurbs::surface_curve_3d_to_nurbs(
                cx,
                &cx.model.surface_curve_arena.get(i.0).curve_3d,
            ),
            CurveImpl::SeamCurve(i) => crate::scene::nurbs::surface_curve_3d_to_nurbs(
                cx,
                &cx.model.seam_curve_arena.get(i.0).curve_3d,
            ),
            CurveImpl::BoundedSurfaceCurve(i) => crate::scene::nurbs::surface_curve_3d_to_nurbs(
                cx,
                &cx.model.bounded_surface_curve_arena.get(i.0).curve_3d,
            ),
            CurveImpl::IntersectionCurve(i) => crate::scene::nurbs::surface_curve_3d_to_nurbs(
                cx,
                &cx.model.intersection_curve_arena.get(i.0).curve_3d,
            ),
            // Unbounded: an edge or a trim bounds them (see above).
            CurveImpl::Line(_) | CurveImpl::Parabola(_) | CurveImpl::Hyperbola(_) => None,
            CurveImpl::Pcurve(_) | CurveImpl::BoundedPcurve(_) => {
                cx.warn(format!(
                    "{}.to_nurbs: a curve in a surface's parameter space is not converted",
                    crate::scene::Ctx::keyword(this.key())
                ));
                None
            }
            // The knots are on a subtype; a bare instance has none.
            CurveImpl::BSplineCurve(_) | CurveImpl::RationalBSplineCurve(_) => {
                let kw = crate::scene::Ctx::keyword(this.key());
                cx.warn(format!(
                    "{kw}.to_nurbs: a bare {kw} has no knots to convert"
                ));
                None
            }
            // A bare supertype instance carries no geometry to convert.
            _ => {
                let kw = crate::scene::Ctx::keyword(this.key());
                cx.warn(format!(
                    "{kw}.to_nurbs: a bare {kw} has no geometry to convert"
                ));
                None
            }
        };
        crate::scene::nurbs::finite_curve(cx, converted?)
    }

    /// The 3D curve of a curve on a surface — `SURFACE_CURVE`, `SEAM_CURVE`,
    /// `BOUNDED_SURFACE_CURVE` or `INTERSECTION_CURVE` (its `curve_3d`), the
    /// geometry an edge on one follows. `None` for any other curve.
    pub fn curve_3d(&self) -> Option<Curve<'m>> {
        let model = self.cx.model;
        let r = match self.which {
            CurveImpl::SurfaceCurve(i) => &model.surface_curve_arena.get(i.0).curve_3d,
            CurveImpl::SeamCurve(i) => &model.seam_curve_arena.get(i.0).curve_3d,
            CurveImpl::BoundedSurfaceCurve(i) => {
                &model.bounded_surface_curve_arena.get(i.0).curve_3d
            }
            CurveImpl::IntersectionCurve(i) => &model.intersection_curve_arena.get(i.0).curve_3d,
            _ => return None,
        };
        Some(Curve::from_curve_ref(self.cx, r))
    }

    pub fn kind(&self) -> CurveKind<'m> {
        let model = self.cx.model;
        match self.which {
            CurveImpl::Line(i) => CurveKind::Line(model.line_arena.get(i.0)),
            CurveImpl::Circle(i) => CurveKind::Circle(model.circle_arena.get(i.0)),
            CurveImpl::Ellipse(i) => CurveKind::Ellipse(model.ellipse_arena.get(i.0)),
            CurveImpl::BSplineCurve(i) => CurveKind::BSpline(model.b_spline_curve_arena.get(i.0)),
            CurveImpl::BSplineCurveWithKnots(i) => {
                CurveKind::BSplineWithKnots(model.b_spline_curve_with_knots_arena.get(i.0))
            }
            CurveImpl::TrimmedCurve(i) => CurveKind::Trimmed(model.trimmed_curve_arena.get(i.0)),
            CurveImpl::BezierCurve(i) => CurveKind::Bezier(model.bezier_curve_arena.get(i.0)),
            CurveImpl::BoundedCurve(_) => CurveKind::Other("BOUNDED_CURVE"),
            CurveImpl::BoundedPcurve(_) => CurveKind::Other("BOUNDED_PCURVE"),
            CurveImpl::BoundedSurfaceCurve(i) => {
                CurveKind::BoundedSurfaceCurve(model.bounded_surface_curve_arena.get(i.0))
            }
            CurveImpl::CompositeCurve(i) => {
                CurveKind::Composite(model.composite_curve_arena.get(i.0))
            }
            CurveImpl::Conic(_) => CurveKind::Other("CONIC"),
            CurveImpl::Curve(_) => CurveKind::Other("CURVE"),
            CurveImpl::Hyperbola(i) => CurveKind::Hyperbola(model.hyperbola_arena.get(i.0)),
            CurveImpl::Parabola(i) => CurveKind::Parabola(model.parabola_arena.get(i.0)),
            CurveImpl::IntersectionCurve(i) => {
                CurveKind::IntersectionCurve(model.intersection_curve_arena.get(i.0))
            }
            CurveImpl::Pcurve(_) => CurveKind::Other("PCURVE"),
            CurveImpl::Polyline(i) => CurveKind::Polyline(model.polyline_arena.get(i.0)),
            CurveImpl::QuasiUniformCurve(i) => {
                CurveKind::QuasiUniform(model.quasi_uniform_curve_arena.get(i.0))
            }
            CurveImpl::RationalBSplineCurve(_) => CurveKind::Other("RATIONAL_B_SPLINE_CURVE"),
            CurveImpl::SeamCurve(i) => CurveKind::SeamCurve(model.seam_curve_arena.get(i.0)),
            CurveImpl::SurfaceCurve(i) => {
                CurveKind::SurfaceCurve(model.surface_curve_arena.get(i.0))
            }
            CurveImpl::UniformCurve(i) => CurveKind::Uniform(model.uniform_curve_arena.get(i.0)),
            CurveImpl::Complex(_) => CurveKind::Other("COMPLEX"),
        }
    }
}

// ---------------------------------------------------------------------------
// Vertex / Point
// ---------------------------------------------------------------------------

/// A topological vertex (`VERTEX_POINT`).
#[derive(Clone, Copy)]
pub struct Vertex<'m> {
    cx: Ctx<'m>,
    id: m::VertexPointId,
}

impl<'m> Vertex<'m> {
    fn from_ref(cx: Ctx<'m>, r: &m::VertexRef) -> Option<Self> {
        match r {
            m::VertexRef::VertexPoint(i) => Some(Vertex { cx, id: *i }),
            m::VertexRef::Vertex(_) => {
                cx.warn("a bare VERTEX has no point; not read".to_owned());
                None
            }
            m::VertexRef::Complex(_) => {
                cx.warn("vertex is a complex instance; not read".to_owned());
                None
            }
        }
    }

    /// This vertex's global identity (a `Copy` key for maps / deduplication).
    pub fn key(&self) -> m::EntityKey {
        m::EntityKey::VertexPoint(self.id)
    }

    /// The vertex's geometric point: a `CARTESIAN_POINT`, an `APLL_POINT`
    /// (with or without surface), or a complex instance with a
    /// `CARTESIAN_POINT` part. A bare `POINT`, or a complex one without that
    /// part, has no coordinates and is reported in
    /// [`Scene::warnings`](crate::scene::Scene::warnings).
    pub fn point(&self) -> Option<Point<'m>> {
        let this = self.about();
        let r = &this
            .cx
            .model
            .vertex_point_arena
            .get(this.id.0)
            .vertex_geometry;
        let point = Point::from_key(this.cx, r.entity_key());
        if point.is_none() {
            this.cx.warn(format!(
                "vertex point is a {} without coordinates; not read",
                Ctx::keyword(r.entity_key())
            ));
        }
        point
    }

    /// The edges that begin or end at this vertex (reverse: an `EDGE_CURVE` whose
    /// `edge_start` or `edge_end` is this vertex). A closed edge whose start and
    /// end are this same vertex is yielded once.
    pub fn edges(&self) -> impl Iterator<Item = Edge<'m>> + 'm {
        let cx = self.cx;
        let rg = cx.ref_graph();
        let mut out: Vec<Edge<'m>> = Vec::new();
        for &r in rg.referrers(m::EntityKey::VertexPoint(self.id)) {
            if let m::EntityKey::EdgeCurve(eid) = r {
                if !out.iter().any(|e| e.id == eid) {
                    out.push(Edge { cx, id: eid });
                }
            }
        }
        out.into_iter()
    }
}

/// A geometric point: a `CARTESIAN_POINT`, one of its subtypes `APLL_POINT`
/// and `APLL_POINT_WITH_SURFACE`, or a complex instance with a
/// `CARTESIAN_POINT` part.
#[derive(Clone, Copy)]
pub struct Point<'m> {
    cx: Ctx<'m>,
    which: PointImpl,
}

#[derive(Clone, Copy)]
enum PointImpl {
    Cartesian(m::CartesianPointId),
    Apll(m::ApllPointId),
    ApllWithSurface(m::ApllPointWithSurfaceId),
    /// Constructed only for a complex instance with a `CARTESIAN_POINT` part.
    Complex(m::ComplexEntityId),
}

/// The coordinates in a complex instance's `CARTESIAN_POINT` part, if it has one.
fn complex_point_coords(model: &m::StepModel, id: m::ComplexEntityId) -> Option<&[f64]> {
    model
        .complex_entity_arena
        .get(id.0)
        .parts
        .iter()
        .find_map(|p| match p {
            m::PartialEntity::CartesianPoint { coordinates } => Some(&coordinates[..]),
            _ => None,
        })
}

impl<'m> Point<'m> {
    /// A point handle for a `CARTESIAN_POINT` id — used by other scene modules
    /// (e.g. `pmi` feature geometry) to bridge into geometry.
    pub(crate) fn from_id(cx: Ctx<'m>, id: m::CartesianPointId) -> Self {
        Point {
            cx,
            which: PointImpl::Cartesian(id),
        }
    }

    /// A point handle for a reference to an entity that is a point, if it is
    /// one this handle covers; `None` (without a warning) otherwise.
    pub(crate) fn from_key(cx: Ctx<'m>, key: m::EntityKey) -> Option<Self> {
        let which = match key {
            m::EntityKey::CartesianPoint(i) => PointImpl::Cartesian(i),
            m::EntityKey::ApllPoint(i) => PointImpl::Apll(i),
            m::EntityKey::ApllPointWithSurface(i) => PointImpl::ApllWithSurface(i),
            m::EntityKey::ComplexEntity(i) if complex_point_coords(cx.model, i).is_some() => {
                PointImpl::Complex(i)
            }
            _ => return None,
        };
        Some(Point { cx, which })
    }

    /// This point's global identity (a `Copy` key for maps / deduplication).
    pub fn key(&self) -> m::EntityKey {
        match self.which {
            PointImpl::Cartesian(i) => m::EntityKey::CartesianPoint(i),
            PointImpl::Apll(i) => m::EntityKey::ApllPoint(i),
            PointImpl::ApllWithSurface(i) => m::EntityKey::ApllPointWithSurface(i),
            PointImpl::Complex(i) => m::EntityKey::ComplexEntity(i),
        }
    }

    /// The coordinates as a 3-vector, missing components padded with `0.0` —
    /// the form every consumer wants (see [`Point::coords`] for the raw slice).
    pub fn xyz(&self) -> [f64; 3] {
        let c = self.coords();
        [
            c.first().copied().unwrap_or(0.0),
            c.get(1).copied().unwrap_or(0.0),
            c.get(2).copied().unwrap_or(0.0),
        ]
    }

    /// The point's coordinates as written (`x, y[, z]`).
    pub fn coords(&self) -> &'m [f64] {
        let model = self.cx.model;
        match self.which {
            PointImpl::Cartesian(i) => &model.cartesian_point_arena.get(i.0).coordinates,
            PointImpl::Apll(i) => &model.apll_point_arena.get(i.0).coordinates,
            PointImpl::ApllWithSurface(i) => {
                &model.apll_point_with_surface_arena.get(i.0).coordinates
            }
            PointImpl::Complex(i) => complex_point_coords(model, i).unwrap_or(&[]),
        }
    }

    /// The marker colour of this point's style (`POINT_STYLE.marker_colour`),
    /// if any.
    pub fn color(&self) -> Option<crate::scene::presentation::Rgb> {
        let this = self.about();
        crate::scene::presentation::point_colour_of(this.cx, this.key())
    }

    /// The name of the presentation layer this point belongs to, if any.
    pub fn layer(&self) -> Option<&'m str> {
        crate::scene::presentation::layer_of(self.cx, self.key())
    }

    /// Whether this point is visible — `false` if an `INVISIBILITY` hides it
    /// (via its styled item or its layer). Defaults to visible.
    pub fn is_visible(&self) -> bool {
        crate::scene::presentation::is_visible(self.cx, self.key())
    }
}

// ---------------------------------------------------------------------------
// Reference resolvers (hand-written for the spike)
// ---------------------------------------------------------------------------

/// The solid whose outer shell or void is the closed shell `cs` — directly
/// or through `ORIENTED_CLOSED_SHELL` wrappers.
fn closed_shell_to_solid(rg: &RefGraph, cs: m::ClosedShellId) -> Option<SolidImpl> {
    closed_shell_user(rg, cs, |r| match r {
        m::EntityKey::ManifoldSolidBrep(msb) => Some(SolidImpl::Manifold(msb)),
        m::EntityKey::BrepWithVoids(bwv) => Some(SolidImpl::WithVoids(bwv)),
        _ => None,
    })
}

/// The first referrer `pick` accepts of the closed shell `cs` — directly or
/// through `ORIENTED_CLOSED_SHELL` wrappers.
fn closed_shell_user<T>(
    rg: &RefGraph,
    cs: m::ClosedShellId,
    pick: impl Fn(m::EntityKey) -> Option<T>,
) -> Option<T> {
    let mut level = vec![m::EntityKey::ClosedShell(cs)];
    for _ in 0..=SHELL_WRAP_DEPTH {
        let mut wrappers = Vec::new();
        for &key in &level {
            for &r in rg.referrers(key) {
                if let Some(found) = pick(r) {
                    return Some(found);
                }
                if matches!(r, m::EntityKey::OrientedClosedShell(_)) {
                    wrappers.push(r);
                }
            }
        }
        if wrappers.is_empty() {
            break;
        }
        level = wrappers;
    }
    None
}

/// How deep `ORIENTED_CLOSED_SHELL` wrappers are followed.
const SHELL_WRAP_DEPTH: usize = 8;

/// Resolve a `ClosedShellRef` to the underlying closed shell and the
/// orientation its `ORIENTED_CLOSED_SHELL` wrappers compose to. `Complex`
/// shells are not resolved (warned).
fn resolve_closed_shell(
    cx: Ctx<'_>,
    r: &m::ClosedShellRef,
) -> Option<(m::ClosedShellId, Orientation)> {
    match r {
        m::ClosedShellRef::ClosedShell(i) => Some((*i, Orientation::Forward)),
        m::ClosedShellRef::OrientedClosedShell(i) => {
            resolve_oriented_closed_shell(cx, cx.model.oriented_closed_shell_arena.get(i.0))
        }
        m::ClosedShellRef::Complex(_) => {
            cx.warn("closed shell is a complex instance".to_owned());
            None
        }
    }
}

/// [`resolve_closed_shell`] from an `ORIENTED_CLOSED_SHELL`.
pub(crate) fn resolve_oriented_closed_shell<'m>(
    cx: Ctx<'m>,
    mut oc: &'m m::OrientedClosedShell,
) -> Option<(m::ClosedShellId, Orientation)> {
    let mut forward = true;
    for _ in 0..SHELL_WRAP_DEPTH {
        forward ^= !oc.orientation;
        match &oc.closed_shell_element {
            m::ClosedShellRef::ClosedShell(i) => {
                return Some((*i, Orientation::from_flag(forward)));
            }
            m::ClosedShellRef::OrientedClosedShell(i) => {
                oc = cx.model.oriented_closed_shell_arena.get(i.0);
            }
            m::ClosedShellRef::Complex(_) => {
                cx.warn("closed shell is a complex instance".to_owned());
                return None;
            }
        }
    }
    cx.warn("ORIENTED_CLOSED_SHELL nesting too deep to resolve".to_owned());
    None
}

/// Resolve a `LoopRef` to an `EdgeLoop` (only edge loops carry edges; a vertex
/// loop is reached through [`Bound::vertex`]). Loops the scene does not read
/// are reported.
fn resolve_edge_loop<'m>(cx: Ctx<'m>, r: &m::LoopRef) -> Option<&'m m::EdgeLoop> {
    let what = match r {
        m::LoopRef::EdgeLoop(i) => return Some(cx.model.edge_loop_arena.get(i.0)),
        m::LoopRef::VertexLoop(_) => return None,
        m::LoopRef::PolyLoop(_) => "POLY_LOOP",
        m::LoopRef::Loop(_) => "LOOP",
        m::LoopRef::Complex(_) => "complex loop",
    };
    cx.warn(format!("FACE_BOUND: a {what} boundary is not read"));
    None
}

/// Resolve an `OrientedEdgeRef` to an `OrientedEdge`.
fn resolve_oriented_edge<'m>(cx: Ctx<'m>, r: &m::OrientedEdgeRef) -> Option<&'m m::OrientedEdge> {
    match r {
        m::OrientedEdgeRef::OrientedEdge(i) => Some(cx.model.oriented_edge_arena.get(i.0)),
        m::OrientedEdgeRef::Complex(_) => {
            cx.warn("oriented edge is a complex instance; not read".to_owned());
            None
        }
    }
}

about_by_key!(
    Bound,
    Curve,
    Edge,
    Face,
    Point,
    Shell,
    Solid,
    Surface,
    SurfaceModel,
    Vertex
);
