//! Scripted pilot holds. Only use the verified Xbox command layouts from
//! Z-ROX's home thread. No skeleton writes and no task-list resets.
use crate::gear::checked;
use zrox::commands::Args;
use zrox::{Game, ScriptHandle, Vec3};

// Build 1.0.2.1. Hashes, slot counts and handler RVAs checked against
// ragetools/vi-natives and the local Z-ROX command index.
const HAND: (u64, usize) = (0xbf17_94b1_e83f_8039, 0x04bc_bf70);
const PLAY: (u64, usize) = (0xb818_030e_885e_113a, 0x044c_15b0);
const STOP: (u64, usize) = (0x2bf1_5ff5_6800_c95e, 0x044c_41a0);
const PLAYING: (u64, usize) = (0x593b_6eb7_211b_62a3, 0x03c0_e3e0);
pub const LEFT: u32 = 0x3331_f5d7;
pub const RIGHT: u32 = crate::gear::PH_R_HAND;
pub const JASON: u64 = 0xfbf1_dae4_1545_b75d;
pub const LUCIA: u64 = 0x6b13_b6b4_3f95_9856;
const IK: (u64, usize) = (0x9031_1326_3cd8_863e, 0x04bd_7220);
pub const LENGTH_MS: u32 = 60_000;
const PHASE: (u64, usize) = (0x61d7_758c_9d8a_dfc7, 0x03c0_9840);
const GRAVITY: (u64, usize) = (0x5ef7_c058_f312_48d7, 0x03c1_3b20);
const COLLISION: (u64, usize) = (0xf6ba_c473_0990_7df6, 0x03c1_34d0);

// Apply only to our gear. Dynamic objects can push the pilot or fall.
pub fn prepare_prop(game: &Game<'_>, radio: ScriptHandle) -> bool {
    if radio.is_none() || !checked(game, GRAVITY) || !checked(game, COLLISION) {
        return false;
    }
    let mut args = Args::new();
    args.handle(radio).bool(false);
    // SAFETY: verified 1.0.2.1 SET_ENTITY_HAS_GRAVITY(handle, bool).
    if unsafe { game.call_by_hash(GRAVITY.0, &args, 0) }.is_none() {
        return false;
    }
    args.bool(false).bool(false);
    // SAFETY: verified SET_ENTITY_COLLISION(handle, bool, bool, bool).
    unsafe { game.call_by_hash(COLLISION.0, &args, 0) }.is_some()
}

pub fn supported(game: &Game<'_>) -> bool {
    [HAND, PLAY, STOP, PLAYING]
        .into_iter()
        .all(|cmd| checked(game, cmd))
}
/// Only query tags that resolved for this session's exact player.
pub fn joint(game: &Game<'_>, ped: ScriptHandle, tag: u32, offset: Vec3) -> Option<Vec3> {
    if !checked(game, HAND) {
        return None;
    }
    let mut args = Args::new();
    args.handle(ped).u32(tag).vec3(offset);
    // SAFETY: ped handle, bone tag, local offset (5 slots), vector out.
    unsafe { game.call_by_hash(HAND.0, &args, 2) }
        .map(|r| r.vec3())
        .filter(|p| p.is_finite())
}
pub fn hands(game: &Game<'_>, ped: ScriptHandle) -> Option<[Vec3; 2]> {
    pair_coords(game, ped, [LEFT, RIGHT])
}
pub fn pair_coords(game: &Game<'_>, ped: ScriptHandle, [l, r]: [u32; 2]) -> Option<[Vec3; 2]> {
    Some([
        joint(game, ped, l, Vec3::ZERO)?,
        joint(game, ped, r, Vec3::ZERO)?,
    ])
}
pub fn resolve_pair(game: &Game<'_>, ped: ScriptHandle, l: &str, r: &str) -> Option<[u32; 2]> {
    let tags = [zrox_rt::hash::joaat(l), zrox_rt::hash::joaat(r)];
    let a = crate::gear::bone_index(game, ped, tags[0])?;
    let b = crate::gear::bone_index(game, ped, tags[1])?;
    (a >= 0 && b >= 0 && a != b).then_some(tags)
}
/// Use the live radio as the target entity for one update. All offsets
/// are local to the housing. Leave wrist rotations to the clip.
pub fn hand_contacts(
    game: &Game<'_>,
    ped: ScriptHandle,
    radio: ScriptHandle,
    recovering: bool,
    points: [Vec3; 2],
) -> bool {
    if ped.is_none()
        || radio.is_none()
        || !checked(game, IK)
        || points.iter().any(|p| !p.is_finite() || p.length() > 0.16)
    {
        return false;
    }
    for (arm, goal) in [3, 4].into_iter().zip(points) {
        let mut args = Args::new();
        // Keep the same point helper through an interruption. Switching
        // pivots while blending pulled both hands away from the grips.
        args.handle(ped)
            .i32(arm)
            .handle(radio)
            .i32(-1)
            .vec3(goal)
            .i32(2)
            .i32(if recovering { 50 } else { 150 })
            .i32(150);
        // SAFETY: Live player, verified 1.0.2.1 handler and eleven argument
        // slots. The two targets were range-checked before either call.
        if unsafe { game.call_by_hash(IK.0, &args, 0) }.is_none() {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    pub dict: u32,
    pub name: u32,
}
pub fn choose(model: u64, choice: u64) -> Option<Clip> {
    let who = match model {
        JASON => 0,
        LUCIA => 1,
        _ => return None,
    };
    let dict = match choice {
        1 => [0xb4f0_0caf, 0x70dc_00f2][who],
        2 => [0xcdf3_fff3, 0x4d4c_1a79][who],
        3 => [0x436c_d126, 0xa1ec_8977][who],
        4 => {
            return Some(Clip {
                dict: 0xef08_a1c6,
                name: 0x3ec6_3b58,
            })
        }
        _ => return None,
    };
    Some(Clip {
        dict,
        name: 0x44e2_1c90,
    })
}

// PLAY_ENTITY_SCRIPTED_ANIM takes one aligned descriptor (layout also used
// by ViceNET). Keep both flags regions zero. No permanent looping, position
// overrides, secondary tasks or additional hand animation.
#[repr(C, align(16))]
struct Hold([u32; 36]);
const _: () = assert!(core::mem::size_of::<Hold>() == 0x90);
impl Clip {
    pub fn phase(self, game: &Game<'_>, ped: ScriptHandle) -> Option<f32> {
        if !checked(game, PHASE) {
            return None;
        }
        let mut args = Args::new();
        args.handle(ped).u32(self.dict).u32(self.name);
        // SAFETY: 2-slot entity, two name hashes, one float result.
        unsafe { game.call_by_hash(PHASE.0, &args, 1) }
            .map(|r| r.f32())
            .filter(|v| v.is_finite())
    }
    pub fn playing(self, game: &Game<'_>, ped: ScriptHandle) -> bool {
        if !checked(game, PLAYING) {
            return false;
        }
        let mut args = Args::new();
        args.handle(ped).u32(self.dict).u32(self.name).i32(3);
        // SAFETY: 2-slot entity, dictionary, clip, task selector. One bool.
        unsafe { game.call_by_hash(PLAYING.0, &args, 1) }.is_some_and(|r| r.bool())
    }
    pub fn start(self, game: &Game<'_>, ped: ScriptHandle) -> bool {
        if !checked(game, PLAY) || !checked(game, STOP) {
            return false;
        }
        let mut block = Hold([0; 36]);
        block.0[2] = self.dict;
        block.0[3] = self.name;
        // First trial passed the target at 2.56 s of the requested 6 s blend.
        // Test that partial weight with a shorter entry. The logged playback
        // phase distinguishes clip progression from raising the arms.
        block.0[5] = 0.001f32.to_bits();
        block.0[6] = (2.56f32 / 6.0).to_bits();
        block.0[8] = 0.60f32.to_bits();
        block.0[9] = (-6.0f32).to_bits();
        block.0[10] = LENGTH_MS;
        let mut args = Args::new();
        args.handle(ped).ptr(&mut block as *mut Hold);
        // SAFETY: valid live handle, aligned script task descriptor read synchronously.
        unsafe { game.call_by_hash(PLAY.0, &args, 0) }.is_some()
    }
    pub fn stop(self, game: &Game<'_>, ped: ScriptHandle) {
        if !checked(game, STOP) {
            return;
        }
        let mut args = Args::new();
        args.handle(ped).u32(self.dict).u32(self.name).f32(-6.0);
        // SAFETY: exact entity, dictionary, clip and blend-out. No other tasks.
        let _ = unsafe { game.call_by_hash(STOP.0, &args, 0) };
    }
}
