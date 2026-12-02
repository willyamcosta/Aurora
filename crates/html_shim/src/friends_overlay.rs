//! Steam overlay requests from games on Valve's engine (the headless host).
//!
//! Without steamui there is no Steam overlay to open, so a game's "open
//! profile" or "invite friends" button did nothing. The ISteamFriends object
//! Valve's steamclient.so returns gets a copy of its vtable with the
//! `ActivateGameOverlay*` slots pointing here; they ask Aurora to open its own
//! overlay on that page instead, and the ISteamUtils object says the overlay
//! is enabled, as games check that first. Every other method stays Valve's.

use std::ffi::{CStr, c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicPtr, Ordering};

#[path = "../../steamclient/src/tables.rs"]
#[allow(dead_code)]
mod tables;

/// Itanium vtables keep the offset-to-top and typeinfo just before the
/// address point; RTTI reads them, so the copy keeps them too.
const VTABLE_HEADER: usize = 2;

/// What one overlay call asks Aurora for: the same dialog and target names
/// Aurora's own steamclient sends.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OverlayRequest {
    pub dialog: String,
    pub target: String,
}

/// The interface a version string names, among those we patch.
pub(crate) fn interface_of(version: &str) -> Option<&'static str> {
    if version.starts_with("SteamFriends") {
        Some("ISteamFriends")
    } else if version.starts_with("SteamUtils") {
        Some("ISteamUtils")
    } else {
        None
    }
}

/// The vtable slot of each method we replace, for one interface version.
fn slot(version: &str, method: &str) -> Option<usize> {
    layout(version)?.iter().position(|m| *m == method)
}

fn layout(version: &str) -> Option<&'static [&'static str]> {
    let wanted = interface_of(version)?;
    tables::LAYOUTS.iter().find(|(v, iface, _)| *v == version && *iface == wanted).map(|(_, _, methods)| *methods)
}

fn replacements(version: &str) -> &'static [(&'static str, Slot)] {
    match interface_of(version) {
        Some("ISteamFriends") => &[
            ("ActivateGameOverlay", Slot(overlay_dialog as *const c_void)),
            ("ActivateGameOverlayToUser", Slot(overlay_to_user as *const c_void)),
            ("ActivateGameOverlayToWebPage", Slot(overlay_to_web_page as *const c_void)),
            ("ActivateGameOverlayToStore", Slot(overlay_to_store as *const c_void)),
            ("ActivateGameOverlayInviteDialog", Slot(overlay_invite as *const c_void)),
            ("ActivateGameOverlayInviteDialogConnectString", Slot(overlay_invite_connect as *const c_void)),
        ],
        // Games ask before opening a page in the overlay and use the browser
        // (or nothing) when Valve's engine, which has no overlay, says no.
        Some("ISteamUtils") => &[("IsOverlayEnabled", Slot(overlay_enabled as *const c_void))],
        _ => &[],
    }
}

/// A function pointer for a vtable slot.
struct Slot(*const c_void);
unsafe impl Sync for Slot {}

/// A copy we made: the vtable it came from, how many slots it has, and its
/// address point. Several objects of one class can share one.
struct Copy {
    real: usize,
    len: usize,
    ours: usize,
}

static COPIES: Mutex<Vec<Copy>> = Mutex::new(Vec::new());

/// Point `object`'s vtable at a copy with the overlay calls replaced.
///
/// # Safety
/// `object` must be an ISteamFriends or ISteamUtils of `version` from steamclient.so.
pub(crate) unsafe fn redirect(object: *mut c_void, version: &str) {
    let Some(methods) = layout(version) else { return };
    if object.is_null() {
        return;
    }
    // Read and swap under the lock: two threads asking for the same object
    // must not both start from Valve's table.
    let vptr = unsafe { AtomicPtr::from_ptr(object.cast::<*mut c_void>()) };
    let mut copies = COPIES.lock().unwrap_or_else(|e| e.into_inner());
    let current = vptr.load(Ordering::Acquire) as usize;
    // Already ours: never swap a table a game may be calling through. (Valve
    // answers each interface version with its own adapter class, so one
    // object never needs a second layout.)
    if copies.iter().any(|c| c.ours == current) {
        return;
    }
    let (real, len) = (current, methods.len());
    let ours = match copies.iter().find(|c| c.real == real && c.len == len) {
        Some(c) => c.ours,
        None => {
            let ours = unsafe { patched_copy(real as *const *const c_void, version, len) };
            copies.push(Copy { real, len, ours });
            ours
        }
    };
    vptr.store(ours as *mut c_void, Ordering::Release);
}

/// A leaked copy of `real` (header included) with our slots filled in;
/// returns its address point.
unsafe fn patched_copy(real: *const *const c_void, version: &str, len: usize) -> usize {
    let start = unsafe { real.sub(VTABLE_HEADER) };
    let mut copy: Vec<*const c_void> = (0..VTABLE_HEADER + len).map(|i| unsafe { *start.add(i) }).collect();
    for (method, f) in replacements(version) {
        if let Some(i) = slot(version, method) {
            copy[VTABLE_HEADER + i] = f.0;
        }
    }
    let copy: &'static mut [*const c_void] = Box::leak(copy.into_boxed_slice());
    copy[VTABLE_HEADER..].as_ptr() as usize
}

fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

fn ask(dialog: String, target: String) {
    crate::aurora_ipc::send_overlay(OverlayRequest { dialog, target });
}

unsafe extern "C" fn overlay_dialog(_this: *mut c_void, dialog: *const c_char) {
    ask(text(dialog).to_lowercase(), String::new());
}

unsafe extern "C" fn overlay_to_user(_this: *mut c_void, dialog: *const c_char, user: u64) {
    ask(format!("user:{}", text(dialog).to_lowercase()), user.to_string());
}

unsafe extern "C" fn overlay_to_web_page(_this: *mut c_void, url: *const c_char) {
    ask("url".into(), text(url));
}

unsafe extern "C" fn overlay_to_store(_this: *mut c_void, app: u32) {
    ask("url".into(), format!("https://store.steampowered.com/app/{app}/"));
}

unsafe extern "C" fn overlay_invite(_this: *mut c_void, lobby: u64) {
    ask("invite".into(), lobby.to_string());
}

unsafe extern "C" fn overlay_invite_connect(_this: *mut c_void, connect: *const c_char) {
    ask("invite_connect".into(), text(connect));
}

/// Only games Aurora started with its overlay get these tables.
unsafe extern "C" fn overlay_enabled(_this: *mut c_void) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" fn untouched(_this: *mut c_void) -> u32 {
        7
    }

    /// A stand-in for Valve's object: a vtable (with its RTTI header) for
    /// `version`, every slot pointing at `untouched`.
    fn fake_object(version: &str) -> (Box<*const *const c_void>, Vec<*const c_void>) {
        let len = layout(version).unwrap().len();
        let mut vt = vec![std::ptr::null::<c_void>(); VTABLE_HEADER + len];
        vt[1] = 0x1234 as *const c_void;
        for e in vt.iter_mut().skip(VTABLE_HEADER) {
            *e = untouched as *const c_void;
        }
        let object = Box::new(vt[VTABLE_HEADER..].as_ptr());
        (object, vt)
    }

    #[test]
    fn overlay_slots_match_the_sdk_layouts() {
        assert_eq!(slot("SteamFriends017", "ActivateGameOverlayToUser"), Some(29));
        assert_eq!(slot("SteamFriends018", "ActivateGameOverlayToUser"), Some(28));
        assert_eq!(slot("SteamFriends015", "ActivateGameOverlayInviteDialogConnectString"), None);
    }

    #[test]
    fn a_redirected_object_sends_overlay_calls_to_aurora_and_keeps_the_rest() {
        crate::aurora_ipc::record_for_tests();
        let (mut object, _vt) = fake_object("SteamFriends017");
        let obj = (&mut *object) as *mut *const *const c_void as *mut c_void;
        unsafe { redirect(obj, "SteamFriends017") };
        unsafe { redirect(obj, "SteamFriends017") };
        let vt = *object;
        let rtti = unsafe { *vt.sub(1) };
        assert_eq!(rtti as usize, 0x1234, "typeinfo kept");
        let first: extern "C" fn(*mut c_void) -> u32 = unsafe { std::mem::transmute(*vt) };
        assert_eq!(first(obj), 7, "other methods stay Valve's");
        let to_user: unsafe extern "C" fn(*mut c_void, *const c_char, u64) = unsafe { std::mem::transmute(*vt.add(29)) };
        unsafe { to_user(obj, c"SteamID".as_ptr(), 76561197960265729) };
        let sent = crate::aurora_ipc::recorded();
        assert!(sent.contains(&OverlayRequest { dialog: "user:steamid".into(), target: "76561197960265729".into() }));
    }

    #[test]
    fn valves_utils_say_the_overlay_is_enabled() {
        let (mut object, _vt) = fake_object("SteamUtils010");
        let obj = (&mut *object) as *mut *const *const c_void as *mut c_void;
        unsafe { redirect(obj, "SteamUtils010") };
        let vt = *object;
        let at = slot("SteamUtils010", "IsOverlayEnabled").unwrap();
        let enabled: unsafe extern "C" fn(*mut c_void) -> bool = unsafe { std::mem::transmute(*vt.add(at)) };
        assert!(unsafe { enabled(obj) });
        let first: extern "C" fn(*mut c_void) -> u32 = unsafe { std::mem::transmute(*vt) };
        assert_eq!(first(obj), 7, "other methods stay Valve's");
    }

    #[test]
    fn a_redirected_object_is_never_swapped_again() {
        let (mut object, _vt) = fake_object("SteamFriends017");
        let obj = (&mut *object) as *mut *const *const c_void as *mut c_void;
        unsafe { redirect(obj, "SteamFriends017") };
        let first = *object;
        unsafe { redirect(obj, "SteamFriends015") };
        unsafe { redirect(obj, "SteamFriends017") };
        assert_eq!(*object, first);
    }
}
