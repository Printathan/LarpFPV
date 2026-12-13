pub const CACHE: &str = r"Printathan\QuadCache\1021-v1";
pub fn checksum(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(2166136261u32, |v, &b| (v ^ b as u32).wrapping_mul(16777619))
}
pub const FILES: [(&str, u64, u32, usize, u32); 5] = [
    (
        "lfpv5_frame.zdr",
        0x588dc89e607718f0,
        0xd73237cf,
        1210976,
        0x2a654752,
    ),
    (
        "lfpv5_rotor_a.zdr",
        0x95fa77a5df096321,
        0x75436b36,
        162400,
        0xd6ed59f7,
    ),
    (
        "lfpv5_rotor_b.zdr",
        0x5ba3f0e0b8acb6ae,
        0xa2fdc6aa,
        162400,
        0x8333c4a,
    ),
    (
        "lfpv5_static.zdr",
        0x6e341e15cabcd0f6,
        0x3fa5f0e6,
        1538656,
        0x35ec95e2,
    ),
    (
        "lfpv5_pack.ztyp",
        0x3f97f424e74003d7,
        0x9172bf3a,
        851984,
        0xb7ba1464,
    ),
];
