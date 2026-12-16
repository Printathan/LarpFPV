//! What people say (PLAY_PED_AMBIENT_SPEECH_NATIVE): the lines tried, in order, and the request
//! block the game reads. No game calls here, so it is tested on the host.

/// Lines by context hash. A voice without a context stays silent, so each list is tried in order
/// until one plays. Only BUMP is known from the game's own scripts; the first SHOCK and ANGRY
/// lines are GTA V names, the others were heard from street people in other mods.
pub static SHOCK: &[u32] = &[
    0xb97e_0bc9, // GENERIC_SHOCKED_HIGH
    0xd8a9_9553, // "oh man"
];
pub static ANGRY: &[u32] = &[
    0x5b6c_6d51, // GENERIC_CURSE_HIGH
    0x26ee_6cfc, // angry muttering
    0xe49e_566b, // angry muttering
    0xd24f_f087, // angry muttering
    0xa2bf_3ad2, // insult
];
pub static BUMP: &[u32] = &[0x9912_b1f5]; // BUMP

/// SPEECH_PARAMS_BEAT.
const PARAMS: u32 = 0xa7d9_38a5;
/// The two words other mods set differently (+0x24: 1 or 4, +0x48: 1 or 0).
const AT_24: u32 = 1;
const AT_48: u32 = 1;

/// The 0x80-byte request the handler reads, on the caller's stack for the call only.
#[repr(C, align(8))]
pub struct Block(pub [u32; 32]);

/// The request for context `ctx` in the person's own voice: +0x10 context, +0x14 voice (0: own),
/// +0x18 variation (-1: any), +0x1C params, +0x24, +0x28 2, +0x3C 2, +0x40 2, bytes +0x44..0x46
/// 1, +0x48; zero elsewhere.
pub fn block(ctx: u32) -> Block {
    let mut b = Block([0; 32]);
    for (off, v) in [(0x10, ctx), (0x18, u32::MAX), (0x1c, PARAMS), (0x24, AT_24), (0x28, 2), (0x3c, 2), (0x40, 2), (0x44, 0x0001_0101), (0x48, AT_48)] {
        b.0[off / 4] = v;
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_holds_the_documented_words_only() {
        let b = block(0x9912_b1f5);
        assert_eq!(core::mem::size_of::<Block>(), 0x80);
        assert_eq!(core::mem::align_of::<Block>(), 8);
        let bytes = b.0.map(u32::to_le_bytes);
        let mut want = [0u8; 0x80];
        for (off, v) in [(0x10, 0x9912_b1f5u32), (0x18, 0xffff_ffff), (0x1c, 0xa7d9_38a5), (0x24, AT_24), (0x28, 2), (0x3c, 2), (0x40, 2), (0x48, AT_48)] {
            want[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        want[0x44..0x47].copy_from_slice(&[1, 1, 1]);
        assert_eq!(bytes.as_flattened(), &want[..]);
    }

    #[test]
    fn named_lines_are_joaat_of_the_names() {
        fn joaat(s: &str) -> u32 {
            let mut h = 0u32;
            for b in s.bytes() {
                h = h.wrapping_add(b.to_ascii_lowercase() as u32);
                h = h.wrapping_add(h << 10);
                h ^= h >> 6;
            }
            h = h.wrapping_add(h << 3);
            h ^= h >> 11;
            h.wrapping_add(h << 15)
        }
        assert_eq!(joaat("GENERIC_SHOCKED_HIGH"), SHOCK[0]);
        assert_eq!(joaat("GENERIC_CURSE_HIGH"), ANGRY[0]);
        assert_eq!(joaat("BUMP"), BUMP[0]);
        assert_eq!(joaat("SPEECH_PARAMS_BEAT"), PARAMS);
        assert!([SHOCK, ANGRY, BUMP].iter().all(|l| !l.is_empty() && l.len() <= u8::MAX as usize));
    }
}
