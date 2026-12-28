//! Unified progressive image loader, multi-tier LRU memory cache, bounded disk
//! cache integration, SQLite ThumbHash T0 placeholders, and pluggable platform
//! AVIF decoding off the LIM UI thread.
//!
//! Workers never retain a `UiEngine` slot. When `poll()` signals a change, the
//! scene re-resolves visible image slots cleanly on the UI owner thread.

#![forbid(unsafe_code)]

use std::{
    collections::{HashMap, HashSet, VecDeque},
    fmt,
    io::Cursor,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, ensure};
use image::{DynamicImage, ImageDecoder, ImageFormat, codecs::webp::WebPDecoder};
use lim_image::{
    DecodeRequest, DecodedImageCache, ImageCacheKey, decode_thumbhash, encode_thumbhash,
};
use miaobb_native_core::infrastructure::{
    http::webpki_client_builder,
    image_cache::ImageDiskCache,
    image_variants::{
        CompositeImageResolver, ImageCapabilities, ImageFormatPref, ImageTier,
        canonical_image_hash, variant_cache_key,
    },
};
use resvg::{tiny_skia, usvg};
use skia_safe as sk;
use tokio::{
    runtime::Handle,
    sync::Semaphore,
    task::{Id, JoinSet},
};

use crate::{
    image_view::{ImageRole, ImageStage},
    model::Host,
};

const MIB: usize = 1024 * 1024;
const MAX_ENTRIES: usize = 512;
// Match the default NativeMediaGateway registry. A large offline list must
// not evict its first failures on every refresh and start them all over.
const MAX_FAILURES: usize = 4096;
const MAX_MAIN_FETCHES: usize = 6;
const MAX_LQIP_FETCHES: usize = 6;
const MAX_COVER_BYTES: usize = 8 * MIB;
const MAX_LQIP_BYTES: usize = 256 * 1024;
const MAX_QR_BYTES: usize = 512 * 1024;
const MAX_EDGE: u32 = 960;
const MAX_VIEWER_EDGE: u32 = 2048;
const MAX_PIXELS: u64 = 4096 * 2160;
const MAX_THUMBHASH_PRELOAD: usize = 2048;
const MAX_THUMBHASH_IMAGES: usize = 256;
const THUMBHASH_ENCODE_EDGE: u32 = 24;

/// Pluggable platform AVIF decoder (e.g. Android 12+ `ImageDecoder` via JNI,
/// or optional desktop decoder) keeping Rust workspace `#![forbid(unsafe_code)]`.
#[derive(Clone)]
pub struct AvifDecoder(Arc<dyn Fn(&[u8], u32) -> Result<sk::Image> + Send + Sync>);

impl AvifDecoder {
    pub fn new(f: impl Fn(&[u8], u32) -> Result<sk::Image> + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }

    pub fn decode(&self, bytes: &[u8], max_edge: u32) -> Result<sk::Image> {
        (self.0)(bytes, max_edge)
    }
}

impl fmt::Debug for AvifDecoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AvifDecoder(..)")
    }
}

/// Resolution result returned synchronously by [`Images::request_progressive`].
pub struct ResolvedImage {
    pub image: sk::Image,
    pub stage: ImageStage,
}

// NativeMediaGateway issues a fresh UUID per registration. Include the port
// and decode kind so neither a host restart nor a QR can alias a cover.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Source {
    port: u16,
    token: u128,
    qr: bool,
}

impl Source {
    fn parse(url: &str, qr: bool) -> Option<Self> {
        // The reply catalogue is intentionally kept out of the host's finite
        // media registry. Only panel entries can opt into this CDN path.
        if !qr && let Some(raw) = url.strip_prefix("emote:") {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let uri = reqwest::Url::parse(raw).ok()?;
            if uri.scheme() != "https"
                || !uri.username().is_empty()
                || uri.password().is_some()
                || uri.port().is_some()
                || !matches!(
                    uri.host_str()?,
                    "i0.hdslb.com"
                        | "i1.hdslb.com"
                        | "i2.hdslb.com"
                        | "i0.biliimg.com"
                        | "i1.biliimg.com"
                        | "i2.biliimg.com"
                )
                || !uri.path().starts_with("/bfs/")
            {
                return None;
            }
            let mut hash = DefaultHasher::new();
            raw.hash(&mut hash);
            return Some(Self {
                port: 0,
                token: hash.finish() as u128,
                qr,
            });
        }
        let base = url.split('?').next()?;
        let (port, token) = base
            .strip_prefix("http://127.0.0.1:")?
            .split_once("/media/")?;
        if port.len() > 5
            || !port.bytes().all(|b| b.is_ascii_digit())
            || token.len() != 32
            || !token
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return None;
        }
        let port = port.parse::<u16>().ok()?;
        let token = u128::from_str_radix(token, 16).ok()?;
        (port != 0).then_some(Self { port, token, qr })
    }
}

/// Stable cross-page/cross-restart identity of an image asset.
#[derive(Clone, PartialEq, Eq, Hash)]
enum AssetKey {
    Canonical { url_hash: String, qr: bool },
    Local(Source),
}

impl AssetKey {
    fn is_qr(&self) -> bool {
        match self {
            Self::Canonical { qr, .. } => *qr,
            Self::Local(s) => s.qr,
        }
    }

    fn url_hash(&self) -> Option<&str> {
        match self {
            Self::Canonical { url_hash, .. } => Some(url_hash),
            Self::Local(_) => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct VariantKey {
    asset: AssetKey,
    tier: ImageTier,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JobChannel {
    Main,
    Lqip,
}

struct ActiveJob {
    source: Source,
    variant: VariantKey,
    channel: JobChannel,
}

struct JobOutput {
    image: sk::Image,
    thumbhash: Option<(String, Vec<u8>)>,
}

const TIERS_DESC: [ImageTier; 5] = [
    ImageTier::Original,
    ImageTier::Large,
    ImageTier::Medium,
    ImageTier::Small,
    ImageTier::Lqip,
];

pub struct Images {
    // Shared raster handles retained across a single remount window.
    remount: HashMap<AssetKey, (ImageStage, sk::Image)>,
    runtime: Handle,
    wake: crate::wakeup::WakeupHub,
    client: reqwest::Client,
    decode: Arc<Semaphore>,
    resolver: Arc<CompositeImageResolver>,
    capabilities: ImageCapabilities,
    avif_decoder: Option<AvifDecoder>,
    host: Option<Host>,
    disk_cache: Option<Arc<ImageDiskCache>>,
    thumbhashes: HashMap<String, Vec<u8>>,
    thumb_images: HashMap<String, sk::Image>,
    thumb_order: VecDeque<String>,
    jobs: JoinSet<Result<JobOutput>>,
    active: HashMap<Id, ActiveJob>,
    active_main: usize,
    active_lqip: usize,
    deferred: bool,
    qr: Option<AssetKey>,
    failed: HashMap<VariantKey, u64>,
    failed_sources: HashSet<Source>,
    cache: DecodedImageCache,
    keys: HashMap<VariantKey, ImageCacheKey>,
    next_id: u64,
    #[cfg(any(test, feature = "fixtures"))]
    fixture_covers: VecDeque<sk::Image>,
}

fn build_image_client() -> Result<reqwest::Client> {
    Ok(webpki_client_builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(15))
        .build()?)
}

impl Images {
    pub fn new(runtime: Handle) -> Result<Self> {
        let client = build_image_client()?;
        let decode_permits = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(2, 3);
        Ok(Self {
            remount: HashMap::new(),
            runtime,
            wake: crate::wakeup::WakeupHub::new(),
            client,
            decode: Arc::new(Semaphore::new(decode_permits)),
            resolver: Arc::new(CompositeImageResolver::new()),
            capabilities: ImageCapabilities::default(),
            avif_decoder: None,
            host: None,
            disk_cache: None,
            thumbhashes: HashMap::new(),
            thumb_images: HashMap::new(),
            thumb_order: VecDeque::new(),
            jobs: JoinSet::new(),
            active: HashMap::new(),
            active_main: 0,
            active_lqip: 0,
            deferred: false,
            qr: None,
            failed: HashMap::new(),
            failed_sources: HashSet::new(),
            cache: DecodedImageCache::default(),
            keys: HashMap::new(),
            next_id: 0,
            #[cfg(any(test, feature = "fixtures"))]
            fixture_covers: Default::default(),
        })
    }

    /// Attaches the native host for canonical URL lookup, persistent disk cache,
    /// and preloaded SQLite ThumbHashes (T0 zero-network placeholders).
    pub fn attach_host(&mut self, host: Host) {
        let disk_cache = host.image_disk_cache();
        let preloaded = host.load_recent_thumbhashes(MAX_THUMBHASH_PRELOAD);
        self.disk_cache = Some(disk_cache);
        self.thumbhashes = preloaded;
        self.host = Some(host);
    }

    /// Registers or clears a platform-native AVIF decoder and updates negotiated
    /// format capabilities accordingly.
    pub fn set_avif_decoder(&mut self, decoder: Option<AvifDecoder>) {
        self.capabilities.avif = decoder.is_some();
        self.avif_decoder = decoder;
    }

    #[allow(dead_code)]
    #[must_use]
    pub fn capabilities(&self) -> ImageCapabilities {
        self.capabilities
    }

    /// Clears in-memory ThumbHash caches after `cache.clear`.
    pub fn clear_persistent_memory(&mut self) {
        self.thumbhashes.clear();
        self.thumb_images.clear();
        self.thumb_order.clear();
        self.failed.clear();
        self.failed_sources.clear();
    }

    /// Preload synthetic covers before timing a transition. The fixture feed
    /// shares one proxy URL, so rotate by request to exercise distinct uploads.
    /// A file yields 16 independent rasters. A directory selects the pool size.
    #[cfg(any(test, feature = "fixtures"))]
    pub fn set_fixture_cover(&mut self, path: &std::path::Path) -> anyhow::Result<()> {
        use std::{collections::BTreeSet, fs, io::Read, path::Path};

        const LIMIT: usize = 16;
        fn load(path: &Path) -> Result<sk::Image> {
            let mut bytes = Vec::new();
            fs::File::open(path)?
                .take(MAX_COVER_BYTES as u64 + 1)
                .read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= MAX_COVER_BYTES, "fixture cover too large");
            ensure!(
                matches!(
                    image::guess_format(&bytes)?,
                    ImageFormat::Jpeg | ImageFormat::Png
                ),
                "expected a JPEG or PNG fixture cover"
            );
            decode_cover(bytes, MAX_EDGE, None)
        }

        let mut covers = VecDeque::with_capacity(LIMIT);
        if path.is_dir() {
            // Keep the first 16 filenames in stable order without retaining the entire directory.
            let mut files = BTreeSet::new();
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                let file = entry.path();
                if entry.file_type()?.is_file()
                    && let Some(ext) = file.extension().and_then(|s| s.to_str())
                    && matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png")
                {
                    files.insert(file);
                    if files.len() > LIMIT {
                        files.pop_last();
                    }
                }
            }
            ensure!(!files.is_empty(), "no JPEG or PNG fixture covers");
            for file in files {
                covers.push_back(load(&file).with_context(|| file.display().to_string())?);
            }
        } else {
            ensure!(path.is_file(), "expected a fixture cover file or directory");
            let image = load(path)?;
            covers.push_back(image.clone());
            let pixels = image
                .peek_pixels()
                .context("fixture cover is not a raster")?;
            let bytes = pixels.bytes().context("missing fixture cover pixels")?;
            // Cloning the Image handle alone shares Skia's texture cache key.
            for _ in 1..LIMIT {
                covers.push_back(
                    sk::images::raster_from_data(
                        pixels.info(),
                        sk::Data::new_copy(bytes),
                        pixels.row_bytes(),
                    )
                    .context("could not copy fixture cover")?,
                );
            }
        }
        self.fixture_covers = covers;
        self.failed.retain(|variant, _| variant.asset.is_qr());
        self.failed_sources.retain(|source| source.qr);
        Ok(())
    }

    pub(crate) fn set_wakeup(&mut self, wake: crate::wakeup::WakeupHub) {
        self.wake = wake;
    }

    pub(crate) fn set_pressure(&mut self, pressure: lim_image::ImageCachePressure) -> usize {
        if self.cache.set_pressure(pressure) != 0 {
            self.keys.retain(|_, key| self.cache.peek(key).is_some());
        }
        if matches!(
            pressure,
            lim_image::ImageCachePressure::Background | lim_image::ImageCachePressure::Critical
        ) {
            self.thumb_images.clear();
            self.thumb_order.clear();
        }
        self.cache.max_bytes() / MIB
    }

    pub(crate) fn evict_gpu_backed(&mut self) -> usize {
        let evicted = self.cache.evict_gpu_backed();
        if evicted != 0 {
            self.keys.retain(|_, key| self.cache.peek(key).is_some());
        }
        self.remount.retain(|_, (_, img)| !img.is_texture_backed());
        evicted
    }

    pub fn retain_for_remount(
        &mut self,
        engine: &lim_ui_core::UiEngine,
        scene: &crate::scene::Scene,
    ) {
        // A bounds correction may immediately remount an unpainted window.
        // In that case the last painted window is still the correct source.
        if !self.remount.is_empty() {
            return;
        }
        for item in &scene.images {
            if item.role.policy().is_qr || !item.stage.has_visual() {
                continue;
            }
            if let Some(source) = Source::parse(item.url.trim(), false)
                && let Some(image) = item
                    .preview
                    .as_ref()
                    .and_then(|p| p.original())
                    .or_else(|| engine.get_slot(item.slot).ok()?.as_ref())
            {
                let (asset, _) = self.resolve_asset(item.url.trim(), source);
                let replace = self
                    .remount
                    .get(&asset)
                    .is_none_or(|(old_stage, _)| item.stage > *old_stage);
                if replace {
                    self.remount.insert(asset, (item.stage, image.clone()));
                }
            }
        }
    }

    pub fn finish_remount(&mut self) {
        self.remount.clear();
    }

    fn resolve_asset(&self, url: &str, source: Source) -> (AssetKey, Option<String>) {
        if source.qr {
            return (AssetKey::Local(source), None);
        }
        if let Some(raw) = url.strip_prefix("emote:") {
            return (
                AssetKey::Canonical {
                    url_hash: canonical_image_hash(raw),
                    qr: false,
                },
                Some(raw.to_owned()),
            );
        }
        if let Some(canonical) = self.host.as_ref().and_then(|h| h.canonical_media_url(url)) {
            return (
                AssetKey::Canonical {
                    url_hash: canonical_image_hash(&canonical),
                    qr: false,
                },
                Some(canonical),
            );
        }
        (AssetKey::Local(source), None)
    }

    fn lookup_cached_at_or_above(&mut self, asset: &AssetKey, min_tier: ImageTier) -> Option<sk::Image> {
        for tier in TIERS_DESC {
            if tier < min_tier {
                break;
            }
            let vkey = VariantKey {
                asset: asset.clone(),
                tier,
            };
            if let Some(cache_key) = self.keys.get(&vkey).copied()
                && let Some(image) = self.cache.get(&cache_key)
            {
                return Some(image);
            }
        }
        None
    }

    fn lookup_cached_below(&mut self, asset: &AssetKey, target_tier: ImageTier) -> Option<sk::Image> {
        for tier in TIERS_DESC {
            if tier >= target_tier {
                continue;
            }
            let vkey = VariantKey {
                asset: asset.clone(),
                tier,
            };
            if let Some(cache_key) = self.keys.get(&vkey).copied()
                && let Some(image) = self.cache.get(&cache_key)
            {
                return Some(image);
            }
        }
        None
    }

    fn get_or_decode_thumbhash(&mut self, url_hash: &str) -> Option<sk::Image> {
        if let Some(img) = self.thumb_images.get(url_hash) {
            return Some(img.clone());
        }
        let encoded = self.thumbhashes.get(url_hash)?;
        let img = decode_thumbhash(encoded).ok()?;
        while self.thumb_images.len() >= MAX_THUMBHASH_IMAGES {
            let Some(oldest) = self.thumb_order.pop_front() else {
                break;
            };
            self.thumb_images.remove(&oldest);
        }
        self.thumb_order.push_back(url_hash.to_owned());
        self.thumb_images.insert(url_hash.to_owned(), img.clone());
        Some(img)
    }

    /// Backwards-compatible single-stage request (used by tests & direct callers).
    #[allow(dead_code)]
    pub fn request(&mut self, url: &str, qr: bool) -> Option<sk::Image> {
        let role = if qr {
            ImageRole::Qr
        } else {
            ImageRole::Viewer
        };
        let resolved = self.request_progressive(url, role, ImageTier::Original, ImageStage::Empty)?;
        resolved.stage.is_full().then_some(resolved.image)
    }

    /// Role-scoped full-resolution request for non-UI consumers (e.g. Android
    /// MediaSession artwork & comment inline emote decoration).
    #[allow(dead_code)]
    pub fn request_for_role(
        &mut self,
        url: &str,
        role: ImageRole,
        target_tier: ImageTier,
    ) -> Option<sk::Image> {
        let resolved = self.request_progressive(url, role, target_tier, ImageStage::Empty)?;
        resolved.stage.is_full().then_some(resolved.image)
    }

    /// Unified progressive image resolution entrypoint.
    ///
    /// Returns the best currently-available image strictly higher than
    /// `current_stage`, while asynchronously scheduling the `target_tier`
    /// (and, when worthwhile, an independent ~1 KB `Lqip` preview).
    pub fn request_progressive(
        &mut self,
        url: &str,
        role: ImageRole,
        target_tier: ImageTier,
        current_stage: ImageStage,
    ) -> Option<ResolvedImage> {
        let url = url.trim();
        let policy = role.policy();
        let source = Source::parse(url, policy.is_qr)?;

        #[cfg(any(test, feature = "fixtures"))]
        if source.port != 0
            && !policy.is_qr
            && let Some(image) = self.fixture_covers.front().cloned()
        {
            self.fixture_covers.rotate_left(1);
            return Some(ResolvedImage {
                image,
                stage: ImageStage::Full,
            });
        }

        let (asset, canonical_url) = self.resolve_asset(url, source);

        if policy.is_qr && self.qr.as_ref() != Some(&asset) {
            if let Some(old_asset) = self.qr.take() {
                let old_vkey = VariantKey {
                    asset: old_asset,
                    tier: ImageTier::Original,
                };
                if let Some(key) = self.keys.remove(&old_vkey) {
                    self.cache.remove(&key);
                }
            }
            self.qr = Some(asset.clone());
        }

        // 1. Check in-memory cache for >= target_tier (instant Full hit).
        if let Some(image) = self.lookup_cached_at_or_above(&asset, target_tier) {
            return Some(ResolvedImage {
                image,
                stage: ImageStage::Full,
            });
        }

        // 2. Check single-remount retention (Full hit prevents flash on relayout/scroll).
        if let Some((retained_stage, image)) = self.remount.get(&asset)
            && retained_stage.is_full()
        {
            return Some(ResolvedImage {
                image: image.clone(),
                stage: ImageStage::Full,
            });
        }

        // Fixture URLs (doge.png, miao.png) are synthetic. Keep this
        // package offline and exercise the same raster and native span path.
        #[cfg(any(test, feature = "fixtures"))]
        if source.port == 0 && !self.fixture_covers.is_empty() {
            let mut surface = sk::surfaces::raster_n32_premul((88, 88))?;
            let canvas = surface.canvas();
            canvas.clear(sk::Color::TRANSPARENT);
            let mut paint = sk::Paint::default();
            let cat = url.ends_with("miao.png") || url.contains("07c5bb");
            paint
                .set_anti_alias(true)
                .set_color(sk::Color::from(if cat { 0xffff926a } else { 0xffffce43 }));
            canvas.draw_circle((44., 44.), 40., &paint);
            paint.set_color(sk::Color::from(0xff60341e));
            for x in [29., 59.] {
                canvas.draw_circle((x, 37.), 5., &paint);
            }
            paint
                .set_style(sk::PaintStyle::Stroke)
                .set_stroke_width(5.)
                .set_stroke_cap(sk::PaintCap::Round);
            if cat {
                canvas.draw_circle((44., 56.), 7., &paint);
            } else {
                canvas.draw_arc(
                    sk::Rect::from_xywh(26., 32., 36., 32.),
                    25.,
                    130.,
                    false,
                    &paint,
                );
            }
            let image = surface.image_snapshot();
            let vkey = VariantKey {
                asset,
                tier: target_tier,
            };
            self.insert(vkey, image.clone()).ok()?;
            return Some(ResolvedImage {
                image,
                stage: ImageStage::Full,
            });
        }

        // 3. Look for a cross-page lower-tier relay, remount preview, or T0 ThumbHash.
        let mut best_preview: Option<ResolvedImage> = None;
        if policy.progressive {
            if let Some(lower) = self.lookup_cached_below(&asset, target_tier) {
                best_preview = Some(ResolvedImage {
                    image: lower,
                    stage: ImageStage::Lqip,
                });
            } else if let Some((retained_stage, image)) = self.remount.get(&asset)
                && retained_stage.has_visual()
            {
                best_preview = Some(ResolvedImage {
                    image: image.clone(),
                    stage: *retained_stage,
                });
            } else if let Some(url_hash) = asset.url_hash().map(str::to_owned)
                && let Some(thumb) = self.get_or_decode_thumbhash(&url_hash)
            {
                best_preview = Some(ResolvedImage {
                    image: thumb,
                    stage: ImageStage::ThumbHash,
                });
            }
        }

        // 4. Schedule main target tier fetch.
        let main_key = VariantKey {
            asset: asset.clone(),
            tier: target_tier,
        };
        self.maybe_spawn_fetch(
            url,
            source,
            main_key,
            canonical_url.as_deref(),
            role,
            JobChannel::Main,
        );

        // 5. Schedule an independent ~1 KB LQIP fetch only when:
        //    - role opts into progressive loading,
        //    - we don't already have a ThumbHash or lower-tier preview,
        //    - target isn't already tiny (Small/Lqip),
        //    - and the upstream CDN actually supports a smaller variant (never double-fetch).
        let has_preview = best_preview.is_some() || current_stage >= ImageStage::ThumbHash;
        if policy.progressive
            && !has_preview
            && target_tier > ImageTier::Small
            && let Some(canon) = canonical_url.as_deref()
            && self.resolver.supports_variant(
                canon,
                ImageTier::Lqip,
                ImageFormatPref::Jpeg,
                false,
            )
        {
            let lqip_key = VariantKey {
                asset,
                tier: ImageTier::Lqip,
            };
            self.maybe_spawn_fetch(
                url,
                source,
                lqip_key,
                Some(canon),
                role,
                JobChannel::Lqip,
            );
        }

        best_preview.filter(|resolved| resolved.stage > current_stage)
    }

    fn maybe_spawn_fetch(
        &mut self,
        raw_url: &str,
        source: Source,
        variant: VariantKey,
        canonical_url: Option<&str>,
        role: ImageRole,
        channel: JobChannel,
    ) {
        if self.active.values().any(|job| job.variant == variant)
            || self.failed.contains_key(&variant)
        {
            return;
        }
        let policy = role.policy();
        let at_limit = match channel {
            JobChannel::Main => self.active_main >= MAX_MAIN_FETCHES + usize::from(policy.is_qr),
            JobChannel::Lqip => self.active_lqip >= MAX_LQIP_FETCHES,
        };
        if at_limit {
            self.deferred = true;
            return;
        }

        let tier = variant.tier;
        let preferred_fmt = self.capabilities.preferred_format(tier);
        let fallback_fmt = if preferred_fmt == ImageFormatPref::Avif {
            Some(if self.capabilities.webp {
                ImageFormatPref::Webp
            } else {
                ImageFormatPref::Jpeg
            })
        } else {
            None
        };
        let byte_limit = if policy.is_qr {
            MAX_QR_BYTES
        } else if channel == JobChannel::Lqip {
            MAX_LQIP_BYTES
        } else if source.port == 0 {
            MIB
        } else {
            MAX_COVER_BYTES
        };
        let max_edge = match tier {
            ImageTier::Original if role == ImageRole::Viewer => MAX_VIEWER_EDGE,
            ImageTier::Original => MAX_EDGE,
            other => other.max_edge_px().unwrap_or(MAX_EDGE),
        };
        let want_thumbhash = channel == JobChannel::Main
            && policy.progressive
            && !policy.is_qr
            && variant
                .asset
                .url_hash()
                .is_some_and(|h| !self.thumbhashes.contains_key(h));
        let url_hash = variant.asset.url_hash().map(str::to_owned);
        let disk_key = canonical_url.map(|c| variant_cache_key(c, tier, preferred_fmt));
        let disk_cache = self.disk_cache.clone();
        let decode = self.decode.clone();
        let wake = self.wake.clone();
        let avif_decoder = self.avif_decoder.clone();
        let client = self.client.clone();
        let resolver = self.resolver.clone();
        let is_qr = policy.is_qr;
        let preserve_animation = policy.preserve_animation;
        let fetch_url = raw_url.to_owned();
        let canonical_owned = canonical_url.map(str::to_owned);

        let job = self.jobs.spawn_on(
            async move {
                let res = async {
                    // 1. Try persistent on-disk cache before touching the network.
                    if !is_qr
                        && let Some(cache) = disk_cache.as_ref()
                        && let Some(key) = disk_key.as_deref()
                    {
                        let cache_read = cache.clone();
                        let key_read = key.to_owned();
                        if let Ok(Some(cached_bytes)) =
                            tokio::task::spawn_blocking(move || cache_read.get(&key_read)).await
                        {
                            let permit = decode.clone().acquire_owned().await?;
                            let dec_avif = avif_decoder.clone();
                            let url_hash_inner = url_hash.clone();
                            let decoded = tokio::task::spawn_blocking(move || {
                                let _permit = permit;
                                let image = decode_cover(cached_bytes, max_edge, dec_avif.as_ref())?;
                                let thumbhash = want_thumbhash
                                    .then(|| {
                                        url_hash_inner
                                            .and_then(|h| compute_thumbhash(&image).map(|th| (h, th)))
                                    })
                                    .flatten();
                                Ok::<_, anyhow::Error>(JobOutput { image, thumbhash })
                            })
                            .await?;
                            if let Ok(output) = decoded {
                                return Ok(output);
                            }
                        }
                    }

                    // 2. Network fetch with optional format fallback (e.g. if AVIF decode fails).
                    let formats: Vec<ImageFormatPref> = std::iter::once(preferred_fmt)
                        .chain(fallback_fmt)
                        .collect();
                    let mut last_err: Option<anyhow::Error> = None;

                    for (attempt, fmt) in formats.into_iter().enumerate() {
                        let bytes = match fetch_image_bytes(
                            &client,
                            &resolver,
                            &fetch_url,
                            canonical_owned.as_deref(),
                            tier,
                            fmt,
                            preserve_animation,
                            is_qr,
                            byte_limit,
                        )
                        .await
                        {
                            Ok(bytes) => bytes,
                            Err(err) => {
                                last_err = Some(err);
                                continue;
                            }
                        };

                        let bytes_for_disk = if !is_qr && disk_cache.is_some() {
                            Some((
                                canonical_owned
                                    .as_deref()
                                    .map(|c| variant_cache_key(c, tier, fmt)),
                                bytes.clone(),
                            ))
                        } else {
                            None
                        };

                        let permit = decode.clone().acquire_owned().await?;
                        let dec_avif = avif_decoder.clone();
                        let url_hash_inner = url_hash.clone();
                        let decoded = tokio::task::spawn_blocking(move || {
                            let _permit = permit;
                            let image = if is_qr {
                                decode_qr(&bytes)?
                            } else {
                                decode_cover(bytes, max_edge, dec_avif.as_ref())?
                            };
                            let thumbhash = want_thumbhash
                                .then(|| {
                                    url_hash_inner
                                        .and_then(|h| compute_thumbhash(&image).map(|th| (h, th)))
                                })
                                .flatten();
                            Ok::<_, anyhow::Error>(JobOutput { image, thumbhash })
                        })
                        .await?;

                        match decoded {
                            Ok(output) => {
                                if let (Some(cache), Some((Some(key), raw))) =
                                    (disk_cache.clone(), bytes_for_disk)
                                {
                                    tokio::task::spawn_blocking(move || {
                                        let _ = cache.put(&key, &raw);
                                    });
                                }
                                return Ok(output);
                            }
                            Err(err) => {
                                last_err = Some(err);
                                if attempt == 0 && fmt == ImageFormatPref::Avif {
                                    continue;
                                }
                                break;
                            }
                        }
                    }

                    Err(last_err.unwrap_or_else(|| anyhow!("image load failed")))
                }
                .await;
                wake.wake();
                res
            },
            &self.runtime,
        );

        match channel {
            JobChannel::Main => self.active_main += 1,
            JobChannel::Lqip => self.active_lqip += 1,
        }
        self.active.insert(
            job.id(),
            ActiveJob {
                source,
                variant,
                channel,
            },
        );
    }

    /// Never waits. A failed job can also free capacity for deferred requests.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Some(result) = self.jobs.try_join_next_with_id() {
            let (id, result) = match result {
                Ok(pair) => pair,
                Err(err) => (err.id(), Err(err.into())),
            };
            let job = self.active.remove(&id).expect("registered image job");
            match job.channel {
                JobChannel::Main => self.active_main = self.active_main.saturating_sub(1),
                JobChannel::Lqip => self.active_lqip = self.active_lqip.saturating_sub(1),
            }
            changed |= std::mem::take(&mut self.deferred);
            #[cfg(any(test, feature = "fixtures"))]
            if job.source.port != 0 && !job.source.qr && !self.fixture_covers.is_empty() {
                continue;
            }
            if job.variant.asset.is_qr() && self.qr.as_ref() != Some(&job.variant.asset) {
                continue;
            }
            match result {
                Ok(output) => {
                    // Never allow a late LQIP response to churn cache if a sharper tier
                    // already landed for the same asset.
                    if job.channel == JobChannel::Lqip
                        && self
                            .lookup_cached_at_or_above(&job.variant.asset, ImageTier::Small)
                            .is_some()
                    {
                        continue;
                    }
                    if let Some((url_hash, hash_bytes)) = output.thumbhash {
                        self.thumbhashes
                            .insert(url_hash.clone(), hash_bytes.clone());
                        if let Some(host) = self.host.clone() {
                            self.runtime.spawn_blocking(move || {
                                host.save_thumbhash(&url_hash, &hash_bytes);
                            });
                        }
                    }
                    match self.insert(job.variant, output.image) {
                        Ok(()) => changed = true,
                        Err(error) => {
                            self.record_failure(job.source, job.channel, None, error);
                        }
                    }
                }
                Err(error) => {
                    self.record_failure(job.source, job.channel, Some(job.variant), error);
                }
            }
        }
        changed
    }

    fn record_failure(
        &mut self,
        source: Source,
        channel: JobChannel,
        variant: Option<VariantKey>,
        error: anyhow::Error,
    ) {
        if let Some(vkey) = variant {
            if self.failed.len() == MAX_FAILURES
                && let Some((oldest, _)) = self
                    .failed
                    .iter()
                    .min_by_key(|(_, id)| **id)
                    .map(|(k, v)| (k.clone(), *v))
            {
                self.failed.remove(&oldest);
            }
            self.next_id += 1;
            self.failed.insert(vkey, self.next_id);
        }
        if channel == JobChannel::Main {
            self.failed_sources.insert(source);
            let kind = if source.qr { "login QR" } else { "cover" };
            eprintln!("LIM {kind} load failed: {error}");
        }
    }

    pub fn failed(&self, url: &str) -> bool {
        Source::parse(url.trim(), false).is_none_or(|key| self.failed_sources.contains(&key))
    }

    pub fn failure_stamp(&self) -> u64 {
        self.failed.values().copied().max().unwrap_or(0)
    }

    pub fn pending(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// The next request retries only images still needed by the renderer.
    pub fn retry_failed(&mut self) {
        self.failed.clear();
        self.failed_sources.clear();
    }

    /// Rebuilds the HTTP client, aborts stuck in-flight fetches from the old
    /// network, and clears cached failures so visible covers reload cleanly.
    pub fn on_network_changed(&mut self) {
        if let Ok(client) = build_image_client() {
            self.client = client;
        }
        self.jobs = JoinSet::new();
        self.active.clear();
        self.deferred = false;
        self.failed.clear();
        self.failed_sources.clear();
    }

    fn insert(&mut self, variant: VariantKey, image: sk::Image) -> Result<()> {
        // The plugin evicts by bytes. Bound the URL index and tiny rasters too.
        let key = if let Some(key) = self.keys.get(&variant) {
            *key
        } else {
            if self.keys.len() == MAX_ENTRIES {
                self.keys.retain(|_, key| self.cache.peek(key).is_some());
                if self.keys.len() == MAX_ENTRIES
                    && let Some(oldest) = self.cache.least_recent_key()
                {
                    self.cache.remove(&oldest);
                    self.keys.retain(|_, key| *key != oldest);
                }
            }
            self.next_id += 1;
            ImageCacheKey {
                source_id: self.next_id,
                revision: 0,
                target_size: None,
                subset: None,
                frame_index: 0,
                color_variant: 0,
            }
        };
        ensure!(
            self.cache.insert(key, image),
            "image exceeds LIM cache budget"
        );
        self.keys.insert(variant, key);
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
async fn fetch_image_bytes(
    client: &reqwest::Client,
    resolver: &CompositeImageResolver,
    raw_url: &str,
    canonical_url: Option<&str>,
    tier: ImageTier,
    fmt: ImageFormatPref,
    preserve_animation: bool,
    is_qr: bool,
    limit: usize,
) -> Result<Vec<u8>> {
    if let Some(cdn) = raw_url.strip_prefix("emote:") {
        let candidates = resolver.resolve(cdn, tier, fmt, preserve_animation);
        let mut last_err = None;
        for candidate in candidates {
            let request = client
                .get(&candidate)
                .header(reqwest::header::REFERER, "https://www.bilibili.com/");
            match fetch(request, limit).await {
                Ok(bytes) => return Ok(bytes),
                Err(err) => last_err = Some(err),
            }
        }
        return Err(last_err.unwrap_or_else(|| anyhow!("emote fetch failed")));
    }

    let request_url = if !is_qr
        && tier != ImageTier::Original
        && canonical_url.is_some_and(|c| resolver.supports_variant(c, tier, fmt, preserve_animation))
    {
        let sep = if raw_url.contains('?') { '&' } else { '?' };
        let anim = u8::from(preserve_animation);
        format!(
            "{raw_url}{sep}tier={}&fmt={}&anim={anim}",
            tier.as_str(),
            fmt.as_str()
        )
    } else {
        raw_url.to_owned()
    };

    fetch(client.get(request_url), limit).await
}

async fn fetch(request: reqwest::RequestBuilder, limit: usize) -> Result<Vec<u8>> {
    let mut response = request.send().await.map_err(reqwest::Error::without_url)?;
    ensure!(
        response.status().is_success(),
        "media gateway returned {}",
        response.status()
    );
    let length = response.content_length().unwrap_or(0);
    ensure!(length <= limit as u64, "image response too large");
    let mut bytes = Vec::with_capacity(length as usize);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(reqwest::Error::without_url)?
    {
        ensure!(
            chunk.len() <= limit - bytes.len(),
            "image response too large"
        );
        let needed = bytes.len() + chunk.len();
        if needed > bytes.capacity() {
            // Chunked responses can arrive in uneven blocks. Avoid doubling
            // an arbitrary capacity beyond the transfer budget.
            bytes.try_reserve_exact(needed.next_power_of_two().min(limit) - bytes.len())?;
        }
        bytes.extend_from_slice(&chunk);
    }
    ensure!(!bytes.is_empty(), "empty image response");
    Ok(bytes)
}

fn check_dimensions(width: u32, height: u32) -> Result<()> {
    ensure!(
        (1..=8192).contains(&width)
            && (1..=8192).contains(&height)
            && u64::from(width) * u64::from(height) <= MAX_PIXELS,
        "unsupported source dimensions {width}x{height}"
    );
    Ok(())
}

/// Detects ISO BMFF AVIF container magic (`ftyp` box with `avif` or `avis` brand).
pub(crate) fn is_avif_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let box_len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let end = box_len.min(bytes.len()).min(64);
    if end < 12 {
        return false;
    }
    if &bytes[8..12] == b"avif" || &bytes[8..12] == b"avis" {
        return true;
    }
    // Check compatible brands starting at offset 16 in 4-byte steps.
    if end >= 20 {
        for brand in bytes[16..end].chunks_exact(4) {
            if brand == b"avif" || brand == b"avis" {
                return true;
            }
        }
    }
    false
}

fn compute_thumbhash(image: &sk::Image) -> Option<Vec<u8>> {
    let (w, h) = (image.width(), image.height());
    if w <= 0 || h <= 0 {
        return None;
    }
    let edge = w.max(h) as f32;
    let scale = (THUMBHASH_ENCODE_EDGE as f32 / edge).min(1.0);
    let tw = ((w as f32 * scale).round() as i32).clamp(1, THUMBHASH_ENCODE_EDGE as i32);
    let th = ((h as f32 * scale).round() as i32).clamp(1, THUMBHASH_ENCODE_EDGE as i32);
    let premul_info = sk::ImageInfo::new(
        (tw, th),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        sk::ColorSpace::new_srgb(),
    );
    let mut surface = sk::surfaces::raster(&premul_info, None, None)?;
    surface.canvas().clear(sk::Color::TRANSPARENT);
    surface.canvas().draw_image_rect_with_sampling_options(
        image,
        None,
        sk::Rect::from_wh(tw as f32, th as f32),
        sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
        &sk::Paint::default(),
    );
    let snapshot = surface.image_snapshot();
    // `encode_thumbhash` expects unpremultiplied RGBA8888.
    let unpremul_info = sk::ImageInfo::new(
        (tw, th),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Unpremul,
        sk::ColorSpace::new_srgb(),
    );
    let row_bytes = tw as usize * 4;
    let mut rgba = vec![0u8; row_bytes * th as usize];
    if !snapshot.read_pixels(
        &unpremul_info,
        &mut rgba,
        row_bytes,
        (0, 0),
        sk::image::CachingHint::Disallow,
    ) {
        return None;
    }
    encode_thumbhash(tw as usize, th as usize, &rgba).ok()
}

fn decode_cover(
    bytes: Vec<u8>,
    max_edge: u32,
    avif_decoder: Option<&AvifDecoder>,
) -> Result<sk::Image> {
    if is_avif_bytes(&bytes) {
        let decoder = avif_decoder.context("AVIF decoder is unavailable on this platform")?;
        let image = decoder.decode(&bytes, max_edge)?;
        check_dimensions(image.width().max(0) as u32, image.height().max(0) as u32)?;
        return Ok(image);
    }

    // The gateway's fallback MIME type is image/jpeg, even for other formats.
    match image::guess_format(&bytes)? {
        ImageFormat::WebP => {
            // The shipped Skia binary has no WebP codec.
            let decoder = WebPDecoder::new(Cursor::new(bytes))?;
            let (width, height) = decoder.dimensions();
            check_dimensions(width, height)?;
            let mut image = DynamicImage::from_decoder(decoder)?;
            if width.max(height) > max_edge {
                image = image.thumbnail(max_edge, max_edge);
            }
            let rgba = image.into_rgba8();
            return Ok(lim_image::image_from_rgba8888(
                rgba.width(),
                rgba.height(),
                false,
                &rgba,
            )?);
        }
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Gif => {}
        _ => anyhow::bail!("unsupported cover format"),
    }

    let data = sk::Data::new_with_owner(bytes);
    let codec = sk::Codec::from_data(data.clone()).context("invalid cover header")?;
    let sk::ISize { width, height } = codec.dimensions();
    check_dimensions(width as u32, height as u32)?;
    let mut request = DecodeRequest::new(data);
    request.max_decode_memory = Some(40 * MIB);
    let edge = width.max(height);
    if edge > max_edge as i32 {
        let scale = max_edge as f32 / edge as f32;
        let native = codec.get_scaled_dimensions(scale);
        // Prefer JPEG's native scaling. LIM resamples formats such as PNG.
        request.target_size = Some(if native.width.max(native.height) <= max_edge as i32 {
            native
        } else {
            let scaled = |n| ((n as f32 * scale).round() as i32).max(1);
            sk::ISize::new(scaled(width), scaled(height))
        });
    }
    drop(codec);
    Ok(lim_image::decode(request)?.image)
}

fn decode_qr(bytes: &[u8]) -> Result<sk::Image> {
    // NativeHost's qrcode renderer emits plain XML with a background rect and
    // one path. Exclude embedded images, external references, DTDs and SVGZ.
    let xml = usvg::roxmltree::Document::parse_with_options(
        std::str::from_utf8(bytes)?,
        usvg::roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: 16,
        },
    )?;
    let root = xml.root_element();
    ensure!(
        root.has_tag_name("svg")
            && root
                .descendants()
                .skip(1)
                .filter(|n| n.is_element())
                .all(|n| matches!(n.tag_name().name(), "rect" | "path")),
        "unexpected login SVG"
    );
    let tree = usvg::Tree::from_xmltree(&xml, &usvg::Options::default())?;
    let size = tree.size().to_int_size();
    ensure!(
        size.width() == size.height()
            && size.width() <= MAX_EDGE
            && !tree.root().children().is_empty(),
        "invalid login SVG dimensions or content"
    );
    let mut pixmap =
        tiny_skia::Pixmap::new(size.width(), size.height()).context("QR allocation failed")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    Ok(lim_image::image_from_rgba8888(
        pixmap.width(),
        pixmap.height(),
        true,
        pixmap.data(),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
    use miaobb_native_host::{HostConfig, NativeHost};
    use sk::EncodedImageFormat::{JPEG, PNG};

    async fn drain(images: &mut Images) -> bool {
        tokio::time::timeout(Duration::from_secs(5), async {
            let mut changed = false;
            while images.pending() {
                changed |= images.poll();
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            changed
        })
        .await
        .expect("image jobs did not drain")
    }

    fn raster(width: u32, height: u32) -> sk::Image {
        let bytes = vec![255; (width * height * 4) as usize];
        lim_image::image_from_rgba8888(width, height, true, &bytes).unwrap()
    }

    fn vkey(token: u128) -> VariantKey {
        VariantKey {
            asset: AssetKey::Local(Source {
                port: 1,
                token,
                qr: false,
            }),
            tier: ImageTier::Original,
        }
    }

    #[tokio::test]
    async fn adaptive_budget_and_gateway_index_follow_pressure() -> Result<()> {
        use lim_image::ImageCachePressure::*;
        let mut images = Images::new(Handle::current())?;
        assert_eq!(images.cache.current_bytes(), 0);
        assert_eq!(images.set_pressure(Normal), 256);
        // Distinct keys account for 4 MiB each without allocating 512 MiB in CI.
        let tile = raster(1024, 1024);
        for token in 1..=129 {
            images.insert(vkey(token), tile.clone())?;
            let expected = match token {
                1..=64 => 256,
                65..=96 => 384,
                _ => 512,
            };
            assert_eq!(images.cache.max_bytes(), expected * MIB);
        }
        assert_eq!(images.cache.len(), 128);
        assert_eq!(images.set_pressure(Reduced), 128);
        assert_eq!(images.keys.len(), 32);
        assert_eq!(images.set_pressure(Background), 64);
        assert_eq!(images.keys.len(), 16);
        assert_eq!(images.set_pressure(Critical), 16);
        assert_eq!(images.keys.len(), 4);
        assert_eq!(images.set_pressure(Normal), 256);
        assert_eq!(images.cache.current_bytes(), 16 * MIB);
        assert!(images.keys.contains_key(&vkey(129)));
        Ok(())
    }

    #[tokio::test]
    async fn tiny_images_also_keep_recently_revisited_covers() -> Result<()> {
        let mut images = Images::new(Handle::current())?;
        let tile = raster(1, 1);
        for id in 1..=MAX_ENTRIES {
            images.insert(vkey(id as u128), tile.clone())?;
        }
        let first = images.keys[&vkey(1)];
        assert!(images.cache.get(&first).is_some());
        images.insert(vkey(1), tile.clone())?;
        images.insert(vkey(0), tile)?;
        assert_eq!(images.cache.len(), MAX_ENTRIES);
        assert!(images.keys.contains_key(&vkey(1)));
        assert!(!images.keys.contains_key(&vkey(2)));
        Ok(())
    }

    #[tokio::test]
    async fn remount_keeps_evicted_original_for_one_scan_only() -> Result<()> {
        let mut images = Images::new(Handle::current())?;
        let mut engine = lim_ui_core::UiEngine::new();
        let mut scene = crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0))?;
        let url = "http://127.0.0.1:12345/media/00000000000000000000000000000001";
        let source = Source::parse(url, false).unwrap();
        let asset = AssetKey::Local(source);
        let original = raster(1, 1);
        images.cache = DecodedImageCache::new(4)?;
        images.insert(
            VariantKey {
                asset: asset.clone(),
                tier: ImageTier::Original,
            },
            original.clone(),
        )?;
        let slot = engine.create_slot(Some(original.clone()));
        let alpha = engine.create_slot(1.0_f32);
        scene.images.push(crate::scene::ImageRef {
            node: scene.root,
            url: url.into(),
            role: ImageRole::Cover,
            slot,
            alpha,
            fade: Default::default(),
            preview: None,
            w: 1.,
            h: 1.,
            stage: ImageStage::Full,
            awaiting: false,
            card: None,
        });
        images.insert(
            VariantKey {
                asset: AssetKey::Local(Source { token: 2, ..source }),
                tier: ImageTier::Original,
            },
            raster(1, 1),
        )?;
        let evicted = images.keys[&VariantKey {
            asset: asset.clone(),
            tier: ImageTier::Original,
        }];
        assert!(images.cache.get(&evicted).is_none());
        images.retain_for_remount(&engine, &scene);
        scene.clear(&mut engine)?;
        images.retain_for_remount(&engine, &scene);
        assert_eq!(
            images.request(url, false).unwrap().unique_id(),
            original.unique_id()
        );
        assert!(images.jobs.is_empty());
        assert_eq!(images.remount.len(), 1);
        assert!(!images.remount.contains_key(&AssetKey::Local(Source {
            qr: true,
            ..source
        })));
        assert!(!images.remount.contains_key(&AssetKey::Local(Source {
            port: 12346,
            ..source
        })));
        images.finish_remount();
        assert!(images.remount.is_empty());
        scene.teardown(&mut engine)?;
        Ok(())
    }

    #[test]
    fn explicit_fixture_rotates_independent_rasters_for_the_shared_feed_url() -> Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let mut images = Images::new(runtime.handle().clone())?;
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("fixture-cover.jpg");
        let jpeg = raster(640, 360).encode(None, JPEG, 90).unwrap();
        std::fs::write(&file, jpeg.as_bytes())?;
        images.set_fixture_cover(&file)?;
        let url = "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef";
        let mut ids = Vec::new();
        for _ in 0..16 {
            let image = images.request(url, false).unwrap();
            assert_eq!(image.dimensions(), sk::ISize::new(640, 360));
            assert!(image.peek_pixels().is_some());
            assert!(!ids.contains(&image.unique_id()));
            ids.push(image.unique_id());
        }
        assert!(images.request("not a gateway URL", false).is_none());
        assert!(!images.pending());
        // This runtime is never driven, so a QR can queue but cannot fetch.
        assert!(images.request(url, true).is_none());
        assert!(images.pending());
        assert_eq!(images.request(url, false).unwrap().unique_id(), ids[0]);
        Ok(())
    }

    #[test]
    fn fixture_directory_is_sorted_capped_and_replaced_only_on_success() -> Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let mut images = Images::new(runtime.handle().clone())?;
        let dir = tempfile::tempdir()?;
        assert!(images.set_fixture_cover(dir.path()).is_err());
        for n in (1..=17).rev() {
            let png = raster(n, 1).encode(None, PNG, 100).unwrap();
            std::fs::write(dir.path().join(format!("{n:02}.PNG")), png.as_bytes())?;
        }
        images.set_fixture_cover(dir.path())?;
        let invalid = dir.path().join("00.jpg");
        std::fs::write(&invalid, b"invalid")?;
        assert!(images.set_fixture_cover(dir.path()).is_err());
        let url = "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef";
        for width in (1..=16).chain([1]) {
            assert_eq!(images.request(url, false).unwrap().width(), width);
        }
        assert!(!images.pending());
        Ok(())
    }

    #[test]
    fn gateway_covers_coalesce_and_ignore_misleading_mime_types() -> Result<()> {
        // Like the UI thread, create Images and request slots outside Tokio.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let gateway = Arc::new(runtime.block_on(NativeMediaGateway::bind_local())?);
        let server = runtime.spawn(gateway.clone().serve());
        let mut images = Images::new(runtime.handle().clone())?;
        let mut webp = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut webp).encode(
            &[255, 0, 0, 128],
            1,
            1,
            image::ExtendedColorType::Rgba8,
        )?;
        let mut urls = Vec::new();
        for bytes in [
            webp,
            raster(2, 1).encode(None, JPEG, 90).unwrap().to_vec(),
            raster(3, 1).encode(None, PNG, 100).unwrap().to_vec(),
        ] {
            let url = gateway.register_bytes(bytes, "image/jpeg")?;
            assert!(images.request(&url, false).is_none());
            assert!(images.request(&url, false).is_none());
            urls.push(url);
        }
        assert_eq!(images.jobs.len(), 3);
        assert!(runtime.block_on(drain(&mut images)));
        for (index, url) in urls.iter().enumerate() {
            let image = images.request(url, false).unwrap();
            assert_eq!(image.width(), index as i32 + 1);
            assert_eq!(
                image.unique_id(),
                images.request(url, false).unwrap().unique_id()
            );
        }
        let mut surface = sk::surfaces::raster_n32_premul((1, 1)).unwrap();
        let webp = images.request(&urls[0], false).unwrap();
        surface.canvas().draw_image(&webp, (0., 0.), None);
        assert_eq!(
            surface
                .image_snapshot()
                .peek_pixels()
                .unwrap()
                .get_color((0, 0)),
            sk::Color::from_argb(128, 255, 0, 0),
        );
        assert!(!images.pending());
        assert!(!images.poll());
        server.abort();
        Ok(())
    }

    #[tokio::test]
    async fn enforces_streaming_limit_without_content_length() -> Result<()> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let url = format!("http://{}/media/{:032x}", listener.local_addr()?, 1);
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await?;
            let mut request = [0; 1024];
            let _ = socket.read(&mut request).await?;
            socket.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n").await
        });
        let images = Images::new(Handle::current())?;
        let err = fetch(images.client.get(url), 4).await.unwrap_err();
        assert_eq!(err.to_string(), "image response too large");
        server.await??;
        Ok(())
    }

    #[tokio::test]
    async fn native_login_svg_renders_and_superseded_qr_is_discarded() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let host = NativeHost::new(HostConfig {
            platform: "desktop".into(),
            data_dir: dir.path().to_owned(),
            source_mode: Some("fixture".into()),
        })
        .await?;
        let mut images = Images::new(Handle::current())?;
        let mut urls = Vec::new();
        for _ in 0..2 {
            let login = host
                .dispatch("auth.startQrLogin", serde_json::json!({}))
                .await?;
            let url = login["qrResourceId"].as_str().unwrap().to_owned();
            assert!(images.request(&url, true).is_none());
            urls.push(url);
        }
        assert!(drain(&mut images).await);
        assert!(
            !images
                .keys
                .contains_key(&VariantKey {
                    asset: AssetKey::Local(Source::parse(&urls[0], true).unwrap()),
                    tier: ImageTier::Original,
                })
        );
        let qr = images.request(&urls[1], true).unwrap();
        assert_eq!(qr.width(), qr.height());
        assert!(qr.width() >= 320);
        let pixels = qr.peek_pixels().unwrap();
        assert_eq!(pixels.get_color((0, 0)), sk::Color::WHITE);
        assert!((0..qr.width()).any(|i| pixels.get_color((i, i)) == sk::Color::BLACK));
        assert!(images.request(&urls[1], false).is_none());
        assert!(!drain(&mut images).await);
        assert!(images.request(&urls[1], true).is_some());
        Ok(())
    }

    #[tokio::test]
    async fn failures_release_capacity_and_only_retry_on_request() -> Result<()> {
        let gateway = Arc::new(NativeMediaGateway::bind_local().await?);
        let server = tokio::spawn(gateway.clone().serve());
        let mut images = Images::new(Handle::current())?;
        let file = tempfile::NamedTempFile::new()?;
        let broken = gateway.register(file.path(), "image/jpeg")?;
        assert!(images.request(&broken, false).is_none());
        for _ in 1..MAX_MAIN_FETCHES {
            let url = gateway.register_bytes(vec![1], "image/jpeg")?;
            assert!(gateway.unregister(&url));
            assert!(images.request(&url, false).is_none());
        }
        let png = raster(4, 3).encode(None, PNG, 100).unwrap();
        let deferred = gateway.register_bytes(png.to_vec(), "image/png")?;
        assert!(images.request(&deferred, false).is_none());
        assert_eq!(images.jobs.len(), MAX_MAIN_FETCHES);
        assert!(drain(&mut images).await);
        assert!(images.request(&broken, false).is_none());
        assert!(!images.pending());
        std::fs::write(file.path(), png.as_bytes())?;
        images.retry_failed();
        assert!(images.request(&broken, false).is_none());
        assert!(images.request(&deferred, false).is_none());
        assert!(drain(&mut images).await);
        assert!(images.request(&broken, false).is_some());
        assert!(images.request(&deferred, false).is_some());
        assert!(fetch(images.client.get(deferred), 4).await.is_err());
        server.abort();
        Ok(())
    }

    #[test]
    fn only_catalogued_cdn_paths_are_additional_image_sources() {
        let raw = "https://i0.hdslb.com/bfs/emote/test.png";
        assert!(Source::parse(raw, false).is_none());
        let url = format!("emote:{raw}");
        assert!(Source::parse(&url, false).is_some());
        assert!(Source::parse(&url, true).is_none());
        for invalid in [
            "http://i0.hdslb.com/bfs/x",
            "https://i0.hdslb.com.evil.example/bfs/x",
            "https://x@i0.hdslb.com/bfs/x",
            "https://i0.hdslb.com:8080/bfs/x",
            "https://i0.hdslb.com/bfs/../private",
            "https://127.0.0.1/bfs/test",
        ] {
            assert!(Source::parse(&format!("emote:{invalid}"), false).is_none());
        }
    }

    #[test]
    fn rejects_non_gateway_urls_and_unbounded_inputs() {
        let token = "0123456789abcdef0123456789abcdef";
        for origin in [
            "https://example.org",
            "http://127.0.0.1:30@example.org",
            "http://127.0.0.1:0",
            "file://",
        ] {
            assert!(Source::parse(&format!("{origin}/media/{token}"), true).is_none());
        }
        assert!(Source::parse("http://127.0.0.1:3000/media/bad", false).is_none());
        assert!(check_dimensions(4000, 4000).is_err());
        assert!(decode_cover(b"<html>invalid</html>".to_vec(), MAX_EDGE, None).is_err());
        assert!(decode_qr(br#"<svg xmlns="http://www.w3.org/2000/svg" width="32768" height="32768"><rect width="1" height="1"/></svg>"#).is_err());
        assert!(
            decode_qr(
                br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="other.svg"/></svg>"#
            )
            .is_err()
        );
    }

    #[test]
    fn large_covers_are_scaled_proportionally() -> Result<()> {
        let original = raster(1920, 1080);
        for format in [JPEG, PNG] {
            let encoded = original.encode(None, format, 90).unwrap();
            let cover = decode_cover(encoded.to_vec(), MAX_EDGE, None)?;
            assert_eq!(cover.dimensions(), sk::ISize::new(960, 540));
        }
        Ok(())
    }

    #[test]
    fn avif_magic_and_pluggable_decoder_work() -> Result<()> {
        let mut fake_avif = Vec::new();
        fake_avif.extend_from_slice(&24u32.to_be_bytes());
        fake_avif.extend_from_slice(b"ftypavif");
        fake_avif.extend_from_slice(&0u32.to_be_bytes());
        fake_avif.extend_from_slice(b"mif1miaf");
        assert!(is_avif_bytes(&fake_avif));
        assert!(!is_avif_bytes(b"\xff\xd8\xff\xe0"));

        // Without a registered decoder, AVIF bytes error cleanly.
        assert!(decode_cover(fake_avif.clone(), MAX_EDGE, None).is_err());

        // With a registered platform decoder, AVIF decodes via the hook.
        let decoder = AvifDecoder::new(|bytes, max_edge| {
            assert!(is_avif_bytes(bytes));
            assert_eq!(max_edge, 672);
            Ok(raster(16, 9))
        });
        let decoded = decode_cover(fake_avif, 672, Some(&decoder))?;
        assert_eq!(decoded.dimensions(), sk::ISize::new(16, 9));
        Ok(())
    }

    #[test]
    fn progressive_lower_tier_relays_to_higher_tier_and_thumbhash_roundtrips() -> Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let mut images = Images::new(runtime.handle().clone())?;
        let url = "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef";
        let source = Source::parse(url, false).unwrap();
        let asset = AssetKey::Local(source);
        let medium = raster(64, 36);
        let medium_id = medium.unique_id();
        images.insert(
            VariantKey {
                asset: asset.clone(),
                tier: ImageTier::Medium,
            },
            medium.clone(),
        )?;

        // Viewer requesting Original gets the cached Medium frame immediately as an Lqip relay!
        let relayed = images
            .request_progressive(url, ImageRole::Viewer, ImageTier::Original, ImageStage::Empty)
            .expect("should relay cached medium tier");
        assert_eq!(relayed.stage, ImageStage::Lqip);
        assert_eq!(relayed.image.unique_id(), medium_id);

        // ThumbHash encoding + decoding produces a valid raster placeholder.
        let hash = compute_thumbhash(&medium).expect("thumbhash encoding");
        let placeholder = decode_thumbhash(&hash)?;
        assert!(placeholder.width() > 0 && placeholder.height() > 0);
        Ok(())
    }

    #[tokio::test]
    async fn cache_bounds_bytes_and_metadata_without_invalidating_slots() -> Result<()> {
        let mut images = Images::new(Handle::current())?;
        images.cache = DecodedImageCache::new(8)?;
        let pixel = raster(1, 1);
        for id in 0..=MAX_ENTRIES {
            images.insert(vkey(id as u128), pixel.clone())?;
        }
        assert_eq!(images.cache.current_bytes(), 8);
        assert!(images.keys.len() <= MAX_ENTRIES);
        assert!(!images.keys.contains_key(&vkey(0)));
        assert_eq!(
            pixel.peek_pixels().unwrap().get_color((0, 0)),
            sk::Color::WHITE
        );
        Ok(())
    }

    #[tokio::test]
    async fn network_change_aborts_inflight_jobs_and_clears_failed_without_panicking() -> Result<()> {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let _server = tokio::spawn(async move {
            // Accept and intentionally stall forever to simulate a dead Wi-Fi socket.
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        let url = format!("http://127.0.0.1:{port}/media/0123456789abcdef0123456789abcdef");
        let failed_url = format!("http://127.0.0.1:{port}/media/fedcba9876543210fedcba9876543210");
        let mut images = Images::new(Handle::current())?;
        let failed_source = Source::parse(&failed_url, false).unwrap();
        images.failed_sources.insert(failed_source);
        assert!(images.failed(&failed_url));

        assert!(images.request(&url, false).is_none());
        assert!(images.pending());

        images.on_network_changed();
        assert!(!images.pending());
        assert!(!images.failed(&failed_url));
        // Poll must remain panic-free after aborting in-flight jobs.
        assert!(!images.poll());
        Ok(())
    }

    #[tokio::test]
    async fn host_disk_cache_and_sqlite_thumbhash_survive_restart_and_clear() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let host = NativeHost::new(HostConfig {
            platform: "desktop".into(),
            data_dir: dir.path().to_owned(),
            source_mode: Some("fixture".into()),
        })
        .await?;
        let canonical = "https://cdn.example.org/covers/persistent-test.jpg";
        let url_hash = canonical_image_hash(canonical);
        let jpeg = raster(64, 36).encode(None, JPEG, 90).unwrap().to_vec();
        let disk_key = variant_cache_key(canonical, ImageTier::Medium, ImageFormatPref::Webp);
        host.image_disk_cache().put(&disk_key, &jpeg)?;
        let expected_th = compute_thumbhash(&raster(64, 36)).unwrap();
        host.save_thumbhash(&url_hash, &expected_th);

        // New Images instance attaching to the host preloads SQLite ThumbHash immediately
        // and serves T0 placeholders with zero network I/O.
        let mut images = Images::new(Handle::current())?;
        images.attach_host(host.clone());
        assert!(images.thumbhashes.contains_key(&url_hash));
        let t0 = images
            .get_or_decode_thumbhash(&url_hash)
            .expect("T0 thumbhash placeholder");
        assert!(t0.width() > 0 && t0.height() > 0);

        // `cache.clear` wipes both on-disk image cache and persisted SQLite ThumbHashes.
        let cleared = host.dispatch("cache.clear", serde_json::json!({})).await?;
        assert!(cleared["clearedBytes"].as_u64().unwrap_or(0) >= jpeg.len() as u64);
        assert!(host.image_disk_cache().get(&disk_key).is_none());
        assert!(host.load_recent_thumbhashes(16).is_empty());
        images.clear_persistent_memory();
        assert!(images.thumbhashes.is_empty());
        Ok(())
    }
}
