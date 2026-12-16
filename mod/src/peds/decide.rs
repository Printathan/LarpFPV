//! What may start on one person this tick, from plain values peds.rs has already read, and each
//! person's own way to react. No game calls here, so it is tested on the host.

/// A People extras task peds.rs holds for a person (npc.rs starts it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Cower,
    HandsUp,
    Film,
}

/// A person's own way, fixed by its address: at a close pass Cower (25 %), HandsUp (15 %) or step
/// away (None); and whether it films a slow drone (30 %).
pub fn style(addr: usize) -> (Option<Held>, bool) {
    let h = ((addr >> 4) as u32).wrapping_mul(0x9e37_79b1);
    let way = match h >> 24 {
        0..64 => Some(Held::Cower),
        64..102 => Some(Held::HandsUp),
        _ => None,
    };
    (way, (h >> 16) & 0xff < 77)
}

/// One person this tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Case {
    /// People extras is on (NPC reactions are, or peds.rs would not ask).
    pub extras: bool,
    /// The person's way at a close pass (style, with its toml key), and whether they would film
    /// the drone now (style, toml key, distance and speed).
    pub way: Option<Held>,
    pub films: bool,
    /// A reason to run out of the area that applies now.
    pub escape: bool,
    /// Upstream's route (step away, escape) or a People extras task holds the person.
    pub walking: bool,
    pub held: bool,
    /// Nothing else has the person (no route, task, fall or shove pending) and they stand.
    pub free: bool,
    /// A close pass, and the person may step away again; at a run.
    pub close: bool,
    pub walk_due: bool,
    pub run: bool,
    /// The drone is in look range, the look is due and a sight probe is left.
    pub look: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Escape,
    StepAway { run: bool },
    /// A look: turn to the drone, if it is in sight.
    TurnTo,
    /// A People extras task instead of stepping away (Cower, HandsUp) or of a look (Film, if in
    /// sight).
    Hold(Held),
}

/// Escape first (it calls off ours), then nothing for someone already held; a close pass, then a
/// look. Ours only on a free person with People extras on; otherwise upstream's choice.
pub fn decide(c: &Case) -> Choice {
    if c.escape {
        return Choice::Escape;
    }
    if c.walking || c.held {
        return Choice::Nothing;
    }
    let ours = c.extras && c.free;
    if c.close && c.walk_due {
        return match c.way.filter(|_| ours) {
            Some(w) => Choice::Hold(w),
            None => Choice::StepAway { run: c.run },
        };
    }
    if c.look {
        return if ours && c.films { Choice::Hold(Held::Film) } else { Choice::TurnTo };
    }
    Choice::Nothing
}

/// People extras going Off: its held task is dropped and handed back to be called off.
pub fn drop_for_rows<T>(held: &mut Option<(T, u64, Held)>, extras: bool) -> Option<T> {
    if extras {
        return None;
    }
    held.take().map(|(task, _, _)| task)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addresses() -> impl Iterator<Item = usize> {
        (0..10_000usize).map(|k| 0x7ff6_4000_0000 + k * 0x5a0)
    }

    #[test]
    fn style_shares_and_stays_the_same() {
        let (mut cower, mut hands, mut film) = (0, 0, 0);
        for a in addresses() {
            let s = style(a);
            assert_eq!(s, style(a));
            match s.0 {
                Some(Held::Cower) => cower += 1,
                Some(Held::HandsUp) => hands += 1,
                _ => {}
            }
            film += s.1 as u32;
        }
        assert!((2300..2700).contains(&cower), "cower {cower}");
        assert!((1300..1700).contains(&hands), "hands up {hands}");
        assert!((2700..3300).contains(&film), "film {film}");
    }

    fn free(extras: bool) -> Case {
        Case { extras, way: Some(Held::Cower), films: true, free: true, ..Case::default() }
    }

    #[test]
    fn escape_wins_over_held() {
        let c = Case { escape: true, held: true, close: true, walk_due: true, ..free(true) };
        assert_eq!(decide(&c), Choice::Escape);
    }

    #[test]
    fn walking_or_held_blocks_ours_and_upstreams() {
        for (walking, held) in [(true, false), (false, true)] {
            let c = Case { walking, held, close: true, walk_due: true, look: true, ..free(true) };
            assert_eq!(decide(&c), Choice::Nothing);
        }
    }

    #[test]
    fn extras_off_is_upstream() {
        let pass = Case { close: true, walk_due: true, run: true, ..free(false) };
        assert_eq!(decide(&pass), Choice::StepAway { run: true });
        let look = Case { look: true, ..free(false) };
        assert_eq!(decide(&look), Choice::TurnTo);
        assert_eq!(decide(&free(false)), Choice::Nothing);
    }

    #[test]
    fn extras_on_takes_the_persons_way() {
        let pass = Case { close: true, walk_due: true, ..free(true) };
        assert_eq!(decide(&pass), Choice::Hold(Held::Cower));
        let hands = Case { way: Some(Held::HandsUp), ..pass };
        assert_eq!(decide(&hands), Choice::Hold(Held::HandsUp));
        let steps = Case { way: None, ..pass };
        assert_eq!(decide(&steps), Choice::StepAway { run: false });
        let look = Case { look: true, ..free(true) };
        assert_eq!(decide(&look), Choice::Hold(Held::Film));
        let looks = Case { films: false, ..look };
        assert_eq!(decide(&looks), Choice::TurnTo);
    }

    #[test]
    fn someone_not_free_gets_upstreams_choice() {
        let pass = Case { close: true, walk_due: true, free: false, ..free(true) };
        assert_eq!(decide(&pass), Choice::StepAway { run: false });
        let look = Case { look: true, free: false, ..free(true) };
        assert_eq!(decide(&look), Choice::TurnTo);
    }

    #[test]
    fn cooldowns_not_due_give_nothing() {
        let pass = Case { close: true, walk_due: false, ..free(true) };
        assert_eq!(decide(&pass), Choice::Nothing);
        let look = Case { close: true, walk_due: false, look: true, ..free(true) };
        assert_eq!(decide(&look), Choice::Hold(Held::Film));
    }

    #[test]
    fn extras_off_drops_its_holds() {
        let mut held = Some((7u32, 100, Held::Film));
        assert_eq!(drop_for_rows(&mut held, true), None);
        assert!(held.is_some());
        assert_eq!(drop_for_rows(&mut held, false), Some(7));
        assert!(held.is_none());
        assert_eq!(drop_for_rows::<u32>(&mut None, false), None);
    }
}
