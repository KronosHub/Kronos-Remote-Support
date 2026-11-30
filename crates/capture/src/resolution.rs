//! Changing the resolution of a shared screen: to suit the viewer's window on computers used
//! only remotely (ADR 0061), or to the mode the viewer picks from [`modes`] (ADR 0069).
//!
//! The change is temporary: Windows keeps the registry settings
//! (`CDS_FULLSCREEN`), macOS reverts it when the app quits (`kCGConfigureForAppOnly`), and
//! [`restore`] brings the saved resolution back at the end of the session.

use crate::Result;

/// A display mode, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// Pixels per point: 2 for the "HiDPI" modes of macOS, otherwise 1.
    pub scale: u32,
    pub refresh: f64,
}

/// The resolution wanted by the viewer: the device pixels of the area showing the picture
/// and how many of them make one of its points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

/// The mode to use among `modes`: the largest one that fits in the request, with the same
/// pixels per point as the viewer (text as large as on its own screen) and the refresh rate
/// closest to the current one; without any that fits, the smallest one.
pub fn choose(modes: &[Mode], want: Request, current: Mode) -> Option<Mode> {
    let scale = if want.scale >= 1.5 { 2 } else { 1 };
    let area = |m: &Mode| u64::from(m.width) * u64::from(m.height);
    let refresh_gap = |m: &Mode| (m.refresh - current.refresh).abs();
    let fits = |m: &&Mode| m.width <= want.width && m.height <= want.height;
    let pick = |candidates: Vec<&Mode>| -> Option<Mode> {
        if candidates.iter().any(fits) {
            candidates
                .into_iter()
                .filter(fits)
                .max_by(|a, b| {
                    area(a)
                        .cmp(&area(b))
                        .then(refresh_gap(b).total_cmp(&refresh_gap(a)))
                })
                .copied()
        } else {
            candidates
                .into_iter()
                .min_by(|a, b| {
                    area(a)
                        .cmp(&area(b))
                        .then(refresh_gap(a).total_cmp(&refresh_gap(b)))
                })
                .copied()
        }
    };
    let same_scale: Vec<&Mode> = modes.iter().filter(|m| m.scale == scale).collect();
    if same_scale.is_empty() {
        pick(modes.iter().collect())
    } else {
        pick(same_scale)
    }
}

/// Sets the display (`Display::id`) to the mode closest to `want`; returns the new size, or
/// `None` when it already has it.
pub fn set(display_id: u32, want: Request) -> Result<Option<(u32, u32)>> {
    platform::set(display_id, want)
}

/// Brings the display back to its own resolution.
pub fn restore(display_id: u32) -> Result<()> {
    platform::restore(display_id)
}

/// Brings every display back to the user's settings (after a crash left one changed).
pub fn restore_all() -> Result<()> {
    platform::restore_all()
}

/// macOS: like [`set`], but the mode lasts for the login session instead of until this app
/// quits. For the process that keeps the always-on virtual display (ADR 0079).
#[cfg(target_os = "macos")]
pub fn set_for_session(display_id: u32, want: Request) -> Result<Option<(u32, u32)>> {
    platform::set_scoped(display_id, want, platform::CONFIGURE_FOR_SESSION)
}

/// Smallest mode worth offering, in points: below it the desktop no longer fits.
const MIN_POINTS: (u32, u32) = (1024, 600);

/// Sizes people know, in points (what decides how big things look): monitors, laptops and
/// TVs. A viewer is offered these; a display with too few of them gets a spread instead.
const COMMON_POINTS: [(u32, u32); 15] = [
    (3840, 2160),
    (3440, 1440),
    (2560, 1600),
    (2560, 1440),
    (2560, 1080),
    (1920, 1200),
    (1920, 1080),
    (1680, 1050),
    (1600, 900),
    (1440, 900),
    (1366, 768),
    (1280, 1024),
    (1280, 800),
    (1280, 720),
    (1024, 768),
];

/// Most modes offered when a display has too few common sizes.
const MAX_SPREAD: usize = 6;

/// The modes to offer a viewer (ADR 0069): one per size in points, none smaller than
/// [`MIN_POINTS`], the largest first. Of a size that exists both plain and HiDPI only the
/// plain mode: on the viewer's screen they look the same, and HiDPI costs four times the
/// pixels. Only the common sizes ([`COMMON_POINTS`]) when the display has at least two of
/// them, otherwise at most [`MAX_SPREAD`] spread from the largest to the smallest.
pub fn offered(modes: &[Mode]) -> Vec<Mode> {
    let points = |m: &Mode| (m.width / m.scale.max(1), m.height / m.scale.max(1));
    let mut list: Vec<Mode> = Vec::new();
    for m in modes {
        let size = points(m);
        if size.0 < MIN_POINTS.0 || size.1 < MIN_POINTS.1 {
            continue;
        }
        match list.iter_mut().find(|o| points(o) == size) {
            Some(o) if m.scale.max(1) < o.scale.max(1) => *o = *m,
            Some(_) => {}
            None => list.push(*m),
        }
    }
    let area = |m: &Mode| {
        let (w, h) = points(m);
        u64::from(w) * u64::from(h)
    };
    list.sort_by_key(|m| std::cmp::Reverse(area(m)));
    let common: Vec<Mode> = list
        .iter()
        .copied()
        .filter(|m| COMMON_POINTS.contains(&points(m)))
        .collect();
    if common.len() >= 2 {
        return common;
    }
    if list.len() <= MAX_SPREAD {
        return list;
    }
    let last = list.len() - 1;
    (0..MAX_SPREAD)
        .map(|i| list[i * last / (MAX_SPREAD - 1)])
        .collect()
}

/// The modes [`offered`] for the display and the one it has now.
pub fn modes(display_id: u32) -> Result<(Vec<Mode>, Mode)> {
    let (all, current) = platform::modes(display_id)?;
    Ok((offered(&all), current))
}

#[cfg(target_os = "windows")]
mod platform {
    use windows::Win32::Graphics::Gdi::{
        CDS_FULLSCREEN, CDS_TYPE, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
        DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS,
        ENUM_DISPLAY_SETTINGS_FLAGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsExW,
    };
    use windows::core::PCWSTR;

    use super::{Mode, Request, choose};
    use crate::{CaptureError, Result};

    fn mode_at(device: &[u16], index: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        unsafe {
            EnumDisplaySettingsExW(
                PCWSTR(device.as_ptr()),
                index,
                &mut mode,
                ENUM_DISPLAY_SETTINGS_FLAGS(0),
            )
        }
        .as_bool()
        .then_some(mode)
    }

    fn describe(mode: &DEVMODEW) -> Mode {
        Mode {
            width: mode.dmPelsWidth,
            height: mode.dmPelsHeight,
            scale: 1,
            refresh: f64::from(mode.dmDisplayFrequency),
        }
    }

    pub fn set(display_id: u32, want: Request) -> Result<Option<(u32, u32)>> {
        let device = crate::windows::device_name(display_id)?;
        let current = mode_at(&device, ENUM_CURRENT_SETTINGS)
            .ok_or_else(|| CaptureError::Backend("risoluzione attuale non leggibile".into()))?;
        let modes: Vec<DEVMODEW> = (0..)
            .map_while(|i| mode_at(&device, ENUM_DISPLAY_SETTINGS_MODE(i)))
            .filter(|m| m.dmBitsPerPel == 32)
            .collect();
        let described: Vec<Mode> = modes.iter().map(describe).collect();
        let Some(chosen) = choose(&described, want, describe(&current)) else {
            return Ok(None);
        };
        if (chosen.width, chosen.height) == (current.dmPelsWidth, current.dmPelsHeight) {
            return Ok(None);
        }
        let mut mode = modes[described.iter().position(|m| *m == chosen).unwrap()];
        mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        // Temporary: the registry keeps the user's resolution, `restore` goes back to it.
        let status = unsafe {
            ChangeDisplaySettingsExW(
                PCWSTR(device.as_ptr()),
                Some(&mode),
                None,
                CDS_FULLSCREEN,
                None,
            )
        };
        if status != DISP_CHANGE_SUCCESSFUL {
            return Err(CaptureError::Backend(format!(
                "Windows ha rifiutato {}×{} (codice {})",
                chosen.width, chosen.height, status.0
            )));
        }
        Ok(Some((chosen.width, chosen.height)))
    }

    pub fn modes(display_id: u32) -> Result<(Vec<Mode>, Mode)> {
        let device = crate::windows::device_name(display_id)?;
        let current = mode_at(&device, ENUM_CURRENT_SETTINGS)
            .ok_or_else(|| CaptureError::Backend("risoluzione attuale non leggibile".into()))?;
        let modes = (0..)
            .map_while(|i| mode_at(&device, ENUM_DISPLAY_SETTINGS_MODE(i)))
            .filter(|m| m.dmBitsPerPel == 32)
            .map(|m| describe(&m))
            .collect();
        Ok((modes, describe(&current)))
    }

    pub fn restore_all() -> Result<()> {
        // No device and no mode: every display back to the registry settings.
        let status =
            unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) };
        if status != DISP_CHANGE_SUCCESSFUL {
            return Err(CaptureError::Backend(format!(
                "risoluzioni non ripristinate (codice {})",
                status.0
            )));
        }
        Ok(())
    }

    pub fn restore(display_id: u32) -> Result<()> {
        let device = crate::windows::device_name(display_id)?;
        let status = unsafe {
            ChangeDisplaySettingsExW(PCWSTR(device.as_ptr()), None, None, CDS_TYPE(0), None)
        };
        if status != DISP_CHANGE_SUCCESSFUL {
            return Err(CaptureError::Backend(format!(
                "risoluzione non ripristinata (codice {})",
                status.0
            )));
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::c_void;

    use super::{Mode, Request, choose};
    use crate::{CaptureError, Result};

    type CFTypeRef = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanTrue: CFTypeRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFDictionaryCreate(
            allocator: CFTypeRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            count: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFTypeRef;
        fn CFArrayGetCount(array: CFTypeRef) -> isize;
        fn CFArrayGetValueAtIndex(array: CFTypeRef, index: isize) -> CFTypeRef;
        fn CFRelease(object: CFTypeRef);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        static kCGDisplayShowDuplicateLowResolutionModes: CFTypeRef;
        fn CGDisplayCopyAllDisplayModes(display: u32, options: CFTypeRef) -> CFTypeRef;
        fn CGDisplayCopyDisplayMode(display: u32) -> CFTypeRef;
        fn CGDisplayModeGetWidth(mode: CFTypeRef) -> usize;
        fn CGDisplayModeGetHeight(mode: CFTypeRef) -> usize;
        fn CGDisplayModeGetPixelWidth(mode: CFTypeRef) -> usize;
        fn CGDisplayModeGetPixelHeight(mode: CFTypeRef) -> usize;
        fn CGDisplayModeGetRefreshRate(mode: CFTypeRef) -> f64;
        fn CGDisplayModeIsUsableForDesktopGUI(mode: CFTypeRef) -> bool;
        fn CGBeginDisplayConfiguration(config: *mut CFTypeRef) -> i32;
        fn CGConfigureDisplayWithDisplayMode(
            config: CFTypeRef,
            display: u32,
            mode: CFTypeRef,
            options: CFTypeRef,
        ) -> i32;
        fn CGCompleteDisplayConfiguration(config: CFTypeRef, option: u32) -> i32;
        fn CGCancelDisplayConfiguration(config: CFTypeRef) -> i32;
        fn CGRestorePermanentDisplayConfiguration();
    }

    /// `kCGConfigureForAppOnly`: undone when the app quits.
    const CONFIGURE_FOR_APP_ONLY: u32 = 0;
    /// `kCGConfigureForSession`: kept until logout.
    pub const CONFIGURE_FOR_SESSION: u32 = 1;

    fn describe(mode: CFTypeRef) -> Mode {
        unsafe {
            let points = CGDisplayModeGetWidth(mode).max(1);
            let width = CGDisplayModeGetPixelWidth(mode);
            Mode {
                width: width as u32,
                height: CGDisplayModeGetPixelHeight(mode) as u32,
                scale: if width >= points * 2 { 2 } else { 1 },
                refresh: CGDisplayModeGetRefreshRate(mode),
            }
        }
    }

    /// The display's modes usable for the desktop, HiDPI ones included, as an array to
    /// release with `CFRelease` and its handles.
    unsafe fn mode_list(display_id: u32) -> Result<(CFTypeRef, Vec<CFTypeRef>)> {
        unsafe {
            // With the HiDPI modes too ("duplicate low resolution" ones).
            let key = kCGDisplayShowDuplicateLowResolutionModes;
            let value = kCFBooleanTrue;
            let options = CFDictionaryCreate(
                std::ptr::null(),
                &key,
                &value,
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            );
            let list = CGDisplayCopyAllDisplayModes(display_id, options);
            if !options.is_null() {
                CFRelease(options);
            }
            if list.is_null() {
                return Err(CaptureError::Backend(
                    "modalità dello schermo non leggibili".into(),
                ));
            }
            let handles = (0..CFArrayGetCount(list))
                .map(|i| CFArrayGetValueAtIndex(list, i))
                .filter(|&m| CGDisplayModeIsUsableForDesktopGUI(m))
                .collect();
            Ok((list, handles))
        }
    }

    pub fn modes(display_id: u32) -> Result<(Vec<Mode>, Mode)> {
        unsafe {
            let current = CGDisplayCopyDisplayMode(display_id);
            if current.is_null() {
                return Err(CaptureError::DisplayNotFound(display_id));
            }
            let current_mode = describe(current);
            CFRelease(current);
            let (list, handles) = mode_list(display_id)?;
            let modes = handles.iter().map(|&m| describe(m)).collect();
            CFRelease(list);
            Ok((modes, current_mode))
        }
    }

    pub fn restore_all() -> Result<()> {
        unsafe { CGRestorePermanentDisplayConfiguration() };
        Ok(())
    }

    pub fn set(display_id: u32, want: Request) -> Result<Option<(u32, u32)>> {
        set_scoped(display_id, want, CONFIGURE_FOR_APP_ONLY)
    }

    pub fn set_scoped(display_id: u32, want: Request, scope: u32) -> Result<Option<(u32, u32)>> {
        unsafe {
            let current = CGDisplayCopyDisplayMode(display_id);
            if current.is_null() {
                return Err(CaptureError::DisplayNotFound(display_id));
            }
            let current_mode = describe(current);
            let current_points = (
                CGDisplayModeGetWidth(current),
                CGDisplayModeGetHeight(current),
            );
            CFRelease(current);
            let (list, handles) = mode_list(display_id)?;
            let modes: Vec<Mode> = handles.iter().map(|&m| describe(m)).collect();
            let result = match choose(&modes, want, current_mode) {
                Some(chosen)
                    if (chosen.width, chosen.height, chosen.scale)
                        != (current_mode.width, current_mode.height, current_mode.scale) =>
                {
                    let handle = handles[modes.iter().position(|m| *m == chosen).unwrap()];
                    apply(display_id, handle, scope).map(|()| Some((chosen.width, chosen.height)))
                }
                _ => Ok(None),
            };
            CFRelease(list);
            tracing::debug!(?current_points, ?result, "display mode request");
            result
        }
    }

    unsafe fn apply(display_id: u32, mode: CFTypeRef, scope: u32) -> Result<()> {
        unsafe {
            let mut config: CFTypeRef = std::ptr::null();
            if CGBeginDisplayConfiguration(&mut config) != 0 {
                return Err(CaptureError::Backend(
                    "configurazione schermi non avviata".into(),
                ));
            }
            let status =
                CGConfigureDisplayWithDisplayMode(config, display_id, mode, std::ptr::null());
            if status != 0 {
                CGCancelDisplayConfiguration(config);
                return Err(CaptureError::Backend(format!(
                    "modalità rifiutata (codice {status})"
                )));
            }
            match CGCompleteDisplayConfiguration(config, scope) {
                0 => Ok(()),
                status => Err(CaptureError::Backend(format!(
                    "modalità non applicata (codice {status})"
                ))),
            }
        }
    }

    pub fn restore(_display_id: u32) -> Result<()> {
        // Every display back to the user's settings (only the shared one was changed).
        unsafe { CGRestorePermanentDisplayConfiguration() };
        Ok(())
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use super::Request;
    use crate::{CaptureError, Result};

    pub fn set(_display_id: u32, _want: Request) -> Result<Option<(u32, u32)>> {
        Err(CaptureError::Backend(
            "non disponibile su questo sistema".into(),
        ))
    }

    pub fn restore(_display_id: u32) -> Result<()> {
        Ok(())
    }

    pub fn restore_all() -> Result<()> {
        Ok(())
    }

    pub fn modes(_display_id: u32) -> Result<(Vec<super::Mode>, super::Mode)> {
        Err(CaptureError::Backend(
            "non disponibile su questo sistema".into(),
        ))
    }
}

/// Whether this system can change the resolution of a shared screen.
pub const SUPPORTED: bool = cfg!(any(target_os = "windows", target_os = "macos"));

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, scale: u32) -> Mode {
        Mode {
            width,
            height,
            scale,
            refresh: 60.0,
        }
    }

    const CURRENT: Mode = Mode {
        width: 1024,
        height: 768,
        scale: 1,
        refresh: 60.0,
    };

    #[test]
    fn largest_mode_that_fits() {
        let modes = [
            mode(1024, 768, 1),
            mode(1920, 1080, 1),
            mode(2560, 1440, 1),
            mode(1600, 900, 1),
        ];
        let want = Request {
            width: 2000,
            height: 1200,
            scale: 1.0,
        };
        assert_eq!(choose(&modes, want, CURRENT), Some(mode(1920, 1080, 1)));
    }

    #[test]
    fn smallest_mode_when_none_fits() {
        let modes = [mode(1920, 1080, 1), mode(1280, 720, 1)];
        let want = Request {
            width: 800,
            height: 600,
            scale: 1.0,
        };
        assert_eq!(choose(&modes, want, CURRENT), Some(mode(1280, 720, 1)));
    }

    #[test]
    fn same_pixels_per_point_as_the_viewer() {
        let modes = [
            mode(2880, 1800, 2),
            mode(2880, 1800, 1),
            mode(1440, 900, 1),
            mode(2560, 1600, 2),
        ];
        let retina = Request {
            width: 2900,
            height: 1800,
            scale: 2.0,
        };
        assert_eq!(choose(&modes, retina, CURRENT), Some(mode(2880, 1800, 2)));
        let plain = Request {
            width: 2900,
            height: 1800,
            scale: 1.0,
        };
        assert_eq!(choose(&modes, plain, CURRENT), Some(mode(2880, 1800, 1)));
    }

    #[test]
    fn offered_modes_one_per_size_largest_first() {
        let fast = Mode {
            refresh: 144.0,
            ..mode(1920, 1080, 1)
        };
        let modes = [
            mode(800, 600, 1),
            mode(1920, 1080, 1),
            fast,
            mode(3840, 2160, 2),
            mode(3840, 2160, 1),
            mode(2048, 1280, 2),
            mode(2560, 1440, 1),
        ];
        let list: Vec<(u32, u32, u32)> = offered(&modes)
            .iter()
            .map(|m| (m.width, m.height, m.scale))
            .collect();
        assert_eq!(list, [(3840, 2160, 1), (2560, 1440, 1), (1920, 1080, 1)]);
    }

    #[test]
    fn hidpi_only_sizes_are_kept_and_odd_sizes_spread() {
        // A size only HiDPI has stays; a common size is offered plain, not twice.
        let list = offered(&[
            mode(7680, 4320, 2),
            mode(5120, 2880, 2),
            mode(2560, 1440, 1),
            mode(1728, 972, 1),
        ]);
        let list: Vec<(u32, u32, u32)> =
            list.iter().map(|m| (m.width, m.height, m.scale)).collect();
        assert_eq!(list, [(7680, 4320, 2), (2560, 1440, 1)]);

        // A laptop panel with no common size: at most MAX_SPREAD, largest and smallest kept.
        let odd: Vec<Mode> = (0..20)
            .map(|i| mode(1100 + i * 40, 700 + i * 25, 1))
            .collect();
        let list = offered(&odd);
        assert_eq!(list.len(), MAX_SPREAD);
        assert_eq!(list.first().map(|m| m.width), Some(1100 + 19 * 40));
        assert_eq!(list.last().map(|m| m.width), Some(1100));
    }

    #[test]
    fn an_offered_mode_is_chosen_exactly() {
        let modes = [
            mode(3840, 2160, 1),
            mode(1920, 1080, 1),
            mode(3840, 2160, 2),
        ];
        let hidpi = Request {
            width: 3840,
            height: 2160,
            scale: 2.0,
        };
        assert_eq!(choose(&modes, hidpi, CURRENT), Some(mode(3840, 2160, 2)));
        let plain = Request {
            width: 1920,
            height: 1080,
            scale: 1.0,
        };
        assert_eq!(choose(&modes, plain, CURRENT), Some(mode(1920, 1080, 1)));
    }

    #[test]
    fn refresh_rate_closest_to_the_current_one() {
        let fast = Mode {
            refresh: 144.0,
            ..mode(1920, 1080, 1)
        };
        let modes = [fast, mode(1920, 1080, 1)];
        let want = Request {
            width: 1920,
            height: 1080,
            scale: 1.0,
        };
        assert_eq!(choose(&modes, want, CURRENT), Some(mode(1920, 1080, 1)));
    }
}
