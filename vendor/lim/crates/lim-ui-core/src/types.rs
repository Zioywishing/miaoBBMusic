use bitflags::bitflags;
use skia_safe::{self as sk, RoundOut};
use slotmap::{Key, KeyData, new_key_type};

new_key_type! {
    /// Generational identifier for a node owned by a `UiEngine`.
    pub struct NodeId;
    /// Internal erased slotmap key backing typed `Slot<T>` handles.
    pub(crate) struct SlotId;
    /// Internal key for reactive bindings and their persistent resolved caches.
    pub(crate) struct BindingId;
}

/// Logical viewport / window identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewportId(pub u32);

pub(crate) type ChainIndex = u32;
pub(crate) type LayerIndex = u32;

impl NodeId {
    #[inline]
    pub fn to_taffy(self) -> taffy::NodeId {
        taffy::NodeId::from(self.data().as_ffi())
    }

    #[inline]
    pub fn from_taffy(id: taffy::NodeId) -> Self {
        Self::from(KeyData::from_ffi(u64::from(id)))
    }
}

bitflags! {
    /// Three coarse-grained invalidation channels on `UiEngine` / `ViewportState`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct EngineDirtyFlags: u8 {
        const LAYOUT      = 1 << 0;
        const RENDER_PLAN = 1 << 1;
        const PAINT       = 1 << 2;
    }

    /// Per-node structural/layout dirty flags.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct NodeDirtyFlags: u8 {
        const LAYOUT        = 1 << 0;
        const VISUAL_BOUNDS = 1 << 1;
    }
}

/// Optimization contract describing the local visual bounds of a draw op, transform, or layer.
///
/// Constraints attach ONLY to optimization eligibility:
/// - `Auto`: derive conservative bounds from the live Skia geometry/paint/filter.
/// - `Envelope(rect)`: caller promises all allowed dynamic states fit within `rect` (does NOT
///   impose an implicit clip; enables culling, clip downgrade, and localized damage).
/// - `Unbounded`: no finite local envelope is guaranteed; disables culling/clip-omission proofs
///   that require a finite bound without clipping or distorting rendering.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum BoundsPolicy {
    #[default]
    Auto,
    Envelope(sk::Rect),
    Unbounded,
}

/// Internal three-state spatial extent distinguishing `Empty`, `Finite`, and `Unbounded`.
/// Never uses an empty rect to represent an unknown or unbounded footprint.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Extent {
    #[default]
    Empty,
    Finite(sk::Rect),
    Unbounded,
}

impl Extent {
    #[inline]
    pub fn from_rect(r: sk::Rect) -> Self {
        if !r.is_finite() {
            return Self::Unbounded;
        }
        if r.is_empty() {
            Self::Empty
        } else {
            Self::Finite(r)
        }
    }

    /// Creates a finite extent even for zero-area (line/point) finite rects when stroked/hairlined.
    #[inline]
    pub fn from_rect_sorted_non_empty_after_outset(r: sk::Rect, dx: f32, dy: f32) -> Self {
        if !r.is_finite() || !dx.is_finite() || !dy.is_finite() {
            return Self::Unbounded;
        }
        let sorted = r.sorted();
        let expanded = sk::Rect::from_ltrb(
            sorted.left - dx.max(0.0),
            sorted.top - dy.max(0.0),
            sorted.right + dx.max(0.0),
            sorted.bottom + dy.max(0.0),
        );
        Self::from_rect(expanded)
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        matches!(self, Self::Empty)
    }

    #[inline]
    pub fn is_unbounded(self) -> bool {
        matches!(self, Self::Unbounded)
    }

    #[inline]
    pub fn as_finite(self) -> Option<sk::Rect> {
        match self {
            Self::Finite(r) => Some(r),
            _ => None,
        }
    }

    #[inline]
    pub fn union(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unbounded, _) | (_, Self::Unbounded) => Self::Unbounded,
            (Self::Empty, x) | (x, Self::Empty) => x,
            (Self::Finite(a), Self::Finite(b)) => Self::Finite(sk::Rect::from_ltrb(
                a.left.min(b.left),
                a.top.min(b.top),
                a.right.max(b.right),
                a.bottom.max(b.bottom),
            )),
        }
    }

    #[inline]
    pub fn intersect(self, other: Self) -> Self {
        match (self, other) {
            (Self::Empty, _) | (_, Self::Empty) => Self::Empty,
            (Self::Unbounded, x) | (x, Self::Unbounded) => x,
            (Self::Finite(mut a), Self::Finite(b)) => {
                if a.intersect(b) {
                    Self::from_rect(a)
                } else {
                    Self::Empty
                }
            }
        }
    }

    /// Closed-interval AABB intersection (`l <= r && t <= b`) preserving zero-width/height
    /// shared boundaries for conservative `GroupGuard` hit-test bounding boxes (prevents false
    /// skips when a mirrored child's local left boundary lies exactly on a parent clip edge).
    #[inline]
    pub fn intersect_closed(self, other: Self) -> Self {
        match (self, other) {
            (Self::Empty, _) | (_, Self::Empty) => Self::Empty,
            (Self::Unbounded, x) | (x, Self::Unbounded) => x,
            (Self::Finite(a), Self::Finite(b)) => {
                let l = a.left.max(b.left);
                let t = a.top.max(b.top);
                let r = a.right.min(b.right);
                let bt = a.bottom.min(b.bottom);
                if l <= r
                    && t <= bt
                    && l.is_finite()
                    && t.is_finite()
                    && r.is_finite()
                    && bt.is_finite()
                {
                    Self::Finite(sk::Rect::from_ltrb(l, t, r, bt))
                } else {
                    Self::Empty
                }
            }
        }
    }

    #[inline]
    pub fn intersects(self, other: Self) -> bool {
        match (self, other) {
            (Self::Empty, _) | (_, Self::Empty) => false,
            (Self::Unbounded, _) | (_, Self::Unbounded) => true,
            (Self::Finite(a), Self::Finite(b)) => sk::Rect::intersects2(a, b),
        }
    }

    #[inline]
    pub fn offset(self, dx: f32, dy: f32) -> Self {
        match self {
            Self::Finite(r) => {
                if !dx.is_finite() || !dy.is_finite() {
                    Self::Unbounded
                } else {
                    Self::from_rect(r.with_offset((dx, dy)))
                }
            }
            other => other,
        }
    }

    #[inline]
    pub fn outset(self, dx: f32, dy: f32) -> Self {
        match self {
            Self::Finite(r) => {
                if !dx.is_finite() || !dy.is_finite() {
                    Self::Unbounded
                } else {
                    Self::from_rect(r.with_outset((dx.max(0.0), dy.max(0.0))))
                }
            }
            other => other,
        }
    }

    /// Maps an extent through a native `skia_safe::Matrix`.
    /// For perspective matrices, returns `Extent::Unbounded` if any corner approaches or crosses
    /// the projective singularity (`w <= 1e-5`) instead of producing misleading coordinates.
    pub fn map_matrix(self, m: &sk::Matrix) -> Self {
        let Self::Finite(r) = self else {
            return self;
        };
        if m.is_identity() {
            return Self::Finite(r);
        }
        if m.has_perspective() {
            let corners = [
                sk::Point::new(r.left, r.top),
                sk::Point::new(r.right, r.top),
                sk::Point::new(r.right, r.bottom),
                sk::Point::new(r.left, r.bottom),
            ];
            for c in corners {
                let h = m.map_point_to_homogeneous(c);
                if !h.x.is_finite() || !h.y.is_finite() || !h.z.is_finite() || h.z <= 1e-5 {
                    return Self::Unbounded;
                }
            }
        }
        let (mapped, _) = m.map_rect(r);
        Self::from_rect(mapped)
    }
}

/// Checks whether finite `outer` fully encloses finite `inner` (empty `inner` is always contained).
#[inline]
pub fn rect_contains_rect(outer: sk::Rect, inner: sk::Rect) -> bool {
    if inner.is_empty() {
        return true;
    }
    if outer.is_empty() {
        return false;
    }
    inner.left >= outer.left
        && inner.top >= outer.top
        && inner.right <= outer.right
        && inner.bottom <= outer.bottom
}

/// Computes the maximal axis-aligned safe inner rectangle inside a native `skia_safe::RRect`
/// that touches none of its four (potentially elliptical) corner arcs.
pub fn rrect_safe_inner_rect(rrect: &sk::RRect) -> Option<sk::Rect> {
    use sk::rrect::Corner;
    let rect = *rrect.rect();
    let tl = rrect.radii(Corner::UpperLeft);
    let tr = rrect.radii(Corner::UpperRight);
    let br = rrect.radii(Corner::LowerRight);
    let bl = rrect.radii(Corner::LowerLeft);

    let max_left = tl.x.max(bl.x);
    let max_right = tr.x.max(br.x);
    let max_top = tl.y.max(tr.y);
    let max_bottom = bl.y.max(br.y);

    let inner = sk::Rect::from_ltrb(
        rect.left + max_left,
        rect.top + max_top,
        rect.right - max_right,
        rect.bottom - max_bottom,
    );
    if inner.is_empty() { None } else { Some(inner) }
}

/// Logical-coordinate damage reported by `PreparedFrame::logical_damage`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Damage {
    #[default]
    Empty,
    Rect(sk::Rect),
    Full,
}

impl Damage {
    pub(crate) fn from_extent(ext: Extent, viewport_rect: sk::Rect) -> Self {
        match ext.intersect(Extent::from_rect(viewport_rect)) {
            Extent::Empty => Self::Empty,
            Extent::Unbounded => Self::Full,
            Extent::Finite(r) => {
                if rect_contains_rect(r, viewport_rect) {
                    Self::Full
                } else {
                    Self::Rect(r)
                }
            }
        }
    }

    /// Converts logical viewport damage into conservative device-pixel `IRect` (outward-rounded).
    pub fn to_device_irect(self, viewport_size: sk::Size, dpr: f32) -> Option<sk::IRect> {
        let vp_device = sk::Rect::from_wh(viewport_size.width * dpr, viewport_size.height * dpr);
        let vp_i: sk::IRect = vp_device.round_out();
        match self {
            Self::Empty => None,
            Self::Full => Some(vp_i),
            Self::Rect(r) => {
                let scaled = sk::Rect::from_ltrb(
                    r.left * dpr,
                    r.top * dpr,
                    r.right * dpr,
                    r.bottom * dpr,
                );
                let out: sk::IRect = scaled.round_out();
                sk::IRect::intersect(&out, &vp_i)
            }
        }
    }
}

/// Device-pixel repaint region supplied by the host to `PreparedFrame::replay_frame`.
/// Hosts managing multi-buffered swapchains (`buffer_age`) union historical logical damages
/// into device pixels and pass the resulting region here.
#[derive(Debug, Clone, Copy)]
pub enum RepaintRegion<'a> {
    Full,
    Rect(sk::IRect),
    Rects(&'a [sk::IRect]),
}

/// Explicit background restoration contract for `PreparedFrame::replay_frame`.
/// The engine never silently clears a host-owned surface unless instructed via `Clear`.
pub enum Background<'a> {
    /// Engine clears each repainted device rect with `color` (`BlendMode::Src`) before replay.
    Clear(sk::Color4f),
    /// Host guarantees the repainted region already holds the clean background pixels.
    Restored,
    /// Host callback restores the background for each repainted device rect (already clipped).
    Restore(&'a dyn Fn(&sk::Canvas, sk::IRect)),
}

/// Parameters for a single `PreparedFrame::replay_frame` pass.
pub struct ReplayRequest<'a> {
    pub repaint: RepaintRegion<'a>,
    pub background: Background<'a>,
}

/// Spatial hit result returned by `SpatialSnapshot` queries (lightweight; path recovered on demand).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub node: NodeId,
    pub local_position: sk::Point,
}
