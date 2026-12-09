//! varispeed-core — the shared GPU ring buffers + write-cursor barriers for the
//! Varispeed atom, behind a C ABI. **Two channels** (VS-CHANNELS), **full-ring**
//! topology, **full-res RGBA16F** storage (VS-STORAGE) with per-channel VRAM capping.

use gl::types::*;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Exact C ABI version exported by `vc_abi_version`. `pluglib` requires an exact match
/// before binding symbols so mismatched plugin/core builds fail closed to passthrough.
pub const VC_ABI_VERSION: u32 = 2;

/// Ring depth (layers of the 2D texture array), `MAX_LOOP_FRAMES + 1` (VS-CAPACITY).
/// 61 layers = 60-frame (1.0 s @60 fps) max loop plus stitch slot (~965 MiB/channel at 1080p).
const BUFFER_DEPTH: u32 = 61;

/// Independent tapes.
const NUM_CHANNELS: usize = 2;

/// Per-channel VRAM ceiling (1.5 GiB). Keeps 1080p (965 MiB) at 100% native resolution
/// while automatically downscaling 4K/8K tapes proportionally so multi-channel sets
/// cannot exhaust GPU memory.
pub const MAX_CHANNEL_VRAM_BYTES: u64 = 1536 * 1024 * 1024;

/// Bytes per RGBA16F texel (4 channels × 2 bytes).
const BYTES_PER_TEXEL: u128 = 8;

/// Frames to wait before retrying `alloc_buffer` at the same dimensions after a GL OOM.
const ALLOC_RETRY_BACKOFF_FRAMES: u32 = 120;

struct Buffer {
    texture_array: GLuint,
    width: u32,
    height: u32,
}

struct Tape {
    buffer: Option<Buffer>,
    refcount: u32,
    record_index: u64,
    frame_id: u64,
    frame_active: bool,
    loop_slot: i64,
    loop_slot_frame: u64,
    loop_len: u32,
    loop_owner: u64,
    failed_dims: Option<(u32, u32)>,
    alloc_backoff: u32,
}

const EMPTY_TAPE: Tape = Tape {
    buffer: None,
    refcount: 0,
    record_index: 0,
    frame_id: 0,
    frame_active: false,
    loop_slot: -1,
    loop_slot_frame: 0,
    loop_len: 0,
    loop_owner: 0,
    failed_dims: None,
    alloc_backoff: 0,
};

struct Registry {
    tapes: [Tape; NUM_CHANNELS],
    /// Texture names queued for deletion by `vc_release` (which may run off the GL thread)
    /// and drained on the next GL-thread tick outside the registry mutex.
    pending_delete: Vec<GLuint>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    tapes: [EMPTY_TAPE, EMPTY_TAPE],
    pending_delete: Vec::new(),
});

fn lock_registry() -> MutexGuard<'static, Registry> {
    REGISTRY
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn chan(channel: u32) -> Option<usize> {
    let i = channel as usize;
    (i < NUM_CHANNELS).then_some(i)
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

fn drain_pending_deletes() {
    let mut pending = {
        let mut reg = lock_registry();
        std::mem::take(&mut reg.pending_delete)
    };
    if pending.is_empty() {
        return;
    }
    if ensure_gl() {
        // SAFETY: GL pointers are loaded on the active GL thread; `REGISTRY` mutex is NOT held.
        unsafe {
            gl::DeleteTextures(pending.len() as GLsizei, pending.as_ptr());
        }
    } else {
        let mut reg = lock_registry();
        reg.pending_delete.append(&mut pending);
    }
}

/// Exported ABI version handshake (`pluglib` checks exact equality before binding).
#[no_mangle]
pub extern "C" fn vc_abi_version() -> u32 {
    VC_ABI_VERSION
}

/// Max ring depth, so the Read/Write can clamp their loop-length UI to the buffer.
#[no_mangle]
pub extern "C" fn vc_depth() -> u32 {
    BUFFER_DEPTH
}

/// Number of independent tapes, so the plugins can size their Channel param.
#[no_mangle]
pub extern "C" fn vc_channels() -> u32 {
    NUM_CHANNELS as u32
}

/// Register a plugin instance's use of the tape. Balanced by [`vc_release`].
#[no_mangle]
pub extern "C" fn vc_acquire(channel: u32) {
    let _ = std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return };
        let mut reg = lock_registry();
        reg.tapes[i].refcount = reg.tapes[i].refcount.saturating_add(1);
    });
}

/// Unregister. When the last user releases, the buffer is queued for GL deletion
/// on the next GL-thread tick and the barrier is reset.
#[no_mangle]
pub extern "C" fn vc_release(channel: u32) {
    let _ = std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return };
        let mut reg = lock_registry();
        let old_tex = {
            let t = &mut reg.tapes[i];
            t.refcount = t.refcount.saturating_sub(1);
            if t.refcount == 0 {
                t.frame_active = false;
                t.record_index = 0;
                t.loop_slot = -1;
                t.loop_slot_frame = 0;
                t.loop_len = 0;
                t.loop_owner = 0;
                t.failed_dims = None;
                t.alloc_backoff = 0;
                t.buffer.take().map(|b| b.texture_array).unwrap_or(0)
            } else {
                0
            }
        };
        if old_tex != 0 {
            reg.pending_delete.push(old_tex);
        }
    });
}

/// Called by the Write once per host frame **while recording** (on the GL thread).
#[no_mangle]
pub extern "C" fn vc_write_tick(channel: u32, width: u32, height: u32, frame_id: u64) -> u64 {
    std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return 0 };
        drain_pending_deletes();
        let gl_ok = ensure_gl();
        let max_tex_size = if gl_ok && width != 0 && height != 0 {
            query_max_texture_size()
        } else {
            4096
        };

        let record_idx = {
            let mut reg = lock_registry();
            let t = &mut reg.tapes[i];

            if width != 0 && height != 0 && gl_ok {
                let (capped_w, capped_h) = cap_tape_dimensions(
                    width,
                    height,
                    BUFFER_DEPTH,
                    max_tex_size,
                    MAX_CHANNEL_VRAM_BYTES,
                );
                let needs_alloc = match &t.buffer {
                    Some(b) => b.width != capped_w || b.height != capped_h || b.texture_array == 0,
                    None => true,
                };
                if needs_alloc {
                    let backoff_active = if t.failed_dims == Some((capped_w, capped_h))
                        && t.alloc_backoff > 0
                    {
                        t.alloc_backoff -= 1;
                        true
                    } else {
                        false
                    };

                    if !backoff_active {
                        // Free the old tape BEFORE allocating its replacement, so a resize never
                        // needs VRAM for both at once (up to 2x the per-channel cap).
                        if let Some(old) = t.buffer.take() {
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
                                "varispeed tape allocated"
                            );
                            t.failed_dims = None;
                            t.alloc_backoff = 0;
                            t.buffer = Some(Buffer {
                                texture_array: tex,
                                width: capped_w,
                                height: capped_h,
                            });
                        } else {
                            t.failed_dims = Some((capped_w, capped_h));
                            t.alloc_backoff = ALLOC_RETRY_BACKOFF_FRAMES;
                        }
                    }
                }
            }

            let first_of_frame = !t.frame_active || t.frame_id != frame_id;
            if first_of_frame {
                t.record_index = t.record_index.wrapping_add(1);
                t.frame_id = frame_id;
                t.frame_active = true;
            }
            t.record_index
        };


        record_idx
    })
    .unwrap_or(0)
}

/// Current write cursor. The Read anchors its loop window off this (no advance).
#[no_mangle]
pub extern "C" fn vc_record_index(channel: u32) -> u64 {
    std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return 0 };
        lock_registry().tapes[i].record_index
    })
    .unwrap_or(0)
}

/// Confine mode: the Read publishes the ring slot its play head sits on (GL thread only).
#[no_mangle]
pub extern "C" fn vc_set_loop_slot(channel: u32, owner: u64, slot: u32, len: u32, frame_id: u64) {
    let _ = std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return };
        drain_pending_deletes();

        let mut reg = lock_registry();
        let t = &mut reg.tapes[i];
        t.loop_slot = slot as i64;
        t.loop_slot_frame = frame_id;

        let owned = t.loop_owner == 0 || t.loop_owner == owner;
        if owned && len != t.loop_len {
            if t.loop_len != 0 {
                if let Some(buf) = t.buffer.as_ref() {
                    if buf.texture_array != 0 && ensure_gl() {
                        // SAFETY: `ensure_gl()` succeeded on the GL thread and `buf.texture_array != 0`.
                        unsafe {
                            let _ = clear_texture_array(buf.texture_array);
                        }
                        tracing::info!(
                            channel,
                            loop_len = len,
                            "confined window changed -> tape reseeded to black"
                        );
                    }
                }
            }
            t.loop_len = len;
        }
        t.loop_owner = owner;
    });
}

/// The Confined window length published this frame, or `-1` if none.
#[no_mangle]
pub extern "C" fn vc_loop_len(channel: u32, frame_id: u64) -> i64 {
    std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return -1 };
        let reg = lock_registry();
        if reg.tapes[i].loop_slot_frame == frame_id {
            reg.tapes[i].loop_len as i64
        } else {
            -1
        }
    })
    .unwrap_or(-1)
}

/// The Confine-mode write slot published by the Read this frame, or `-1` if none.
#[no_mangle]
pub extern "C" fn vc_loop_slot(channel: u32, frame_id: u64) -> i64 {
    std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return -1 };
        let reg = lock_registry();
        if reg.tapes[i].loop_slot_frame == frame_id {
            reg.tapes[i].loop_slot
        } else {
            -1
        }
    })
    .unwrap_or(-1)
}

/// Texture-array name for the ring buffer, or 0 if unallocated.
#[no_mangle]
pub extern "C" fn vc_tex(channel: u32) -> u32 {
    std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return 0 };
        lock_registry().tapes[i]
            .buffer
            .as_ref()
            .map_or(0, |b| b.texture_array)
    })
    .unwrap_or(0)
}

/// Allocated width of `channel`'s ring-buffer texture array, or 0 if unallocated.
#[no_mangle]
pub extern "C" fn vc_tex_width(channel: u32) -> u32 {
    std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return 0 };
        lock_registry().tapes[i]
            .buffer
            .as_ref()
            .map_or(0, |b| b.width)
    })
    .unwrap_or(0)
}

/// Allocated height of `channel`'s ring-buffer texture array, or 0 if unallocated.
#[no_mangle]
pub extern "C" fn vc_tex_height(channel: u32) -> u32 {
    std::panic::catch_unwind(|| {
        let Some(i) = chan(channel) else { return 0 };
        lock_registry().tapes[i]
            .buffer
            .as_ref()
            .map_or(0, |b| b.height)
    })
    .unwrap_or(0)
}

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
                "TexImage3D failed for varispeed-core tape"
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
                "varispeed tape clear/completeness failed"
            );
            gl::DeleteTextures(1, &tex);
            return 0;
        }
        tex
    }
}

/// Clear every layer to transparent black, GPU-side.
/// Saves/restores `DRAW_FRAMEBUFFER`, `COLOR_CLEAR_VALUE`, `COLOR_WRITEMASK`, and `SCISSOR_TEST`.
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
    fn abi_version_depth_and_channels_are_stable() {
        assert_eq!(vc_abi_version(), VC_ABI_VERSION);
        assert_eq!(vc_depth(), 61);
        assert_eq!(vc_channels(), 2);
    }

    #[test]
    fn cap_tape_dimensions_preserves_1080p_and_caps_4k() {
        // 1080p at 61 layers = 965 MiB <= 1.5 GiB -> untouched.
        let (w1080, h1080) =
            cap_tape_dimensions(1920, 1080, BUFFER_DEPTH, 16384, MAX_CHANNEL_VRAM_BYTES);
        assert_eq!((w1080, h1080), (1920, 1080));

        // 4K at 61 layers = 3.77 GiB -> capped <= 1.5 GiB with aspect preserved.
        let (w4k, h4k) =
            cap_tape_dimensions(3840, 2160, BUFFER_DEPTH, 16384, MAX_CHANNEL_VRAM_BYTES);
        let bytes_4k = (w4k as u128) * (h4k as u128) * 8 * (BUFFER_DEPTH as u128);
        assert!(bytes_4k <= MAX_CHANNEL_VRAM_BYTES as u128);
        assert!(w4k < 3840 && h4k < 2160);
    }

    #[test]
    fn release_queues_deferred_delete_and_oob_is_safe() {
        vc_acquire(99);
        vc_release(99);
        assert_eq!(vc_tex(99), 0);
        assert_eq!(vc_tex_width(99), 0);
        assert_eq!(vc_tex_height(99), 0);
        assert_eq!(vc_record_index(99), 0);
        assert_eq!(vc_loop_slot(99, 1), -1);
        assert_eq!(vc_loop_len(99, 1), -1);

        vc_acquire(1);
        {
            let mut reg = lock_registry();
            reg.tapes[1].buffer = Some(Buffer {
                texture_array: 7777,
                width: 128,
                height: 72,
            });
        }
        assert_eq!(vc_tex(1), 7777);
        assert_eq!(vc_tex_width(1), 128);
        assert_eq!(vc_tex_height(1), 72);
        vc_release(1);
        assert_eq!(vc_tex(1), 0);
        {
            let mut reg = lock_registry();
            assert!(reg.pending_delete.contains(&7777));
            reg.pending_delete.retain(|&id| id != 7777);
        }
    }
}
