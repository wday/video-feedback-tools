//! Runtime loader for **varispeed-core** (`vc_*`), parallel to `loader.rs`.
//!
//! Degrades cleanly (`None`) instead of crashing Resolume if `varispeed_core`
//! is missing, quarantined, blocked, or has an ABI version mismatch.

use std::ffi::c_void;
use std::sync::OnceLock;

use crate::loader::verify_abi_version;

/// Expected `vc_abi_version()` exported by `varispeed-core`.
pub const EXPECTED_VC_ABI_VERSION: u32 = 2;

/// Bound varispeed-core entry points. Signatures MUST match varispeed-core's `vc_*`.
pub struct VcApi {
    pub abi_version: extern "C" fn() -> u32,
    pub depth: extern "C" fn() -> u32,
    pub channels: extern "C" fn() -> u32,
    pub acquire: extern "C" fn(u32),
    pub release: extern "C" fn(u32),
    pub write_tick: extern "C" fn(u32, u32, u32, u64) -> u64,
    pub record_index: extern "C" fn(u32) -> u64,
    pub tex: extern "C" fn(u32) -> u32,
    pub tex_width: extern "C" fn(u32) -> u32,
    pub tex_height: extern "C" fn(u32) -> u32,
    pub set_loop_slot: extern "C" fn(u32, u64, u32, u32, u64),
    pub loop_slot: extern "C" fn(u32, u64) -> i64,
    pub loop_len: extern "C" fn(u32, u64) -> i64,
}

// SAFETY: Bound `extern "C"` function pointers reside in the loaded process image and
// `varispeed-core` synchronizes all internal state behind its own mutex.
unsafe impl Sync for VcApi {}
// SAFETY: See `Sync` safety comment above.
unsafe impl Send for VcApi {}

static VC_API: OnceLock<Option<VcApi>> = OnceLock::new();

fn marker() {}

/// Attempt to load `varispeed-core` once. Logs exact OS/symbol/ABI errors and returns
/// `None` so plugins degrade cleanly to passthrough.
pub fn vc_api() -> Option<&'static VcApi> {
    VC_API
        .get_or_init(|| match try_load() {
            Ok(bound) => Some(bound),
            Err(err) => {
                tracing::error!("varispeed-core unavailable, degrading to passthrough: {err}");
                None
            }
        })
        .as_ref()
}

#[cfg(windows)]
fn try_load() -> Result<VcApi, String> {
    use std::ffi::{CStr, OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::PathBuf;

    type Hmodule = *mut c_void;
    extern "system" {
        fn GetModuleHandleExW(flags: u32, module_name: *const u16, phmodule: *mut Hmodule) -> i32;
        fn GetModuleFileNameW(hmodule: Hmodule, filename: *mut u16, size: u32) -> u32;
        fn LoadLibraryExW(name: *const u16, file: Hmodule, flags: u32) -> Hmodule;
        fn FreeLibrary(hmodule: Hmodule) -> i32;
        fn GetProcAddress(hmodule: Hmodule, name: *const u8) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    const FROM_ADDRESS: u32 = 0x0000_0004;
    const UNCHANGED_REFCOUNT: u32 = 0x0000_0002;
    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    unsafe fn sym(hcore: Hmodule, name: &'static CStr) -> Result<*mut c_void, String> {
        // SAFETY: `hcore` is a valid loaded module handle and `name` is NUL-terminated.
        let p = unsafe { GetProcAddress(hcore, name.as_ptr().cast::<u8>()) };
        if p.is_null() {
            // SAFETY: Win32 thread-local error code query.
            let err = unsafe { GetLastError() };
            Err(format!(
                "missing symbol {:?} in varispeed_core.dll (Win32 error {err})",
                name
            ))
        } else {
            Ok(p)
        }
    }

    // SAFETY: Win32 module lookup and symbol resolution against explicit absolute DLL path.
    unsafe {
        let addr = marker as *const () as *const u16;
        let mut hmod: Hmodule = std::ptr::null_mut();
        let ok = GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, addr, &mut hmod);
        if ok == 0 || hmod.is_null() {
            return Err(format!("GetModuleHandleExW failed (Win32 error {})", GetLastError()));
        }

        let mut buf = vec![0u16; 32768];
        let n = GetModuleFileNameW(hmod, buf.as_mut_ptr(), buf.len() as u32);
        if n == 0 || (n as usize) >= buf.len() {
            return Err(format!(
                "GetModuleFileNameW failed or truncated (n={n}, Win32 error {})",
                GetLastError()
            ));
        }

        let path = PathBuf::from(OsString::from_wide(&buf[..n as usize]));
        if !path.is_absolute() {
            return Err(format!("plugin module path is not absolute: {}", path.display()));
        }
        let Some(dir) = path.parent() else {
            return Err(format!("plugin module has no parent directory: {}", path.display()));
        };

        let core = dir.join("varispeed_core.dll");
        let core_w = wide(core.as_os_str());
        let hcore = LoadLibraryExW(
            core_w.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if hcore.is_null() {
            return Err(format!(
                "LoadLibraryExW failed for {} (Win32 error {})",
                core.display(),
                GetLastError()
            ));
        }

        let bind_all = || -> Result<VcApi, String> {
            let abi_ptr = sym(hcore, c"vc_abi_version")?;
            let abi_version =
                std::mem::transmute::<*mut c_void, extern "C" fn() -> u32>(abi_ptr);
            verify_abi_version("varispeed_core", EXPECTED_VC_ABI_VERSION, abi_version())?;

            Ok(VcApi {
                abi_version,
                depth: std::mem::transmute::<*mut c_void, extern "C" fn() -> u32>(sym(
                    hcore,
                    c"vc_depth",
                )?),
                channels: std::mem::transmute::<*mut c_void, extern "C" fn() -> u32>(sym(
                    hcore,
                    c"vc_channels",
                )?),
                acquire: std::mem::transmute::<*mut c_void, extern "C" fn(u32)>(sym(
                    hcore,
                    c"vc_acquire",
                )?),
                release: std::mem::transmute::<*mut c_void, extern "C" fn(u32)>(sym(
                    hcore,
                    c"vc_release",
                )?),
                write_tick: std::mem::transmute::<
                    *mut c_void,
                    extern "C" fn(u32, u32, u32, u64) -> u64,
                >(sym(hcore, c"vc_write_tick")?),
                record_index: std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> u64>(sym(
                    hcore,
                    c"vc_record_index",
                )?),
                tex: std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> u32>(sym(
                    hcore,
                    c"vc_tex",
                )?),
                tex_width: std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> u32>(sym(
                    hcore,
                    c"vc_tex_width",
                )?),
                tex_height: std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> u32>(sym(
                    hcore,
                    c"vc_tex_height",
                )?),
                set_loop_slot: std::mem::transmute::<
                    *mut c_void,
                    extern "C" fn(u32, u64, u32, u32, u64),
                >(sym(hcore, c"vc_set_loop_slot")?),
                loop_slot: std::mem::transmute::<*mut c_void, extern "C" fn(u32, u64) -> i64>(sym(
                    hcore,
                    c"vc_loop_slot",
                )?),
                loop_len: std::mem::transmute::<*mut c_void, extern "C" fn(u32, u64) -> i64>(sym(
                    hcore,
                    c"vc_loop_len",
                )?),
            })
        };

        match bind_all() {
            Ok(api) => Ok(api),
            Err(err) => {
                let _ = FreeLibrary(hcore);
                Err(err)
            }
        }
    }
}

#[cfg(unix)]
fn try_load() -> Result<VcApi, String> {
    use std::ffi::{CStr, CString, OsStr};
    use std::os::raw::{c_char, c_int};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    #[repr(C)]
    struct DlInfo {
        dli_fname: *const c_char,
        dli_fbase: *mut c_void,
        dli_sname: *const c_char,
        dli_saddr: *mut c_void,
    }

    extern "C" {
        fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
        fn dlerror() -> *const c_char;
    }

    const RTLD_NOW: c_int = 0x2;
    #[cfg(target_os = "macos")]
    const RTLD_LOCAL: c_int = 0x4;
    #[cfg(not(target_os = "macos"))]
    const RTLD_LOCAL: c_int = 0x0;

    #[cfg(target_os = "macos")]
    const CORE_FILE: &str = "libvarispeed_core.dylib";
    #[cfg(not(target_os = "macos"))]
    const CORE_FILE: &str = "libvarispeed_core.so";

    unsafe fn last_dlerror() -> String {
        // SAFETY: `dlerror` returns NULL or a thread-local NUL-terminated string.
        let p = unsafe { dlerror() };
        if p.is_null() {
            "unknown dlerror".to_string()
        } else {
            // SAFETY: Non-null C string returned by `dlerror`.
            unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
        }
    }

    unsafe fn sym(hcore: *mut c_void, name: &'static CStr) -> Result<*mut c_void, String> {
        // SAFETY: Clear prior thread-local dynamic linker error state before `dlsym`.
        unsafe {
            let _ = dlerror();
        }
        // SAFETY: `hcore` is a valid `dlopen` handle and `name` is NUL-terminated.
        let p = unsafe { dlsym(hcore, name.as_ptr()) };
        if p.is_null() {
            // SAFETY: Reads error string from the failed `dlsym`.
            let err = unsafe { last_dlerror() };
            Err(format!("dlsym {:?} failed: {err}", name))
        } else {
            Ok(p)
        }
    }

    // SAFETY: Queries current DSO path via `dladdr`, validates absolute path, and loads
    // sibling `varispeed_core` with `RTLD_NOW | RTLD_LOCAL`.
    unsafe {
        let mut info = DlInfo {
            dli_fname: std::ptr::null(),
            dli_fbase: std::ptr::null_mut(),
            dli_sname: std::ptr::null(),
            dli_saddr: std::ptr::null_mut(),
        };
        let ok = dladdr(marker as *const () as *const c_void, &mut info);
        if ok == 0 || info.dli_fname.is_null() {
            return Err("dladdr failed to resolve plugin module path".to_string());
        }

        let raw_bytes = CStr::from_ptr(info.dli_fname).to_bytes();
        let module_path = Path::new(OsStr::from_bytes(raw_bytes));
        if !module_path.is_absolute() {
            return Err(format!(
                "dladdr returned non-absolute module path: {}",
                module_path.display()
            ));
        }
        let Some(dir) = crate::core_dir(module_path) else {
            return Err(format!(
                "plugin module has no parent directory: {}",
                module_path.display()
            ));
        };

        let core = dir.join(CORE_FILE);
        let core_c = CString::new(core.as_os_str().as_bytes())
            .map_err(|_| format!("core path contains interior NUL: {}", core.display()))?;

        let _ = dlerror();
        let hcore = dlopen(core_c.as_ptr(), RTLD_NOW | RTLD_LOCAL);
        if hcore.is_null() {
            return Err(format!("dlopen failed for {}: {}", core.display(), last_dlerror()));
        }

        let bind_all = || -> Result<VcApi, String> {
            let abi_ptr = sym(hcore, c"vc_abi_version")?;
            let abi_version =
                std::mem::transmute::<*mut c_void, extern "C" fn() -> u32>(abi_ptr);
            verify_abi_version("varispeed_core", EXPECTED_VC_ABI_VERSION, abi_version())?;

            Ok(VcApi {
                abi_version,
                depth: std::mem::transmute::<*mut c_void, extern "C" fn() -> u32>(sym(
                    hcore,
                    c"vc_depth",
                )?),
                channels: std::mem::transmute::<*mut c_void, extern "C" fn() -> u32>(sym(
                    hcore,
                    c"vc_channels",
                )?),
                acquire: std::mem::transmute::<*mut c_void, extern "C" fn(u32)>(sym(
                    hcore,
                    c"vc_acquire",
                )?),
                release: std::mem::transmute::<*mut c_void, extern "C" fn(u32)>(sym(
                    hcore,
                    c"vc_release",
                )?),
                write_tick: std::mem::transmute::<
                    *mut c_void,
                    extern "C" fn(u32, u32, u32, u64) -> u64,
                >(sym(hcore, c"vc_write_tick")?),
                record_index: std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> u64>(sym(
                    hcore,
                    c"vc_record_index",
                )?),
                tex: std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> u32>(sym(
                    hcore,
                    c"vc_tex",
                )?),
                tex_width: std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> u32>(sym(
                    hcore,
                    c"vc_tex_width",
                )?),
                tex_height: std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> u32>(sym(
                    hcore,
                    c"vc_tex_height",
                )?),
                set_loop_slot: std::mem::transmute::<
                    *mut c_void,
                    extern "C" fn(u32, u64, u32, u32, u64),
                >(sym(hcore, c"vc_set_loop_slot")?),
                loop_slot: std::mem::transmute::<*mut c_void, extern "C" fn(u32, u64) -> i64>(sym(
                    hcore,
                    c"vc_loop_slot",
                )?),
                loop_len: std::mem::transmute::<*mut c_void, extern "C" fn(u32, u64) -> i64>(sym(
                    hcore,
                    c"vc_loop_len",
                )?),
            })
        };

        match bind_all() {
            Ok(api) => Ok(api),
            Err(err) => {
                let _ = dlclose(hcore);
                Err(err)
            }
        }
    }
}
