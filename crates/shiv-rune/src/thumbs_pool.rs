//! Background thumbnail/preview fetch pool and bounded Rune atlas LRU cache.

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use rune::{Pixels, Waker};
use rustc_hash::{FxHashMap, FxHashSet};
use shiv_app::runtime::{release_freed_memory, spawn_worker};
use shiv_app::thumbs::{Cache, PixelBuffer, RgbaImage, Shape, obscured_rgba_any};

/// Transient worker-side decode budget (decoded entries are dropped once handed to the UI).
pub(crate) const THUMB_BUDGET: usize = 4 * 1024 * 1024;
const THUMB_WORKERS: usize = 3;
/// Idle timeout before a background thumbnail worker retires and frees its stack/allocator arena.
const WORKER_IDLE_TIMEOUT: Duration = Duration::from_secs(20);
/// Pending requests; older off-screen items are dropped first.
const THUMB_QUEUE: usize = 96;
/// Completed decoded buffers waiting for UI drain; capped so fast scrolling cannot accumulate RAM.
const MAX_COMPLETED: usize = 64;
/// Maximum `rune::Pixels` handles kept for Browse & Installed rows.
pub(crate) const PIXEL_CACHE_CAP: usize = 128;

/// Decoded thumbnail handed back to the UI thread in one form (raw or obscured).
pub(crate) enum CompletedThumb {
    Raw(RgbaImage),
    Obscured(RgbaImage),
}

#[derive(Default)]
struct ThumbQueue {
    pending: VecDeque<String>,
    need_blur: FxHashSet<String>,
    in_flight: Vec<String>,
    completed: VecDeque<(String, CompletedThumb)>,
    closed: bool,
    active_workers: usize,
    waker_signaled: bool,
    waker: Option<Waker>,
}

impl ThumbQueue {
    fn push_completed(&mut self, item: (String, CompletedThumb)) {
        while self.completed.len() >= MAX_COMPLETED {
            self.completed.pop_front();
        }
        self.completed.push_back(item);
    }
}

/// Bounded LIFO image worker pool backed by `shiv_app::thumbs::Cache`.
pub(crate) struct ThumbPool {
    cache: Arc<Cache<RgbaImage>>,
    shared: Arc<(Mutex<ThumbQueue>, Condvar)>,
    workers: usize,
    queue_cap: usize,
    next_worker_id: AtomicUsize,
    name_prefix: &'static str,
}

impl ThumbPool {
    /// Pool shaped for Browse card thumbnails (`240x135`).
    pub(crate) fn new() -> Self {
        Self::with_shape(
            "shiv-rune-thumb",
            THUMB_BUDGET,
            THUMB_WORKERS,
            Shape::Fill(shiv_app::thumbs::DISPLAY_W, shiv_app::thumbs::DISPLAY_H),
        )
    }

    /// Pool with a caller-chosen decode shape and worker count (workers start on demand).
    pub(crate) fn with_shape(
        name_prefix: &'static str,
        budget: usize,
        workers: usize,
        shape: Shape,
    ) -> Self {
        Self::with_shape_and_queue(name_prefix, budget, workers, THUMB_QUEUE, shape)
    }

    /// Pool with a caller-chosen decode shape, worker count, and pending queue cap.
    pub(crate) fn with_shape_and_queue(
        name_prefix: &'static str,
        budget: usize,
        workers: usize,
        queue_cap: usize,
        shape: Shape,
    ) -> Self {
        Self {
            cache: Arc::new(Cache::fetching(budget, shape)),
            shared: Arc::new((Mutex::new(ThumbQueue::default()), Condvar::new())),
            workers: workers.max(1),
            queue_cap: queue_cap.max(1),
            next_worker_id: AtomicUsize::new(0),
            name_prefix,
        }
    }

    fn spawn_worker_thread(&self) {
        let worker_cache = Arc::clone(&self.cache);
        let worker_shared = Arc::clone(&self.shared);
        let idx = self.next_worker_id.fetch_add(1, Ordering::Relaxed);
        if !spawn_worker(
            &format!("{}-{idx}", self.name_prefix),
            move || thumb_worker(&worker_cache, &worker_shared),
            |_| {},
        ) {
            let mut q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
            q.active_workers = q.active_workers.saturating_sub(1);
        }
    }

    pub(crate) fn set_waker(&self, waker: Waker) {
        let mut q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        q.waker = Some(waker);
    }

    pub(crate) fn request(&self, url: &str) {
        self.request_with_blur(url, false);
    }

    pub(crate) fn request_with_blur(&self, url: &str, blur: bool) {
        if url.is_empty() || self.cache.has_failed(url) {
            return;
        }
        let need_spawn = {
            let mut q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
            if q.closed {
                return;
            }
            if q.in_flight.iter().any(|u| u == url) {
                return;
            }
            if blur {
                if !q.need_blur.contains(url) {
                    q.need_blur.insert(url.to_owned());
                }
            } else {
                q.need_blur.remove(url);
            }
            if let Some(pos) = q.pending.iter().position(|u| u == url) {
                if let Some(existing) = q.pending.remove(pos) {
                    q.pending.push_back(existing);
                }
            } else {
                if q.pending.len() >= self.queue_cap
                    && let Some(evicted) = q.pending.pop_front()
                {
                    q.need_blur.remove(&evicted);
                }
                q.pending.push_back(url.to_owned());
            }
            let spawn = q.active_workers < self.workers
                && (q.active_workers == 0
                    || q.pending.len() + q.in_flight.len() > q.active_workers);
            if spawn {
                q.active_workers += 1;
            }
            spawn
        };
        if need_spawn {
            self.spawn_worker_thread();
        }
        self.shared.1.notify_one();
    }

    pub(crate) fn has_completed(&self) -> bool {
        let q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        !q.completed.is_empty()
    }

    pub(crate) fn clear_waker_signal(&self) {
        let mut q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        q.waker_signaled = false;
    }

    pub(crate) fn drain_completed(&self) -> VecDeque<(String, CompletedThumb)> {
        let mut q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        q.waker_signaled = false;
        std::mem::take(&mut q.completed)
    }

    pub(crate) fn clear(&self) {
        self.cache.clear();
        let mut q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        q.waker_signaled = false;
        q.pending.clear();
        q.need_blur.clear();
        q.completed.clear();
    }
}

impl Drop for ThumbPool {
    fn drop(&mut self) {
        let mut q = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        q.closed = true;
        self.shared.1.notify_all();
    }
}

/// Worker body: drains pending thumbnail fetches until closed or idle timeout.
fn thumb_worker(cache: &Cache<RgbaImage>, shared: &(Mutex<ThumbQueue>, Condvar)) {
    loop {
        let (url, want_blur) = {
            let mut q = shared.0.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if q.closed {
                    q.active_workers = q.active_workers.saturating_sub(1);
                    return;
                }
                if let Some(url) = q.pending.pop_back() {
                    let blur = q.need_blur.remove(&url);
                    q.in_flight.push(url.clone());
                    break (url, blur);
                }
                let (next_q, wait_res) = shared
                    .1
                    .wait_timeout(q, WORKER_IDLE_TIMEOUT)
                    .unwrap_or_else(PoisonError::into_inner);
                q = next_q;
                if q.closed || (wait_res.timed_out() && q.pending.is_empty()) {
                    q.active_workers = q.active_workers.saturating_sub(1);
                    drop(q);
                    release_freed_memory();
                    return;
                }
            }
        };

        let decoded = cache.fetch_uncached(&url);
        let ready = if want_blur {
            decoded
                .and_then(|img| obscured_rgba_any(img.width(), img.height(), img.rgba()))
                .map(CompletedThumb::Obscured)
        } else {
            decoded.map(CompletedThumb::Raw)
        };
        let wake = {
            let mut q = shared.0.lock().unwrap_or_else(PoisonError::into_inner);
            q.in_flight.retain(|u| u != &url);
            if let Some(item) = ready {
                q.push_completed((url, item));
                if !q.waker_signaled
                    && let Some(waker) = q.waker.clone()
                {
                    q.waker_signaled = true;
                    Some(waker)
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(waker) = wake {
            waker();
        }
    }
}

/// UI-thread true-LRU of `rune::Pixels` handles so Rune's `ImageAtlas` reuses slots
/// across frames without re-uploading unchanged thumbnails.
static THUMB_PIXELS_GAUGE: procwatch::Gauge = procwatch::Gauge::heap("shiv.thumb_pixels");

fn rgba_byte_len(width: u32, height: u32) -> usize {
    (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4)
}

type ThumbPixelEntry = (Cell<u64>, Option<Pixels>, Option<Pixels>, usize, usize);

pub(crate) struct ThumbPixels {
    cap: usize,
    clock: Cell<u64>,
    entries: FxHashMap<String, ThumbPixelEntry>,
    tracked_bytes: usize,
}

impl ThumbPixels {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            clock: Cell::new(0),
            entries: FxHashMap::default(),
            tracked_bytes: 0,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn tick_clock(&self) -> u64 {
        let next = self.clock.get().wrapping_add(1);
        self.clock.set(next);
        next
    }

    fn touch(&self, used_at: &Cell<u64>) {
        used_at.set(self.tick_clock());
    }

    fn adjust_tracked(&mut self, old: usize, new: usize) {
        if new > old {
            let delta = new - old;
            self.tracked_bytes += delta;
            THUMB_PIXELS_GAUGE.add(delta);
        } else if old > new {
            let delta = old - new;
            self.tracked_bytes -= delta;
            THUMB_PIXELS_GAUGE.sub(delta);
        }
    }

    pub(crate) fn get(&self, url: &str) -> Option<&Pixels> {
        let (used_at, px, _, _, _) = self.entries.get(url)?;
        let res = px.as_ref()?;
        self.touch(used_at);
        Some(res)
    }

    /// Fail-closed thumbnail lookup: when `obscure` is true, never falls back to the raw image.
    pub(crate) fn get_display(&self, url: &str, obscure: bool) -> Option<&Pixels> {
        let (used_at, px, blurred, _, _) = self.entries.get(url)?;
        let result = if obscure {
            blurred.as_ref()
        } else {
            px.as_ref()
        }?;
        self.touch(used_at);
        Some(result)
    }

    pub(crate) fn ensure_obscured(&mut self, url: &str) {
        let added = {
            let Some((_, px, blurred, _, blur_bytes)) = self.entries.get_mut(url) else {
                return;
            };
            if blurred.is_some() {
                return;
            }
            let Some(Some(img)) = px
                .as_ref()
                .and_then(|p| p.with_rgba(obscured_rgba_any::<RgbaImage>))
            else {
                return;
            };
            let (bw, bh) = (img.width(), img.height());
            let bytes = rgba_byte_len(bw, bh);
            *blurred = Some(Pixels::from_shared(bw, bh, img.into_shared()));
            *blur_bytes = bytes;
            bytes
        };
        self.adjust_tracked(0, added);
    }

    pub(crate) fn ensure_obscured_matching<F>(&mut self, mut is_nsfw: F)
    where
        F: FnMut(&str) -> bool,
    {
        if self.entries.is_empty() {
            return;
        }
        let mut old_total = 0_usize;
        let mut new_total = 0_usize;
        let mut dropped = Vec::new();
        for (url, (_, px, blurred, px_bytes, blur_bytes)) in &mut self.entries {
            if !is_nsfw(url) {
                continue;
            }
            if blurred.is_none()
                && let Some(Some(img)) = px
                    .as_ref()
                    .and_then(|p| p.with_rgba(obscured_rgba_any::<RgbaImage>))
            {
                let (bw, bh) = (img.width(), img.height());
                let bytes = rgba_byte_len(bw, bh);
                *blurred = Some(Pixels::from_shared(bw, bh, img.into_shared()));
                *blur_bytes = bytes;
                new_total += bytes;
            }
            if blurred.is_some()
                && let Some(raw) = px.take()
            {
                old_total += *px_bytes;
                *px_bytes = 0;
                dropped.push(raw);
            }
        }
        self.adjust_tracked(old_total, new_total);
        if !dropped.is_empty() {
            crate::drop_off_ui(dropped);
        }
    }

    pub(crate) fn insert_rgba(&mut self, url: String, width: u32, height: u32, rgba: Vec<u8>) {
        self.insert_variant(
            url,
            width,
            height,
            Arc::from(rgba.into_boxed_slice()),
            false,
        );
    }

    pub(crate) fn insert_completed(&mut self, url: String, item: CompletedThumb) {
        match item {
            CompletedThumb::Raw(img) => {
                let (w, h) = (img.width(), img.height());
                self.insert_variant(url, w, h, img.into_shared(), false);
            }
            CompletedThumb::Obscured(img) => {
                let (w, h) = (img.width(), img.height());
                self.insert_variant(url, w, h, img.into_shared(), true);
            }
        }
    }

    fn insert_variant(
        &mut self,
        url: String,
        width: u32,
        height: u32,
        rgba: Arc<[u8]>,
        obscured: bool,
    ) {
        let stamp = self.tick_clock();
        let bytes = rgba_byte_len(width, height);
        if let Some((used_at, existing_raw, existing_blur, old_raw, old_blur)) =
            self.entries.get_mut(&url)
        {
            let prev_total = *old_raw + *old_blur;
            used_at.set(stamp);
            let dropped_other = if obscured {
                let prev = existing_raw.take();
                *old_raw = 0;
                if let Some(b) = existing_blur {
                    b.set_shared(width, height, rgba);
                } else {
                    *existing_blur = Some(Pixels::from_shared(width, height, rgba));
                }
                *old_blur = bytes;
                prev
            } else {
                let prev = existing_blur.take();
                *old_blur = 0;
                if let Some(r) = existing_raw {
                    r.set_shared(width, height, rgba);
                } else {
                    *existing_raw = Some(Pixels::from_shared(width, height, rgba));
                }
                *old_raw = bytes;
                prev
            };
            if let Some(other) = dropped_other {
                crate::drop_off_ui(other);
            }
            self.adjust_tracked(prev_total, bytes);
            return;
        }
        let px = Pixels::from_shared(width, height, rgba);
        let entry = if obscured {
            (Cell::new(stamp), None, Some(px), 0, bytes)
        } else {
            (Cell::new(stamp), Some(px), None, bytes, 0)
        };
        self.entries.insert(url, entry);
        self.adjust_tracked(0, bytes);
        if self.entries.len() > self.cap {
            let mut evicted = Vec::new();
            while self.entries.len() > self.cap {
                let Some(oldest) = self
                    .entries
                    .iter()
                    .min_by_key(|(_, (used_at, _, _, _, _))| used_at.get())
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                if let Some((_, raw, blur, evicted_px, evicted_blur)) = self.entries.remove(&oldest)
                {
                    self.adjust_tracked(evicted_px + evicted_blur, 0);
                    evicted.push((raw, blur));
                }
            }
            if !evicted.is_empty() {
                crate::drop_off_ui(evicted);
            }
        }
    }

    pub(crate) fn retain_recent(&mut self, keep: usize) {
        if self.entries.len() <= keep {
            return;
        }
        if keep == 0 {
            self.clear_and_trim();
            return;
        }
        let drop_count = self.entries.len() - keep;
        let mut order: Vec<(u64, String)> = self
            .entries
            .iter()
            .map(|(k, (used_at, _, _, _, _))| (used_at.get(), k.clone()))
            .collect();
        order.select_nth_unstable_by_key(drop_count, |&(stamp, _)| stamp);
        let mut dropped_bytes = 0_usize;
        let mut evicted = Vec::with_capacity(drop_count);
        for (_, key) in order.into_iter().take(drop_count) {
            if let Some((_, raw, blur, px_b, blur_b)) = self.entries.remove(&key) {
                dropped_bytes += px_b + blur_b;
                evicted.push((raw, blur));
            }
        }
        let floor = keep.max(32);
        if self.entries.capacity() > floor.saturating_mul(2) {
            self.entries.shrink_to(floor);
        }
        self.adjust_tracked(dropped_bytes, 0);
        if !evicted.is_empty() {
            crate::drop_off_ui(evicted);
        }
    }

    pub(crate) fn clear_and_trim(&mut self) {
        if !self.entries.is_empty() {
            let evicted: Vec<(Option<Pixels>, Option<Pixels>)> = self
                .entries
                .drain()
                .map(|(_, (_, raw, blur, _, _))| (raw, blur))
                .collect();
            self.entries.shrink_to(0);
            self.adjust_tracked(self.tracked_bytes, 0);
            crate::drop_off_ui(evicted);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

impl Drop for ThumbPixels {
    fn drop(&mut self) {
        self.adjust_tracked(self.tracked_bytes, 0);
    }
}
