//! What may start on one person this tick, from plain values peds.rs has already read, and each
//! person's own way to react. No game calls here, so it is tested on the host.

/// A task peds.rs holds for a person: People extras' (npc.rs starts it) or a game reaction
/// (react.rs); a flinch (react.rs) has no task and is held for its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Cower,
    HandsUp,
    Film,
    React(Kind, Form),
    Flinch,
}

/// The game's own reactions (TASK_REACT), by the joaat hash of their names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Curious,
    Scared,
    Panic,
    Angry,
}

impl Kind {
    pub fn hash(self) -> u32 {
        match self {
            Kind::Curious => 0x95fc_a283, // default_curious
            Kind::Scared => 0x8abf_53ae,  // default_scared
            Kind::Panic => 0x6076_7746,   // default_panic
            Kind::Angry => 0x502d_5ce1,   // default_angry
        }
    }
}

/// What a reaction is aimed at: the stand-in (it follows the drone) or where the drone was at the
/// call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    StandIn,
    Coords,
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
    /// Game reactions are on, with the form a reaction would take now (None: off, or no form left).
    pub game: Option<Form>,
    /// The person's way at a close pass (style, with its toml key), and whether they would film
    /// the drone now (style, toml key, distance and speed).
    pub way: Option<Held>,
    pub films: bool,
    /// A reason to run out of the area that applies now.
    pub escape: bool,
    /// Upstream's route (step away, escape) or one of our tasks holds the person; or they were
    /// knocked over and get angry once up.
    pub walking: bool,
    pub held: bool,
    pub angry: bool,
    /// Nothing else has the person (no route, task, fall, shove or anger pending) and they stand.
    pub free: bool,
    /// A person (no animal), not armed and not already fleeing (npc.rs's test): game reactions are
    /// for them only.
    pub fit: bool,
    /// A close pass, and the person may step away again; passing faster than 6 m/s; a drone of
    /// 5" or larger (upstream runs from those).
    pub close: bool,
    pub walk_due: bool,
    pub fast: bool,
    pub large: bool,
    /// The drone is in look range, the look is due and a sight probe is left.
    pub look: bool,
    /// Game reactions: the drone just missed the person at speed, and they may flinch now.
    pub flinch: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Escape,
    StepAway { run: bool },
    /// A look: turn to the drone, if it is in sight.
    TurnTo,
    /// One of our tasks instead of stepping away (Cower, HandsUp; a scared or panicked reaction at
    /// a fast pass) or of a look (Film, a curious reaction; if in sight); a flinch at a near miss.
    Hold(Held),
}

/// Escape first (it calls off ours), then nothing for someone walking; a flinch, then nothing for
/// someone already held or about to get angry; a close pass, then a look. Ours only on a free
/// person (game reactions and the flinch only on a fit one), People extras before game reactions;
/// otherwise upstream's choice.
pub fn decide(c: &Case) -> Choice {
    if c.escape {
        return Choice::Escape;
    }
    if c.walking {
        return Choice::Nothing;
    }
    if c.flinch && c.free && c.fit {
        return Choice::Hold(Held::Flinch);
    }
    if c.held || c.angry {
        return Choice::Nothing;
    }
    let extras = c.extras && c.free;
    let game = c.game.filter(|_| c.free && c.fit);
    if c.close && c.walk_due {
        if let Some(w) = c.way.filter(|_| extras) {
            return Choice::Hold(w);
        }
        if let Some(f) = game.filter(|_| c.fast) {
            return Choice::Hold(Held::React(if c.large { Kind::Panic } else { Kind::Scared }, f));
        }
        return Choice::StepAway { run: c.large && c.fast };
    }
    if c.look {
        if extras && c.films {
            return Choice::Hold(Held::Film);
        }
        return game.map_or(Choice::TurnTo, |f| Choice::Hold(Held::React(Kind::Curious, f)));
    }
    Choice::Nothing
}

/// A form is not tried again this session once reactions at it end at once on this many people in
/// a row, none at it running in between.
pub const FORM_FAILS: usize = 3;

/// The people whose reactions at one form ended at once since one at it last ran (0: none yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Streak([usize; FORM_FAILS]);

impl Streak {
    pub const NEW: Streak = Streak([0; FORM_FAILS]);

    /// A reaction on the person at `addr` ended at once: whether FORM_FAILS different people's have.
    pub fn ended(&mut self, addr: usize) -> bool {
        if let Some(k) = self.0.iter().position(|&a| a == 0 || a == addr) {
            self.0[k] = addr;
        }
        !self.0.contains(&0)
    }

    /// A reaction at the form ran: start over.
    pub fn ran(&mut self) {
        *self = Self::NEW;
    }
}

/// A row going Off: its held task is dropped and handed back to be called off (People extras:
/// Cower, HandsUp, Film; game reactions: React, Flinch), and game reactions Off drops pending anger
/// and speech.
pub fn drop_for_rows<T, A, S>(held: &mut Option<(T, u64, Held)>, angry: &mut Option<A>, speech: &mut Option<S>, extras: bool, game: bool) -> Option<T> {
    if !game {
        *angry = None;
        *speech = None;
    }
    let on = |w: &Held| if matches!(w, Held::React(..) | Held::Flinch) { game } else { extras };
    held.take_if(|(_, _, w)| !on(w)).map(|(task, _, _)| task)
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
        let pass = Case { close: true, walk_due: true, fast: true, large: true, ..free(false) };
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
        assert_eq!(drop_for_rows(&mut held, &mut None::<u8>, &mut None::<u8>, true, false), None);
        assert!(held.is_some());
        assert_eq!(drop_for_rows(&mut held, &mut None::<u8>, &mut None::<u8>, false, true), Some(7));
        assert!(held.is_none());
        assert_eq!(drop_for_rows::<u32, u8, u8>(&mut None, &mut None, &mut None, false, false), None);
    }

    const REACT: Held = Held::React(Kind::Curious, Form::StandIn);

    #[test]
    fn game_off_drops_reactions_anger_and_speech_only() {
        let (mut held, mut angry, mut speech) = (Some((7u32, 100, REACT)), Some(1u8), Some(2u8));
        assert_eq!(drop_for_rows(&mut held, &mut angry, &mut speech, false, true), None);
        assert!(held.is_some() && angry.is_some() && speech.is_some());
        assert_eq!(drop_for_rows(&mut held, &mut angry, &mut speech, true, false), Some(7));
        assert!(held.is_none() && angry.is_none() && speech.is_none());
        let mut film = Some((8u32, 100, Held::Film));
        let (mut angry, mut speech) = (Some(1u8), Some(2u8));
        assert_eq!(drop_for_rows(&mut film, &mut angry, &mut speech, true, false), None);
        assert!(film.is_some() && angry.is_none() && speech.is_none());
        let mut flinch = Some((None::<u32>, 100, Held::Flinch));
        assert_eq!(drop_for_rows(&mut flinch, &mut None::<u8>, &mut None::<u8>, false, true), None);
        assert!(flinch.is_some());
        assert_eq!(drop_for_rows(&mut flinch, &mut None::<u8>, &mut None::<u8>, true, false), Some(None));
        assert!(flinch.is_none());
    }

    fn game(form: Option<Form>) -> Case {
        Case { game: form, way: None, films: false, free: true, fit: true, ..Case::default() }
    }

    #[test]
    fn game_on_reacts_in_place_of_upstream() {
        let on = game(Some(Form::Coords));
        let look = Case { look: true, ..on };
        assert_eq!(decide(&look), Choice::Hold(Held::React(Kind::Curious, Form::Coords)));
        let fast = Case { close: true, walk_due: true, fast: true, ..on };
        assert_eq!(decide(&fast), Choice::Hold(Held::React(Kind::Scared, Form::Coords)));
        let big = Case { large: true, ..fast };
        assert_eq!(decide(&big), Choice::Hold(Held::React(Kind::Panic, Form::Coords)));
        // A slow pass is upstream's step-away.
        let slow = Case { fast: false, ..fast };
        assert_eq!(decide(&slow), Choice::StepAway { run: false });
        // Someone not free gets upstream's choice.
        assert_eq!(decide(&Case { free: false, ..look }), Choice::TurnTo);
        assert_eq!(decide(&Case { free: false, ..big }), Choice::StepAway { run: true });
    }

    #[test]
    fn game_off_or_no_form_is_upstream() {
        let look = Case { look: true, ..game(None) };
        assert_eq!(decide(&look), Choice::TurnTo);
        let fast = Case { close: true, walk_due: true, fast: true, large: true, ..game(None) };
        assert_eq!(decide(&fast), Choice::StepAway { run: true });
    }

    #[test]
    fn extras_come_before_game_reactions() {
        let both = Case { extras: true, way: Some(Held::HandsUp), films: true, ..game(Some(Form::StandIn)) };
        let pass = Case { close: true, walk_due: true, fast: true, ..both };
        assert_eq!(decide(&pass), Choice::Hold(Held::HandsUp));
        assert_eq!(decide(&Case { look: true, ..both }), Choice::Hold(Held::Film));
        // A person whose way is to step away reacts the game's way.
        assert_eq!(decide(&Case { way: None, ..pass }), Choice::Hold(Held::React(Kind::Scared, Form::StandIn)));
    }

    #[test]
    fn someone_unfit_gets_upstreams_choice() {
        // An animal, someone armed or already fleeing: no reaction task, People extras unchanged.
        let unfit = Case { fit: false, ..game(Some(Form::Coords)) };
        assert_eq!(decide(&Case { look: true, ..unfit }), Choice::TurnTo);
        let pass = Case { close: true, walk_due: true, fast: true, large: true, ..unfit };
        assert_eq!(decide(&pass), Choice::StepAway { run: true });
        let extras = Case { extras: true, way: Some(Held::Cower), ..pass };
        assert_eq!(decide(&extras), Choice::Hold(Held::Cower));
    }

    #[test]
    fn a_form_goes_after_three_people_in_a_row() {
        let mut s = Streak::NEW;
        assert!(!s.ended(0x10) && !s.ended(0x20));
        // The same person again does not count.
        assert!(!s.ended(0x20) && !s.ended(0x10));
        // One that ran starts over.
        s.ran();
        assert!(!s.ended(0x30) && !s.ended(0x10) && !s.ended(0x10));
        assert!(s.ended(0x20));
        assert!(s.ended(0x40));
    }

    #[test]
    fn knocked_over_then_a_close_pass_gives_nothing() {
        let c = Case { angry: true, close: true, walk_due: true, fast: true, look: true, ..game(Some(Form::Coords)) };
        assert_eq!(decide(&c), Choice::Nothing);
        assert_eq!(decide(&Case { escape: true, ..c }), Choice::Escape);
    }

    #[test]
    fn a_near_miss_flinches_then_steps_away() {
        let miss = Case { flinch: true, close: true, walk_due: true, fast: true, look: true, ..game(Some(Form::Coords)) };
        assert_eq!(decide(&miss), Choice::Hold(Held::Flinch));
        // Flinching: the next tick's close pass gives nothing.
        let next = Case { flinch: false, held: true, free: false, ..miss };
        assert_eq!(decide(&next), Choice::Nothing);
        // After it, the step-away (the flinch is not due again yet).
        let after = Case { held: false, free: true, fast: false, look: false, ..next };
        assert_eq!(decide(&after), Choice::StepAway { run: false });
        // Escape still wins, walking still blocks it, and only a free person flinches.
        assert_eq!(decide(&Case { escape: true, ..miss }), Choice::Escape);
        assert_eq!(decide(&Case { walking: true, ..miss }), Choice::Nothing);
        assert_eq!(decide(&Case { free: false, angry: true, ..miss }), Choice::Nothing);
        // An animal, someone armed or fleeing does not flinch: upstream's choice.
        assert_eq!(decide(&Case { fit: false, ..miss }), Choice::StepAway { run: false });
    }

    #[test]
    fn reaction_hashes_are_joaat_of_the_names() {
        fn joaat(s: &str) -> u32 {
            let mut h = 0u32;
            for b in s.bytes() {
                h = h.wrapping_add(b as u32);
                h = h.wrapping_add(h << 10);
                h ^= h >> 6;
            }
            h = h.wrapping_add(h << 3);
            h ^= h >> 11;
            h.wrapping_add(h << 15)
        }
        assert_eq!(joaat("default_curious"), Kind::Curious.hash());
        assert_eq!(joaat("default_shocked"), 0xe9cb_5de5);
        assert_eq!(joaat("default_scared"), Kind::Scared.hash());
        assert_eq!(joaat("default_angry"), Kind::Angry.hash());
        assert_eq!(joaat("default_panic"), Kind::Panic.hash());
    }
}
