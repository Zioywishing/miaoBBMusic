//! Byte-bounded LRU cache for decoded `skia_safe::Image` instances with selective GPU eviction.

use std::collections::HashMap;

use skia_safe as sk;

use crate::{DecodedImage, ImageError};

/// Cache key identifying a specific decoded variant of an image source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageCacheKey {
    /// Caller-assigned stable content identifier.
    pub source_id: u64,
    /// Caller-assigned content revision.
    pub revision: u64,
    /// Optional decoded target dimensions `[width, height]`.
    pub target_size: Option<[u32; 2]>,
    /// Optional decoded subset `[left, top, right, bottom]`.
    pub subset: Option<[i32; 4]>,
    /// Zero-based frame index for animated images.
    pub frame_index: u32,
    /// Caller-defined color space / color pipeline variant tag.
    pub color_variant: u8,
}

struct Node {
    key: ImageCacheKey,
    image: sk::Image,
    original_size: sk::ISize,
    origin: sk::EncodedOrigin,
    bytes: usize,
    prev: Option<usize>,
    next: Option<usize>,
}

/// O(1) byte-bounded LRU cache for decoded `skia_safe::Image` values.
///
/// Evicting an entry releases only the cache's own reference; any `skia_safe::Image` currently
/// held by a `Slot<Option<sk::Image>>` or in-flight GPU frame remains alive via Skia refcounting.
pub struct DecodedImageCache {
    max_bytes: usize,
    current_bytes: usize,
    map: HashMap<ImageCacheKey, usize>,
    nodes: Vec<Option<Node>>,
    free: Vec<usize>,
    head: Option<usize>, // Most recently used
    tail: Option<usize>, // Least recently used
}

impl DecodedImageCache {
    /// Creates an empty cache with a strict `max_bytes` byte budget (`max_bytes > 0`).
    pub fn new(max_bytes: usize) -> Result<Self, ImageError> {
        if max_bytes == 0 {
            return Err(ImageError::InvalidCapacity("max_bytes must be > 0"));
        }
        Ok(Self {
            max_bytes,
            current_bytes: 0,
            map: HashMap::new(),
            nodes: Vec::new(),
            free: Vec::new(),
            head: None,
            tail: None,
        })
    }

    fn estimate_image_bytes(image: &sk::Image) -> usize {
        let info = image.image_info();
        let min_bytes = info.compute_min_byte_size();
        if min_bytes > 0 && min_bytes != usize::MAX {
            return min_bytes;
        }
        let w = usize::try_from(image.width().max(1)).unwrap_or(1);
        let h = usize::try_from(image.height().max(1)).unwrap_or(1);
        let bpp = info.bytes_per_pixel().max(4);
        w.saturating_mul(h).saturating_mul(bpp).max(1)
    }

    fn detach(&mut self, idx: usize) {
        let (prev, next) = {
            let node = self.nodes[idx].as_ref().expect("live LRU node");
            (node.prev, node.next)
        };
        if let Some(p) = prev {
            self.nodes[p].as_mut().expect("live prev node").next = next;
        } else {
            self.head = next;
        }
        if let Some(n) = next {
            self.nodes[n].as_mut().expect("live next node").prev = prev;
        } else {
            self.tail = prev;
        }
        let node = self.nodes[idx].as_mut().expect("live LRU node");
        node.prev = None;
        node.next = None;
    }

    fn push_front(&mut self, idx: usize) {
        let old_head = self.head;
        {
            let node = self.nodes[idx].as_mut().expect("live LRU node");
            node.prev = None;
            node.next = old_head;
        }
        if let Some(h) = old_head {
            self.nodes[h].as_mut().expect("live head node").prev = Some(idx);
        } else {
            self.tail = Some(idx);
        }
        self.head = Some(idx);
    }

    fn remove_index(&mut self, idx: usize) -> Node {
        self.detach(idx);
        let node = self.nodes[idx].take().expect("live LRU node");
        self.free.push(idx);
        self.current_bytes = self.current_bytes.saturating_sub(node.bytes);
        node
    }

    /// Inserts or replaces an image under `key`, evicting least-recently-used entries until the
    /// byte budget is satisfied.
    ///
    /// Returns `true` if the image was cached, or `false` if the single image alone exceeds
    /// [`Self::max_bytes`] (in which case all existing entries — including any prior entry at
    /// `key` — are preserved untouched).
    pub fn insert(&mut self, key: ImageCacheKey, image: sk::Image) -> bool {
        let original_size = image.dimensions();
        self.insert_decoded(
            key,
            DecodedImage {
                image,
                original_size,
                origin: sk::EncodedOrigin::TopLeft,
            },
        )
    }

    /// Inserts or replaces a full [`DecodedImage`] (preserving original encoded dimensions and
    /// EXIF orientation metadata across cache hits).
    pub fn insert_decoded(&mut self, key: ImageCacheKey, decoded: DecodedImage) -> bool {
        let bytes = Self::estimate_image_bytes(&decoded.image);
        if bytes > self.max_bytes {
            return false;
        }

        if let Some(existing_idx) = self.map.remove(&key) {
            self.remove_index(existing_idx);
        }

        while self.current_bytes.saturating_add(bytes) > self.max_bytes {
            let Some(lru_idx) = self.tail else {
                break;
            };
            let removed = self.remove_index(lru_idx);
            self.map.remove(&removed.key);
        }

        let node = Node {
            key,
            image: decoded.image,
            original_size: decoded.original_size,
            origin: decoded.origin,
            bytes,
            prev: None,
            next: None,
        };
        let idx = if let Some(slot) = self.free.pop() {
            self.nodes[slot] = Some(node);
            slot
        } else {
            let slot = self.nodes.len();
            self.nodes.push(Some(node));
            slot
        };
        self.push_front(idx);
        self.map.insert(key, idx);
        self.current_bytes += bytes;
        true
    }

    /// Looks up `key`, promoting it to most-recently-used if present.
    pub fn get(&mut self, key: &ImageCacheKey) -> Option<sk::Image> {
        self.get_decoded(key).map(|d| d.image)
    }

    /// Looks up `key` returning full [`DecodedImage`] metadata, promoting it to most-recently-used.
    pub fn get_decoded(&mut self, key: &ImageCacheKey) -> Option<DecodedImage> {
        let &idx = self.map.get(key)?;
        if self.head != Some(idx) {
            self.detach(idx);
            self.push_front(idx);
        }
        self.nodes[idx].as_ref().map(|n| DecodedImage {
            image: n.image.clone(),
            original_size: n.original_size,
            origin: n.origin,
        })
    }

    /// Looks up `key` without modifying LRU recency order.
    pub fn peek(&self, key: &ImageCacheKey) -> Option<&sk::Image> {
        let &idx = self.map.get(key)?;
        self.nodes[idx].as_ref().map(|n| &n.image)
    }

    /// Removes `key` from the cache, returning the evicted image if present.
    pub fn remove(&mut self, key: &ImageCacheKey) -> Option<sk::Image> {
        let idx = self.map.remove(key)?;
        Some(self.remove_index(idx).image)
    }

    /// Drops all cached images and resets `current_bytes` to zero.
    pub fn clear(&mut self) {
        self.map.clear();
        self.nodes.clear();
        self.free.clear();
        self.head = None;
        self.tail = None;
        self.current_bytes = 0;
    }

    /// Number of images currently cached.
    #[inline]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Returns `true` when no images are cached.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Total estimated byte footprint of all cached images.
    #[inline]
    pub fn current_bytes(&self) -> usize {
        self.current_bytes
    }

    /// Configured maximum byte budget.
    #[inline]
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Updates the maximum byte budget, immediately evicting least-recently-used entries until
    /// `current_bytes <= max_bytes`. Returns the number of evicted entries.
    pub fn set_max_bytes(&mut self, max_bytes: usize) -> Result<usize, ImageError> {
        if max_bytes == 0 {
            return Err(ImageError::InvalidCapacity("max_bytes must be > 0"));
        }
        self.max_bytes = max_bytes;
        let mut evicted = 0;
        while self.current_bytes > self.max_bytes {
            let Some(lru_idx) = self.tail else {
                break;
            };
            let removed = self.remove_index(lru_idx);
            self.map.remove(&removed.key);
            evicted += 1;
        }
        Ok(evicted)
    }

    /// Evicts ONLY GPU texture-backed images (`image.is_texture_backed() == true`), preserving all
    /// CPU raster images across `UiEngine::on_gpu_context_lost()`.
    ///
    /// Returns the number of evicted GPU-backed entries.
    pub fn evict_gpu_backed(&mut self) -> usize {
        let gpu_keys: Vec<ImageCacheKey> = self
            .map
            .iter()
            .filter_map(|(&key, &idx)| {
                let node = self.nodes[idx].as_ref()?;
                node.image.is_texture_backed().then_some(key)
            })
            .collect();
        let evicted = gpu_keys.len();
        for key in gpu_keys {
            let _ = self.remove(&key);
        }
        evicted
    }
}
