//! delay-core — the shared GPU ring-buffer registry + frame barrier, behind a C ABI.
//!
//! Single owner across the two plugin DLLs (delay-write, delay-tap). Each runtime-loads
//! this library from its own directory (see `pluglib`), so both plugins bind ONE loaded
//! `delay_core`, hence one `static REGISTRY` and one lock.

use gl::types::*;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use delay_dsp::Ring;

/// Exact C ABI version exported by `dc_abi_version`. `pluglib` requires an exact match
/// before binding symbols so mismatched plugin/core builds fail closed to passthrough.
pub const DC_ABI_VERSION: u32 = 2;

/// Ring-buffer depth (layers of the 2D texture array). Caps the maximum loop.
/// 120 layers = 2 s at 60 fps (~1.85 GiB/channel at 1080p RGBA16F).
const BUFFER_DEPTH: u32 = 120;

/// Number of shared channels.
const NUM_CHANNELS: usize = 2;

/// Per-channel VRAM ceiling (2 GiB). Keeps 1080p (1.85 GiB) at 100% native resolution
/// while automatically downscaling 1440p/4K/8K tapes proportionally so multi-channel sets
/// cannot exhaust GPU memory or trigger Windows TDR resets.
pub const MAX_CHANNEL_VRAM_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Bytes per RGBA16F texel (4 channels × 2 bytes).
const BYTES_PER_TEXEL: u128 = 8;

/// Frames to wait before retrying `alloc_buffer` at the same dimensions after a GL OOM.
const ALLOC_RETRY_BACKOFF_FRAMES: u32 = 120;

struct Buffer {
    texture_array: GLuint,
    loop_length: u32,
    width: u32,
    height: u32,
}

struct Channel {
    buffer: Option<Buffer>,
    refcount: u32,
    frame_index: u64,
    frame_id: u64,
    frame_active: bool,
    failed_dims: Option<(u32, u32)>,
    alloc_backoff: u32,
}

const EMPTY_CHANNEL: Channel = Channel {
    buffer: None,
    refcount: 0,
    frame_index: 0,
    frame_id: 0,
    frame_active: false,
    failed_dims: None,
    alloc_backoff: 0,
};

struct Registry {
    channels: [Channel; NUM_CHANNELS],
    /// Texture names queued for deletion by `dc_release` (which may run off the GL thread)
    /// and drained on the next GL-thread `dc_frame_tick` outside the registry mutex.
    pending_delete: Vec<GLuint>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    channels: [EMPTY_CHANNEL, EMPTY_CHANNEL],
    pending_delete: Vec::new(),
});

fn lock_registry() -> MutexGuard<'static, Registry> {
    REGISTRY
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Pure dimension-capping math enforcing both `max_tex_size` (`GL_MAX_TEXTURE_SIZE`) and
/// `max_vram_bytes` using checked `u128` arithmetic while preserving aspect ratio.
pub fn cap_tape_dimensions(
    req_w: u32,
    req_h: u32,
    depth: u32,
    max_tex_size: u32,
    max_vram_bytes: u64,
) -> (u32, u32) {
    if req_w == 0 || req_h == 0 || depth == 0 {
        return (0, 0);
    }

    let max_dim = max_tex_size.max(1);
    let mut w = req_w;
    let mut h = req_h;

    if w > max_dim || h > max_dim {
        let longest = w.max(h) as f64;
        let scale = (max_dim as f64) / longest;
        w = ((w as f64 * scale).floor() as u32).clamp(1, max_dim);
        h = ((h as f64 * scale).floor() as u32).clamp(1, max_dim);
    }

    let bytes_per_xy = (depth as u128).saturating_mul(BYTES_PER_TEXEL).max(1);
    let max_pixels = (max_vram_bytes as u128) / bytes_per_xy;
    if max_pixels == 0 {
        return (1, 1);
    }

    let cur_pixels = (w as u128).saturating_mul(h as u128);
    if cur_pixels > max_pixels {
        let scale = ((max_pixels as f64) / (cur_pixels as f64)).sqrt();
        w = ((w as f64 * scale).floor() as u32).clamp(1, max_dim);
        h = ((h as f64 * scale).floor() as u32).clamp(1, max_dim);

        while (w as u128).saturating_mul(h as u128) > max_pixels && (w > 1 || h > 1) {
            if w >= h && w > 1 {
                w -= 1;
            } else if h > 1 {
                h -= 1;
            }
        }
    }

    (w, h)
}

fn core_gl_symbols_loaded() -> bool {
    gl::GenTextures::is_loaded()
        && gl::DeleteTextures::is_loaded()
        && gl::TexImage3D::is_loaded()
        && gl::GenFramebuffers::is_loaded()
        && gl::CheckFramebufferStatus::is_loaded()
        && gl::FramebufferTextureLayer::is_loaded()
        && gl::GetIntegerv::is_loaded()
        && gl::GetError::is_loaded()
}

/// Minimum interval between GL symbol-load attempts after a failed load.
const GL_LOAD_RETRY_INTERVAL: Duration = Duration::from_secs(2);

/// Load this DLL's own GL function pointers on the GL thread and verify required entry points.
/// A failed load is retried at most every `GL_LOAD_RETRY_INTERVAL` rather than latched off, so
/// a first call without a usable context does not disable the core until the host restarts.
fn ensure_gl() -> bool {
    static LAST_ATTEMPT: Mutex<Option<Instant>> = Mutex::new(None);
    if core_gl_symbols_loaded() {
        return true;
    }
    let mut last = LAST_ATTEMPT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if core_gl_symbols_loaded() {
        return true;
    }
    let now = Instant::now();
    if last.is_some_and(|t| now.saturating_duration_since(t) < GL_LOAD_RETRY_INTERVAL) {
        return false;
    }
    *last = Some(now);
    gl_loader::init_gl();
    gl::load_with(|s| gl_loader::get_proc_address(s).cast());
    core_gl_symbols_loaded()
}

fn query_max_texture_size() -> u32 {
    let mut max_tex: GLint = 0;
    // SAFETY: Called only after `ensure_gl()` succeeds on the active GL render thread.
    unsafe {
        gl::GetIntegerv(gl::MAX_TEXTURE_SIZE, &mut max_tex);
    }
    if max_tex > 0 {
        max_tex as u32
    } else {
        4096
    }
}

fn drain_gl_errors() {
    for _ in 0..32 {
        // SAFETY: Called on the GL thread after `ensure_gl()`.
        if unsafe { gl::GetError() } == gl::NO_ERROR {
            break;
        }
    }
}

/// Exported ABI version handshake (`pluglib` checks exact equality before binding).
#[no_mangle]
pub extern "C" fn dc_abi_version() -> u32 {
    DC_ABI_VERSION
}

/// Maximum ring depth, so plugins can clamp their loop-length UI to the buffer.
#[no_mangle]
pub extern "C" fn dc_buffer_depth() -> u32 {
    BUFFER_DEPTH
}

/// Register an instance's use of a channel. Balanced by `dc_release`.
#[no_mangle]
pub extern "C" fn dc_acquire(channel: usize) {
    let _ = std::panic::catch_unwind(|| {
        if channel >= NUM_CHANNELS {
            return;
        }
        let mut reg = lock_registry();
        reg.channels[channel].refcount = reg.channels[channel].refcount.saturating_add(1);
    });
}

/// Unregister an instance. When the last user releases a channel, its texture array
/// is queued in `pending_delete` to be freed on the next GL-thread tick.
#[no_mangle]
pub extern "C" fn dc_release(channel: usize) {
    let _ = std::panic::catch_unwind(|| {
        if channel >= NUM_CHANNELS {
            return;
        }
        let mut reg = lock_registry();
        let old_tex = {
            let ch = &mut reg.channels[channel];
            ch.refcount = ch.refcount.saturating_sub(1);
            if ch.refcount == 0 {
                ch.frame_active = false;
                ch.frame_index = 0;
                ch.failed_dims = None;
                ch.alloc_backoff = 0;
                ch.buffer.take().map(|b| b.texture_array).unwrap_or(0)
            } else {
                0
            }
        };
        if old_tex != 0 {
            reg.pending_delete.push(old_tex);
        }
    });
}

/// Tick `channel` for the current host frame (spec v0.2). Always runs on the GL thread.
#[no_mangle]
pub extern "C" fn dc_frame_tick(
    channel: usize,
    loop_length: u32,
    width: u32,
    height: u32,
    frame_id: u64,
) -> u32 {
    std::panic::catch_unwind(|| {
        if channel >= NUM_CHANNELS {
            return 0;
        }

        let provides_buffer = width != 0 && height != 0;

        // Drain any deferred texture deletions queued from `dc_release` off-thread.
        let mut deferred_deletes: Vec<GLuint> = {
            let mut reg = lock_registry();
            std::mem::take(&mut reg.pending_delete)
        };

        let gl_ok = if provides_buffer || !deferred_deletes.is_empty() {
            ensure_gl()
        } else {
            false
        };

        if !deferred_deletes.is_empty() {
            if gl_ok {
                // SAFETY: `gl_ok` confirms GL symbols are loaded on the active GL render thread,
                // and `REGISTRY` mutex is NOT held here so driver callbacks cannot deadlock.
                unsafe {
                    gl::DeleteTextures(
                        deferred_deletes.len() as GLsizei,
                        deferred_deletes.as_ptr(),
                    );
                }
            } else {
                // Put back if GL could not be loaded yet so names aren't lost.
                let mut reg = lock_registry();
                reg.pending_delete.append(&mut deferred_deletes);
            }
        }

        let max_tex_size = if provides_buffer && gl_ok {
            query_max_texture_size()
        } else {
            4096
        };

        let first_of_frame = {
            let mut reg = lock_registry();
            let ch = &mut reg.channels[channel];

            if provides_buffer && gl_ok {
                let (capped_w, capped_h) = cap_tape_dimensions(
                    width,
                    height,
                    BUFFER_DEPTH,
                    max_tex_size,
                    MAX_CHANNEL_VRAM_BYTES,
                );
                let needs_alloc = match &ch.buffer {
                    Some(b) => b.width != capped_w || b.height != capped_h || b.texture_array == 0,
                    None => true,
                };

                if needs_alloc {
                    let backoff_active = if ch.failed_dims == Some((capped_w, capped_h))
                        && ch.alloc_backoff > 0
                    {
                        ch.alloc_backoff -= 1;
                        true
                    } else {
                        false
                    };

                    if !backoff_active {
                        // Free the old tape BEFORE allocating its replacement, so a resize never
                        // needs VRAM for both at once (up to 2x the per-channel cap).
                        if let Some(old) = ch.buffer.take() {
                            if old.texture_array != 0 {
                                // SAFETY: `gl_ok` holds on the active GL thread and `old.texture_array`
                                // is a live name owned solely by this registry entry.
                                unsafe {
                                    gl::DeleteTextures(1, &old.texture_array);
                                }
                            }
                        }
                        let tex = alloc_buffer(capped_w, capped_h);
                        if tex != 0 {
                            let vram_mb = ((capped_w as u64)
                                .saturating_mul(capped_h as u64)
                                .saturating_mul(8)
                                .saturating_mul(BUFFER_DEPTH as u64))
                                / (1024 * 1024);
                            tracing::info!(
                                channel,
                                req_width = width,
                                req_height = height,
                                width = capped_w,
                                height = capped_h,
                                depth = BUFFER_DEPTH,
                                vram_mb,
                                "channel buffer allocated"
                            );
                            ch.failed_dims = None;
                            ch.alloc_backoff = 0;
                            ch.buffer = Some(Buffer {
                                texture_array: tex,
                                loop_length: Ring::new(loop_length, BUFFER_DEPTH - 1).loop_length,
                                width: capped_w,
                                height: capped_h,
                            });
                        } else {
                            // Leave `ch.buffer = None` so retries occur after backoff.
                            ch.failed_dims = Some((capped_w, capped_h));
                            ch.alloc_backoff = ALLOC_RETRY_BACKOFF_FRAMES;
                        }
                    }
                } else if let Some(buf) = ch.buffer.as_mut() {
                    let new_len = Ring::new(loop_length, BUFFER_DEPTH - 1).loop_length;
                    if new_len != buf.loop_length && buf.texture_array != 0 {
                        // SAFETY: `gl_ok` is true and `buf.texture_array` is a valid non-zero array texture.
                        unsafe {
                            let _ = clear_texture_array(buf.texture_array);
                        }
                        buf.loop_length = new_len;
                        tracing::info!(
                            channel,
                            loop_length = new_len,
                            "loop length changed -> tape reseeded to black"
                        );
                    }
                }
            }

            let first = !ch.frame_active || ch.frame_id != frame_id;
            if first {
                ch.frame_index = ch.frame_index.wrapping_add(1);
                ch.frame_id = frame_id;
                ch.frame_active = true;
            }
            first
        };


        u32::from(first_of_frame)
    })
    .unwrap_or(0)
}

/// Texture-array name for the channel's ring buffer, or 0 if unallocated.
#[no_mangle]
pub extern "C" fn dc_tex(channel: usize) -> u32 {
    std::panic::catch_unwind(|| {
        if channel >= NUM_CHANNELS {
            return 0;
        }
        lock_registry().channels[channel]
            .buffer
            .as_ref()
            .map_or(0, |b| b.texture_array)
    })
    .unwrap_or(0)
}

/// Allocated width of `channel`'s ring-buffer texture array, or 0 if unallocated.
#[no_mangle]
pub extern "C" fn dc_tex_width(channel: usize) -> u32 {
    std::panic::catch_unwind(|| {
        if channel >= NUM_CHANNELS {
            return 0;
        }
        lock_registry().channels[channel]
            .buffer
            .as_ref()
            .map_or(0, |b| b.width)
    })
    .unwrap_or(0)
}

/// Allocated height of `channel`'s ring-buffer texture array, or 0 if unallocated.
#[no_mangle]
pub extern "C" fn dc_tex_height(channel: usize) -> u32 {
    std::panic::catch_unwind(|| {
        if channel >= NUM_CHANNELS {
            return 0;
        }
        lock_registry().channels[channel]
            .buffer
            .as_ref()
            .map_or(0, |b| b.height)
    })
    .unwrap_or(0)
}

/// The channel's monotonic frame counter (spec v0.2).
#[no_mangle]
pub extern "C" fn dc_frame_index(channel: usize) -> u64 {
    std::panic::catch_unwind(|| {
        if channel >= NUM_CHANNELS {
            return 0;
        }
        lock_registry().channels[channel].frame_index
    })
    .unwrap_or(0)
}

/// Ring size = `loop_length + 1` (number of live layers), or 0 if unallocated.
#[no_mangle]
pub extern "C" fn dc_buf_size(channel: usize) -> u32 {
    std::panic::catch_unwind(|| {
        if channel >= NUM_CHANNELS {
            return 0;
        }
        lock_registry().channels[channel]
            .buffer
            .as_ref()
            .map_or(0, |b| b.loop_length + 1)
    })
    .unwrap_or(0)
}

/// Allocate a cleared RGBA16F 2D texture array of `BUFFER_DEPTH` layers, or 0 on GL error.
fn alloc_buffer(width: u32, height: u32) -> GLuint {
    if width == 0 || height == 0 {
        return 0;
    }
    drain_gl_errors();

    // SAFETY: Invoked only on the active GL thread after `ensure_gl()` succeeds.
    unsafe {
        let mut prev_array_tex: GLint = 0;
        gl::GetIntegerv(gl::TEXTURE_BINDING_2D_ARRAY, &mut prev_array_tex);

        let mut tex: GLuint = 0;
        gl::GenTextures(1, &mut tex);
        if tex == 0 {
            return 0;
        }

        gl::BindTexture(gl::TEXTURE_2D_ARRAY, tex);
        gl::TexImage3D(
            gl::TEXTURE_2D_ARRAY,
            0,
            gl::RGBA16F as i32,
            width as i32,
            height as i32,
            BUFFER_DEPTH as i32,
            0,
            gl::RGBA,
            gl::HALF_FLOAT,
            std::ptr::null(),
        );
        let alloc_err = gl::GetError();
        if alloc_err != gl::NO_ERROR {
            gl::BindTexture(gl::TEXTURE_2D_ARRAY, prev_array_tex as GLuint);
            gl::DeleteTextures(1, &tex);
            tracing::error!(
                gl_error = alloc_err,
                width,
                height,
                depth = BUFFER_DEPTH,
                "TexImage3D failed for delay-core buffer"
            );
            return 0;
        }

        gl::TexParameteri(gl::TEXTURE_2D_ARRAY, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(gl::TEXTURE_2D_ARRAY, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
        gl::TexParameteri(
            gl::TEXTURE_2D_ARRAY,
            gl::TEXTURE_WRAP_S,
            gl::CLAMP_TO_EDGE as i32,
        );
        gl::TexParameteri(
            gl::TEXTURE_2D_ARRAY,
            gl::TEXTURE_WRAP_T,
            gl::CLAMP_TO_EDGE as i32,
        );
        gl::BindTexture(gl::TEXTURE_2D_ARRAY, prev_array_tex as GLuint);

        let cleared = clear_texture_array(tex);
        let clear_err = gl::GetError();
        if !cleared || clear_err != gl::NO_ERROR {
            tracing::error!(
                gl_error = clear_err,
                cleared,
                width,
                height,
                depth = BUFFER_DEPTH,
                "buffer clear/completeness failed for delay-core"
            );
            gl::DeleteTextures(1, &tex);
            return 0;
        }
        tex
    }
}

/// Clear every layer of the ring's 2D texture array to transparent black, GPU-side.
/// Saves and restores host `DRAW_FRAMEBUFFER`, `COLOR_CLEAR_VALUE`, `COLOR_WRITEMASK`,
/// and `SCISSOR_TEST`, and verifies `GL_FRAMEBUFFER_COMPLETE`.
///
/// # Safety
/// A current GL context must exist and `tex` must be a non-zero `GL_TEXTURE_2D_ARRAY`
/// with at least `BUFFER_DEPTH` layers.
unsafe fn clear_texture_array(tex: GLuint) -> bool {
    if tex == 0 {
        return false;
    }

    let mut prev_draw_fbo: GLint = 0;
    let mut prev_clear: [GLfloat; 4] = [0.0; 4];
    let mut prev_mask: [GLboolean; 4] = [gl::TRUE; 4];
    // SAFETY: Caller guarantees an active GL context with loaded GL pointers.
    unsafe {
        gl::GetIntegerv(gl::DRAW_FRAMEBUFFER_BINDING, &mut prev_draw_fbo);
        gl::GetFloatv(gl::COLOR_CLEAR_VALUE, prev_clear.as_mut_ptr());
        gl::GetBooleanv(gl::COLOR_WRITEMASK, prev_mask.as_mut_ptr());
        let scissor_was_on = gl::IsEnabled(gl::SCISSOR_TEST) == gl::TRUE;

        let mut fbo: GLuint = 0;
        gl::GenFramebuffers(1, &mut fbo);
        if fbo == 0 {
            return false;
        }

        gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, fbo);
        if scissor_was_on {
            gl::Disable(gl::SCISSOR_TEST);
        }
        gl::ColorMask(gl::TRUE, gl::TRUE, gl::TRUE, gl::TRUE);
        gl::ClearColor(0.0, 0.0, 0.0, 0.0);

        gl::FramebufferTextureLayer(
            gl::DRAW_FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            tex,
            0,
            0,
        );
        let status = gl::CheckFramebufferStatus(gl::DRAW_FRAMEBUFFER);
        let ok = if status == gl::FRAMEBUFFER_COMPLETE {
            gl::Clear(gl::COLOR_BUFFER_BIT);
            for layer in 1..BUFFER_DEPTH {
                gl::FramebufferTextureLayer(
                    gl::DRAW_FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    tex,
                    0,
                    layer as i32,
                );
                gl::Clear(gl::COLOR_BUFFER_BIT);
            }
            true
        } else {
            false
        };

        gl::FramebufferTextureLayer(gl::DRAW_FRAMEBUFFER, gl::COLOR_ATTACHMENT0, 0, 0, 0);
        gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, prev_draw_fbo as GLuint);
        gl::DeleteFramebuffers(1, &fbo);
        if scissor_was_on {
            gl::Enable(gl::SCISSOR_TEST);
        }
        gl::ColorMask(prev_mask[0], prev_mask[1], prev_mask[2], prev_mask[3]);
        gl::ClearColor(prev_clear[0], prev_clear[1], prev_clear[2], prev_clear[3]);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_and_depth_are_stable() {
        assert_eq!(dc_abi_version(), DC_ABI_VERSION);
        assert_eq!(dc_buffer_depth(), 120);
    }

    #[test]
    fn cap_tape_dimensions_preserves_1080p_and_caps_4k_and_8k() {
        // 1080p fits under 2 GiB at 120 layers (1.85 GiB) -> untouched.
        let (w1080, h1080) =
            cap_tape_dimensions(1920, 1080, BUFFER_DEPTH, 16384, MAX_CHANNEL_VRAM_BYTES);
        assert_eq!((w1080, h1080), (1920, 1080));

        // 4K (3840x2160) would be ~7.42 GiB -> scaled down under 2 GiB while keeping ~16:9.
        let (w4k, h4k) =
            cap_tape_dimensions(3840, 2160, BUFFER_DEPTH, 16384, MAX_CHANNEL_VRAM_BYTES);
        let bytes_4k = (w4k as u128) * (h4k as u128) * 8 * (BUFFER_DEPTH as u128);
        assert!(bytes_4k <= MAX_CHANNEL_VRAM_BYTES as u128);
        assert!(w4k < 3840 && h4k < 2160);
        let aspect = (w4k as f64) / (h4k as f64);
        assert!((aspect - (16.0 / 9.0)).abs() < 0.02);

        // GL_MAX_TEXTURE_SIZE limit is respected even when VRAM budget is huge.
        let (wm, hm) = cap_tape_dimensions(8192, 4096, 2, 2048, u64::MAX);
        assert_eq!((wm, hm), (2048, 1024));

        // Zero and extreme u32::MAX inputs never overflow or panic.
        assert_eq!(cap_tape_dimensions(0, 1080, BUFFER_DEPTH, 4096, MAX_CHANNEL_VRAM_BYTES), (0, 0));
        let (wmax, hmax) =
            cap_tape_dimensions(u32::MAX, u32::MAX, BUFFER_DEPTH, 16384, MAX_CHANNEL_VRAM_BYTES);
        let bytes_max = (wmax as u128) * (hmax as u128) * 8 * (BUFFER_DEPTH as u128);
        assert!(bytes_max <= MAX_CHANNEL_VRAM_BYTES as u128);
    }

    #[test]
    fn release_queues_texture_for_deferred_gl_delete_and_oob_is_safe() {
        // Out-of-bounds channel calls are safe no-ops.
        dc_acquire(99);
        dc_release(99);
        assert_eq!(dc_tex(99), 0);
        assert_eq!(dc_tex_width(99), 0);
        assert_eq!(dc_tex_height(99), 0);
        assert_eq!(dc_buf_size(99), 0);
        assert_eq!(dc_frame_index(99), 0);
        assert_eq!(dc_frame_tick(99, 10, 0, 0, 1), 0);

        // Simulate an allocated buffer on channel 1 and verify final dc_release queues deletion.
        dc_acquire(1);
        {
            let mut reg = lock_registry();
            reg.channels[1].buffer = Some(Buffer {
                texture_array: 4242,
                loop_length: 10,
                width: 64,
                height: 64,
            });
        }
        assert_eq!(dc_tex(1), 4242);
        assert_eq!(dc_tex_width(1), 64);
        assert_eq!(dc_tex_height(1), 64);
        dc_release(1);
        assert_eq!(dc_tex(1), 0);
        {
            let mut reg = lock_registry();
            assert!(reg.pending_delete.contains(&4242));
            reg.pending_delete.retain(|&id| id != 4242);
        }
    }

    #[test]
    fn poisoned_mutex_recovers_without_panicking() {
        let m = std::sync::Arc::new(Mutex::new(7u32));
        let m2 = std::sync::Arc::clone(&m);
        let _ = std::thread::spawn(move || {
            let _guard = m2.lock();
            panic!("intentional poison");
        })
        .join();
        assert!(m.is_poisoned());
        let recovered = m.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(*recovered, 7);
    }
}
