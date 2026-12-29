//! Source-agnostic image tier quantization, runtime format capability
//! negotiation, and pluggable CDN variant resolvers.
//!
//! UI widgets only express semantic intent (`ImageTier` + animation
//! preservation). Resolvers translate that intent into ordered candidate URLs
//! (always ending with the original URL as a lossless fallback), keeping
//! Bilibili-specific CDN suffixes completely isolated from UI and cache code.

use sha2::{Digest, Sha256};

/// Quantized display-size buckets preventing cache/CDN fragmentation across
/// fractional DPRs and responsive grid track widths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ImageTier {
    /// Tiny blurred progressive preview (~64 px wide, ~0.6–1.5 KB).
    Lqip,
    /// Compact avatars, list thumbnails, inline emotes (<= 240 px).
    Small,
    /// Standard feed/grid cards (<= 672 px; matches 2x-3x DPR card covers).
    Medium,
    /// Detail heroes and large wide-screen cards (<= 960 px).
    Large,
    /// Unmodified original asset (zoomable viewer, offline archival, fallback).
    Original,
}

impl ImageTier {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lqip => "lqip",
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::Original => "original",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "lqip" => Some(Self::Lqip),
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            "original" => Some(Self::Original),
            _ => None,
        }
    }

    /// Target width/edge ceiling in device pixels (`None` for original).
    #[must_use]
    pub const fn max_edge_px(self) -> Option<u32> {
        match self {
            Self::Lqip => Some(64),
            Self::Small => Some(240),
            Self::Medium => Some(672),
            Self::Large => Some(960),
            Self::Original => None,
        }
    }

    /// Quantizes a requested physical pixel extent into a stable cache tier.
    #[must_use]
    pub fn from_physical_edge(edge_px: f32) -> Self {
        if !edge_px.is_finite() || edge_px <= 0.0 {
            return Self::Medium;
        }
        if edge_px <= 240.0 {
            Self::Small
        } else if edge_px <= 672.0 {
            Self::Medium
        } else {
            Self::Large
        }
    }
}

/// Encoded image format preference negotiated between client decoders and CDNs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageFormatPref {
    Avif,
    Webp,
    Jpeg,
    Original,
}

impl ImageFormatPref {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Avif => "avif",
            Self::Webp => "webp",
            Self::Jpeg => "jpg",
            Self::Original => "orig",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "avif" => Some(Self::Avif),
            "webp" => Some(Self::Webp),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "orig" | "original" => Some(Self::Original),
            _ => None,
        }
    }
}

/// How to fetch the encoded bytes. The decode and cache size always comes
/// from the requested tier, even when the first request uses the source URL.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageSourcePolicy {
    #[default]
    Negotiated,
    OriginalFirst,
}

/// Runtime decoder capabilities declared by the active platform host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageCapabilities {
    pub avif: bool,
    pub webp: bool,
}

impl Default for ImageCapabilities {
    fn default() -> Self {
        Self {
            avif: false,
            webp: true,
        }
    }
}

impl ImageCapabilities {
    /// Primary format and at most one fallback after a fetch or decode error.
    /// A failed original may use a smaller alpha-capable variant, never JPEG.
    /// Preview requests always stay tiny, regardless of the main image policy.
    #[must_use]
    pub fn request_formats(
        self,
        tier: ImageTier,
        policy: ImageSourcePolicy,
    ) -> (ImageFormatPref, Option<ImageFormatPref>) {
        use ImageFormatPref::{Avif, Jpeg, Original, Webp};
        if policy == ImageSourcePolicy::OriginalFirst
            && !matches!(tier, ImageTier::Lqip | ImageTier::Original)
        {
            return (Original, self.webp.then_some(Webp));
        }
        let preferred = self.preferred_format(tier);
        let fallback = (preferred == Avif).then_some(if self.webp { Webp } else { Jpeg });
        (preferred, fallback)
    }

    /// Selects the highest-priority format supported by the host for `tier`.
    #[must_use]
    pub const fn preferred_format(self, tier: ImageTier) -> ImageFormatPref {
        match tier {
            // Tiny previews decode fastest via Skia's native libjpeg-turbo
            // and are already ~0.6-1.2 KB.
            ImageTier::Lqip => ImageFormatPref::Jpeg,
            ImageTier::Original => ImageFormatPref::Original,
            ImageTier::Small | ImageTier::Medium | ImageTier::Large => {
                if self.avif {
                    ImageFormatPref::Avif
                } else if self.webp {
                    ImageFormatPref::Webp
                } else {
                    ImageFormatPref::Jpeg
                }
            }
        }
    }
}

/// Computes a stable SHA-256 hex digest identifying an image's canonical URL.
#[must_use]
pub fn canonical_image_hash(canonical_url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"img-v1\0");
    hasher.update(canonical_url.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Computes a stable disk-cache key for a specific canonical URL + variant.
#[must_use]
pub fn variant_cache_key(
    canonical_url: &str,
    tier: ImageTier,
    fmt: ImageFormatPref,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"img-variant-v1\0");
    hasher.update(tier.as_str().as_bytes());
    hasher.update(b"\0");
    hasher.update(fmt.as_str().as_bytes());
    hasher.update(b"\0");
    hasher.update(canonical_url.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Pluggable CDN variant resolver.
pub trait ImageVariantResolver: Send + Sync {
    /// Returns `Some(candidates)` when this resolver recognizes `base_url`.
    /// Candidates are ordered from most preferred to safest fallback.
    fn try_resolve(
        &self,
        base_url: &str,
        tier: ImageTier,
        fmt: ImageFormatPref,
        preserve_animation: bool,
    ) -> Option<Vec<String>>;
}

/// Bilibili BFS CDN (`*.hdslb.com/bfs/*`, `*.biliimg.com/bfs/*`) resolver.
///
/// Uses aspect-ratio-preserving width constraints (`@<w>w.<ext>`) so portrait
/// posters, square avatars, and 16:9 covers all scale cleanly without cropping.
#[derive(Default)]
pub struct BilibiliBfsResolver;

impl BilibiliBfsResolver {
    fn is_supported_bfs_host(host: &str) -> bool {
        matches!(
            host,
            "i0.hdslb.com"
                | "i1.hdslb.com"
                | "i2.hdslb.com"
                | "s1.hdslb.com"
                | "i0.biliimg.com"
                | "i1.biliimg.com"
                | "i2.biliimg.com"
                | "archive.biliimg.com"
        )
    }

    fn supports_transform(url: &reqwest::Url, preserve_animation: bool) -> bool {
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return false;
        }
        let Some(host) = url.host_str() else {
            return false;
        };
        if !Self::is_supported_bfs_host(host) {
            return false;
        }
        let path = url.path();
        if !path.starts_with("/bfs/") || path.contains('@') {
            return false;
        }
        let lower = path.to_ascii_lowercase();
        if preserve_animation && (lower.ends_with(".gif") || lower.ends_with(".apng")) {
            return false;
        }
        lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".png")
            || lower.ends_with(".webp")
            || (!preserve_animation && lower.ends_with(".gif"))
    }
}

impl ImageVariantResolver for BilibiliBfsResolver {
    fn try_resolve(
        &self,
        base_url: &str,
        tier: ImageTier,
        fmt: ImageFormatPref,
        preserve_animation: bool,
    ) -> Option<Vec<String>> {
        let parsed = reqwest::Url::parse(base_url).ok()?;
        if !Self::supports_transform(&parsed, preserve_animation) {
            return None;
        }
        let Some(width) = tier.max_edge_px() else {
            return Some(vec![base_url.to_owned()]);
        };
        if fmt == ImageFormatPref::Original {
            return Some(vec![base_url.to_owned()]);
        }

        let mut out = Vec::with_capacity(4);
        let push_unique = |list: &mut Vec<String>, candidate: String| {
            if !list.contains(&candidate) {
                list.push(candidate);
            }
        };

        if tier == ImageTier::Lqip {
            push_unique(&mut out, format!("{base_url}@{width}w_40q.jpg"));
            push_unique(&mut out, format!("{base_url}@{width}w.jpg"));
            push_unique(&mut out, base_url.to_owned());
            return Some(out);
        }

        match fmt {
            ImageFormatPref::Avif => {
                push_unique(&mut out, format!("{base_url}@{width}w.avif"));
                push_unique(&mut out, format!("{base_url}@{width}w.webp"));
                push_unique(&mut out, format!("{base_url}@{width}w.jpg"));
            }
            ImageFormatPref::Webp => {
                push_unique(&mut out, format!("{base_url}@{width}w.webp"));
                push_unique(&mut out, format!("{base_url}@{width}w.jpg"));
            }
            ImageFormatPref::Jpeg => {
                push_unique(&mut out, format!("{base_url}@{width}w.jpg"));
            }
            ImageFormatPref::Original => {}
        }
        push_unique(&mut out, base_url.to_owned());
        Some(out)
    }
}

/// Composes multiple CDN resolvers in priority order, always falling back to
/// the unmodified `base_url` for unrecognized/third-party/plugin image hosts.
pub struct CompositeImageResolver {
    resolvers: Vec<Box<dyn ImageVariantResolver>>,
}

impl Default for CompositeImageResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl CompositeImageResolver {
    #[must_use]
    pub fn new() -> Self {
        Self {
            resolvers: vec![Box::new(BilibiliBfsResolver)],
        }
    }

    pub fn push_resolver(&mut self, resolver: Box<dyn ImageVariantResolver>) {
        self.resolvers.push(resolver);
    }

    /// Returns whether any registered resolver can synthesize a transformed
    /// variant for `base_url` (e.g., whether an HTTP LQIP request is worthwhile).
    #[must_use]
    pub fn supports_variant(
        &self,
        base_url: &str,
        tier: ImageTier,
        fmt: ImageFormatPref,
        preserve_animation: bool,
    ) -> bool {
        self.resolve(base_url, tier, fmt, preserve_animation)
            .first()
            .is_some_and(|first| first != base_url)
    }

    /// A fallback after an original has already failed must not revisit the
    /// original, or silently select a lossy fallback with no alpha channel.
    #[must_use]
    pub fn resolve_attempt(
        &self,
        base_url: &str,
        tier: ImageTier,
        fmt: ImageFormatPref,
        preserve_animation: bool,
        variant_only: bool,
    ) -> Vec<String> {
        let mut candidates = self.resolve(base_url, tier, fmt, preserve_animation);
        if variant_only {
            candidates.truncate(1);
            candidates.retain(|url| url != base_url);
        }
        candidates
    }

    /// Resolves ordered candidate URLs, always ending with `base_url`.
    #[must_use]
    pub fn resolve(
        &self,
        base_url: &str,
        tier: ImageTier,
        fmt: ImageFormatPref,
        preserve_animation: bool,
    ) -> Vec<String> {
        if tier == ImageTier::Original || fmt == ImageFormatPref::Original {
            return vec![base_url.to_owned()];
        }
        for resolver in &self.resolvers {
            if let Some(mut candidates) =
                resolver.try_resolve(base_url, tier, fmt, preserve_animation)
            {
                if !candidates.iter().any(|u| u == base_url) {
                    candidates.push(base_url.to_owned());
                }
                return candidates;
            }
        }
        vec![base_url.to_owned()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_first_is_independent_of_display_size_and_cdn_path() {
        use ImageFormatPref::{Avif, Jpeg, Original, Webp};
        use ImageSourcePolicy::{Negotiated, OriginalFirst};
        let caps = ImageCapabilities {
            avif: true,
            webp: true,
        };
        let resolver = CompositeImageResolver::new();
        let url = "https://i1.hdslb.com/bfs/archive/icon.png";
        for tier in [ImageTier::Small, ImageTier::Medium] {
            let (first, fallback) = caps.request_formats(tier, OriginalFirst);
            assert_eq!((first, fallback), (Original, Some(Webp)));
            assert_eq!(
                resolver.resolve_attempt(url, tier, first, false, false),
                [url]
            );
            let width = tier.max_edge_px().unwrap();
            assert_eq!(
                resolver.resolve_attempt(url, tier, fallback.unwrap(), false, true),
                [format!("{url}@{width}w.webp")]
            );
            assert_eq!(caps.request_formats(tier, Negotiated), (Avif, Some(Webp)));
        }
        assert_eq!(
            caps.request_formats(ImageTier::Original, OriginalFirst),
            (Original, None)
        );
        assert_eq!(
            caps.request_formats(ImageTier::Lqip, OriginalFirst),
            (Jpeg, None)
        );
        for url in [
            "https://i0.hdslb.com/bfs/emote/animated.gif",
            "https://i0.hdslb.com/bfs/emote/animated.apng",
            "https://i0.hdslb.com/bfs/emote/icon.png@80w.webp",
            "https://assets.example.org/icon.png",
        ] {
            assert!(
                resolver
                    .resolve_attempt(url, ImageTier::Small, Webp, true, true)
                    .is_empty()
            );
        }
    }

    #[test]
    fn bilibili_bfs_resolver_builds_ordered_fallback_chains() {
        let resolver = CompositeImageResolver::new();
        let cover = "https://i0.hdslb.com/bfs/archive/abc123.jpg";
        assert_eq!(
            resolver.resolve(cover, ImageTier::Medium, ImageFormatPref::Avif, false),
            vec![
                format!("{cover}@672w.avif"),
                format!("{cover}@672w.webp"),
                format!("{cover}@672w.jpg"),
                cover.to_owned(),
            ]
        );
        assert_eq!(
            resolver.resolve(cover, ImageTier::Medium, ImageFormatPref::Webp, false),
            vec![
                format!("{cover}@672w.webp"),
                format!("{cover}@672w.jpg"),
                cover.to_owned(),
            ]
        );
        assert_eq!(
            resolver.resolve(cover, ImageTier::Lqip, ImageFormatPref::Jpeg, false),
            vec![
                format!("{cover}@64w_40q.jpg"),
                format!("{cover}@64w.jpg"),
                cover.to_owned(),
            ]
        );
        assert_eq!(
            resolver.resolve(cover, ImageTier::Original, ImageFormatPref::Avif, false),
            vec![cover.to_owned()]
        );
    }

    #[test]
    fn resolver_preserves_existing_transforms_animations_and_third_party_urls() {
        let resolver = CompositeImageResolver::new();
        let pre_transformed = "https://i1.hdslb.com/bfs/archive/abc.jpg@480w.webp";
        assert!(!resolver.supports_variant(
            pre_transformed,
            ImageTier::Medium,
            ImageFormatPref::Avif,
            false
        ));

        let emote_gif = "https://i0.hdslb.com/bfs/emote/party.gif";
        assert!(!resolver.supports_variant(
            emote_gif,
            ImageTier::Small,
            ImageFormatPref::Webp,
            true
        ));
        assert!(resolver.supports_variant(
            emote_gif,
            ImageTier::Small,
            ImageFormatPref::Webp,
            false
        ));

        let plugin_url = "https://cdn.example.org/covers/album.jpg";
        assert_eq!(
            resolver.resolve(plugin_url, ImageTier::Medium, ImageFormatPref::Avif, false),
            vec![plugin_url.to_owned()]
        );
        assert!(!resolver.supports_variant(
            plugin_url,
            ImageTier::Lqip,
            ImageFormatPref::Jpeg,
            false
        ));
    }

    #[test]
    fn capabilities_and_tier_quantization_match_policy() {
        assert_eq!(ImageTier::from_physical_edge(120.0), ImageTier::Small);
        assert_eq!(ImageTier::from_physical_edge(240.0), ImageTier::Small);
        assert_eq!(ImageTier::from_physical_edge(450.0), ImageTier::Medium);
        assert_eq!(ImageTier::from_physical_edge(672.0), ImageTier::Medium);
        assert_eq!(ImageTier::from_physical_edge(900.0), ImageTier::Large);

        let android12 = ImageCapabilities {
            avif: true,
            webp: true,
        };
        assert_eq!(
            android12.preferred_format(ImageTier::Lqip),
            ImageFormatPref::Jpeg
        );
        assert_eq!(
            android12.preferred_format(ImageTier::Medium),
            ImageFormatPref::Avif
        );
        assert_eq!(
            android12.preferred_format(ImageTier::Original),
            ImageFormatPref::Original
        );

        let desktop = ImageCapabilities::default();
        assert_eq!(
            desktop.preferred_format(ImageTier::Medium),
            ImageFormatPref::Webp
        );
    }
}
