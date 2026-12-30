//! HighFleet Steam 1.163 - **improved ship selection**.
//!
//! Phase 1: a scroll bar on the right edge of the pre-campaign ship selection screen, plus
//! sub-folder cards for ships saved in sub-directories of `Ships/`.
//!
//! Config: `Modloader/config/ship_select.json`.

highfleet_mod_api::export_logger!();

mod config;
mod folders;
mod mem;
mod scroll;
mod sort;
mod ui;

use std::sync::atomic::{AtomicBool, Ordering};

use patchy::PatchSession;

const IMAGE_BASE: usize = 0x1_4000_0000;
const _: () = assert!(IMAGE_BASE == 0x140000000);

static SUPPORTED_VERSION: AtomicBool = AtomicBool::new(false);
/// True only when the loader named a *different* known version; an unknown/empty string is treated
/// as the current build (the Modloader cannot always identify a repacked executable).
static KNOWN_OTHER_VERSION: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Waits for `bytes` to appear at `address` (the Steam build unpacks itself during loader start).
fn wait_for(address: usize, bytes: &[u8]) -> Result<(), String> {
    let mut problem = String::from("not readable");

    for attempt in 0..=20 {
        if mem::readable(address, bytes.len()) {
            // SAFETY: just proved readable for exactly this length.
            let current = unsafe { std::slice::from_raw_parts(address as *const u8, bytes.len()) };
            if current == bytes {
                if attempt > 0 {
                    log::info!("hf_ship_select: {address:#x} matched after {attempt} retr(ies)");
                }
                return Ok(());
            }
            problem = format!("bytes {current:02x?} differ from the Steam 1.163 build");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    Err(format!("{address:#x}: {problem}; not patched"))
}

unsafe fn install() -> Result<(), String> {
    wait_for(scroll::SITE, &scroll::STOLEN)?;
    wait_for(folders::REBUILD_SITE, &folders::REBUILD_STOLEN)?;
    folders::init();

    let mut session = PatchSession::new();

    // SAFETY: the stolen bytes were verified above.
    match unsafe {
        session.detour_trampoline(scroll::SITE, scroll::STOLEN.len(), scroll::trampoline())
    } {
        Ok(_) => log::info!(
            "hf_ship_select: preselect tick site {:#x} hooked (resumes at {:#x})",
            scroll::SITE,
            scroll::CONTINUATION
        ),
        Err(error) => return Err(format!("preselect tick hook not prepared: {error}")),
    }

    // SAFETY: the stolen bytes were verified above.
    match unsafe {
        session.detour_trampoline(
            folders::REBUILD_SITE,
            folders::REBUILD_STOLEN.len(),
            folders::trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_ship_select: ship list builder {:#x} entry hooked (resumes at {:#x})",
            folders::REBUILD_SITE,
            folders::REBUILD_CONTINUATION
        ),
        Err(error) => return Err(format!("ship list builder hook not prepared: {error}")),
    }

    // SAFETY: the sites were verified above; the session installs as one batch.
    match unsafe { session.install_permanently() } {
        Ok(()) => Ok(()),
        Err(error) => Err(format!("not installed: {error}")),
    }
}

#[no_mangle]
unsafe extern "C" fn version(version: *const std::ffi::c_char) -> bool {
    // SAFETY: the loader passes a live NUL-terminated version string (or null).
    let name = if version.is_null() {
        String::new()
    } else {
        unsafe { std::ffi::CStr::from_ptr(version) }
            .to_string_lossy()
            .into_owned()
    };

    let supported = name == "Steam 1.163";
    let unknown = name.is_empty() || name.eq_ignore_ascii_case("unknown");
    SUPPORTED_VERSION.store(supported, Ordering::Relaxed);
    KNOWN_OTHER_VERSION.store(!supported && !unknown, Ordering::Relaxed);

    !KNOWN_OTHER_VERSION.load(Ordering::Relaxed)
}

#[no_mangle]
unsafe extern "C" fn init() -> bool {
    // SAFETY: a null module name asks for the main module.
    let image_base =
        unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleA(std::ptr::null()) }
            as usize;
    let supported = SUPPORTED_VERSION.load(Ordering::Relaxed);

    log::info!(
        "hf_ship_select v{}: image base {image_base:#x}, version {}",
        env!("CARGO_PKG_VERSION"),
        if supported {
            "Steam 1.163"
        } else if KNOWN_OTHER_VERSION.load(Ordering::Relaxed) {
            "a different known version"
        } else {
            "unreported (assuming Steam 1.163)"
        }
    );

    if KNOWN_OTHER_VERSION.load(Ordering::Relaxed) {
        log::error!(
            "hf_ship_select: the loader reported a different known game version; not started"
        );
        return false;
    }
    if !supported {
        log::warn!(
            "hf_ship_select: the Modloader could not identify the executable; continuing with the \
             compiled Steam 1.163 addresses (the hook site is byte-checked)"
        );
    }
    if image_base != IMAGE_BASE {
        log::error!(
            "hf_ship_select: unexpected image base {image_base:#x} (want {IMAGE_BASE:#x}); not \
             started"
        );
        return false;
    }

    let config = config::load();
    log::info!(
        "hf_ship_select: verbose_logging={}, sort_order={:?}",
        config.verbose_logging,
        config.sort_order
    );
    sort::init(config.sort_order);
    config::install(config);

    if INSTALLED.load(Ordering::Relaxed) {
        return true;
    }

    match unsafe { install() } {
        Ok(()) => {
            INSTALLED.store(true, Ordering::Relaxed);
            log::info!(
                "hf_ship_select: installed; preselect scrollbar and sub-folder cards are active"
            );
            true
        }
        Err(error) => {
            log::error!("hf_ship_select: not installed: {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_image_base_is_the_1163_one() {
        assert_eq!(IMAGE_BASE, 0x140000000);
    }
}
