//! PengVIn 1.4 doesn't identify the device behind a title pad. A radio and
//! an Xbox pad can have identical vendor tags, and their slots can change.
//! Never forward an anonymous sample, even for one poll at hotplug. Fill
//! connected seats from libfpv's ordinary SDL gamepads, once per poll.
use super::{input, pad_block, Pad};
use std::sync::Mutex;

// Mirrors PengvinPads in the bundled Linux libfpv. SDL stays on its own
// thread. An empty snapshot is safe before the first poll and on teardown.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SdlPad {
    buttons: u32,
    axes: [f32; 6],
}

#[repr(C)]
#[derive(Default)]
pub(super) struct Snapshot {
    count: u32,
    excluded: u32,
    pads: [SdlPad; 4],
}

pub(super) type Read = unsafe extern "C" fn(*mut Snapshot, usize) -> i32;

impl SdlPad {
    fn title(self) -> Pad {
        // SDL_GamepadButton order. Guide and extended buttons are host-only.
        const BUTTONS: [u32; 15] = [
            input::PAD_A,
            input::PAD_B,
            input::PAD_X,
            input::PAD_Y,
            input::PAD_VIEW,
            0,
            input::PAD_MENU,
            input::PAD_LEFT_THUMB,
            input::PAD_RIGHT_THUMB,
            input::PAD_LEFT_SHOULDER,
            input::PAD_RIGHT_SHOULDER,
            input::PAD_DPAD_UP,
            input::PAD_DPAD_DOWN,
            input::PAD_DPAD_LEFT,
            input::PAD_DPAD_RIGHT,
        ];
        let mut buttons = 0;
        for (bit, mask) in BUTTONS.into_iter().enumerate() {
            if self.buttons & (1 << bit) != 0 {
                buttons |= mask;
            }
        }
        let [lx, ly, rx, ry, lt, rt] = self.axes;
        Pad {
            buttons,
            left_x: lx,
            left_y: -ly,
            right_x: rx,
            right_y: -ry,
            left_trigger: lt.clamp(0.0, 1.0),
            right_trigger: rt.clamp(0.0, 1.0),
        }
    }
}

#[derive(Default)]
struct Poll {
    last_slot: u32,
    next: usize,
    snapshot: Snapshot,
}

#[derive(Default)]
pub(super) struct Router(Mutex<Poll>);

impl Router {
    pub(super) fn route(&self, read: Read, slot: u32, connected: bool, pad: &mut Pad) -> u32 {
        let mut poll = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // The host visits physical slots in ascending order, including
        // disconnected seats. A gap must not swallow an ordinary pad.
        if slot <= poll.last_slot {
            poll.next = 0;
        }
        poll.last_slot = slot;
        if !connected {
            return 0;
        }
        if poll.next == 0 {
            let mut snapshot = Snapshot::default();
            // SAFETY: symbol from our co-packaged libfpv, size checked by the callee.
            if unsafe { read(&mut snapshot, std::mem::size_of::<Snapshot>()) } != 1 {
                snapshot = Snapshot::default();
            }
            poll.snapshot = snapshot;
        }
        let index = poll.next;
        poll.next += 1;
        if index >= poll.snapshot.count as usize || index >= poll.snapshot.pads.len() {
            *pad = Pad::default();
            return u32::MAX;
        }
        *pad = poll.snapshot.pads[index].title();
        pad_block::filter(pad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn mixed(out: *mut Snapshot, size: usize) -> i32 {
        if size != 120 {
            return 0;
        }
        let out = unsafe { &mut *out };
        out.excluded = 1;
        out.count = 1;
        out.pads[0] = SdlPad {
            buttons: 1 | (1 << 5) | (1 << 6) | (1 << 14),
            axes: [0.125, 0.25, -0.5, -0.75, 0.5, 1.0],
        };
        1
    }
    unsafe extern "C" fn unavailable(_: *mut Snapshot, _: usize) -> i32 {
        0
    }
    fn anonymous() -> Pad {
        Pad {
            buttons: u32::MAX,
            left_x: -1.0,
            right_y: -1.0,
            left_trigger: 1.0,
            ..Pad::default()
        }
    }

    #[test]
    fn mixed_devices_reseat_without_leaking_radio_or_duplicating_pad() {
        let router = Router::default();
        for first in [0, 2, 1, 0] {
            for slot in 0..4 {
                let mut pad = anonymous();
                let mask = router.route(mixed, slot, slot >= first, &mut pad);
                if slot < first {
                    assert_eq!(mask, 0);
                } else if slot == first {
                    assert_eq!(mask, 0);
                    assert_eq!(
                        pad,
                        Pad {
                            buttons: input::PAD_A | input::PAD_MENU | input::PAD_DPAD_RIGHT,
                            left_x: 0.125,
                            left_y: -0.25,
                            right_x: -0.5,
                            right_y: 0.75,
                            left_trigger: 0.5,
                            right_trigger: 1.0,
                        }
                    );
                } else {
                    assert_eq!(mask, u32::MAX);
                    assert_eq!(pad, Pad::default());
                }
            }
        }
    }

    #[test]
    fn no_snapshot_never_passes_through_even_menu_or_previous_pad() {
        let router = Router::default();
        let mut pad = anonymous();
        assert_eq!(router.route(unavailable, 0, true, &mut pad), u32::MAX);
        assert_eq!(router.route(mixed, 0, true, &mut pad), 0);
        assert_ne!(pad, Pad::default());
        assert_eq!(router.route(unavailable, 0, true, &mut pad), u32::MAX);
        assert_eq!(pad, Pad::default());
    }
}
