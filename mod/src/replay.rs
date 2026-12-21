//! Free camera renders a separate native model. Watching a recording never
//! moves the live aircraft or publishes recorded contacts.
use crate::{airframe::Airframe, bridge::Track, model::{self, Model}, native_quad};
use zrox::{Game, Vec3};

#[derive(Default)]
pub struct Scene {
    pub track: Track,
    model: Option<Model>,
    next_attempt: u64,
}

impl Drop for Scene {
    fn drop(&mut self) { self.clear(); }
}

impl Track {
    pub fn kind(&self) -> Airframe {
        match self.props().map(|p| Airframe::candidate(&p)) {
            Some(kind) if kind.open_five() => kind,
            Some(kind) if kind.wing() => kind,
            Some(Airframe::Air65) if self.whoop == 1 => Airframe::Air65,
            Some(Airframe::Meteor75) if self.whoop == 2 => Airframe::Meteor75,
            _ => Airframe::Stock,
        }
    }

    pub fn focus(&self) -> Option<Vec3> {
        let [x, y, z] = self.lens;
        let p = Vec3::new(x, y, z);
        (self.watching() && p.is_finite()).then_some(p)
    }
}

impl Scene {
    pub fn clear(&mut self) {
        if let Some(m) = self.model.take() { m.remove(); }
        self.next_attempt = 0;
    }

    pub fn update(&mut self, game: &Game<'_>, enabled: bool, paused: bool) {
        let t = self.track;
        // The sleigh needs the reins, hands and team even in recorded FPV.
        let onboard = t.mode == Track::GOGGLES && t.kind() == Airframe::Sleigh;
        if !enabled || !(t.mode == Track::FREE || onboard) {
            self.clear();
            return;
        }
        let [x,y,z] = t.at;
        let at = Vec3::new(x, y, z);
        let [x,y,z] = t.lens;
        let lens = Vec3::new(x, y, z);
        let n = t.rotation.iter().map(|v| v * v).sum::<f32>();
        if !at.is_finite() || !lens.is_finite() || !(0.8..=1.2).contains(&n) {
            self.clear();
            return;
        }
        let kind = t.kind();
        let now = game.now_ms();
        let basis = model::rows(t.rotation);
        if self.model.as_ref().is_some_and(|m| m.kind != kind || !m.alive()) { self.clear(); }
        // Avoid filling the lens when the free camera flies through the model.
        let draw = onboard || at.distance(lens) > match kind {
            Airframe::Sleigh => 1.1,
            Airframe::MojitoGT => 0.69,
            Airframe::Chupito => 0.43,
            _ => 0.16,
        };
        if self.model.is_none() && now >= self.next_attempt && !paused && draw {
            self.next_attempt = now + 500;
            if kind == Airframe::Stock || kind.wing() || native_quad::spin_ready(kind, false) {
                self.model = Model::spawn(at, basis, kind);
            }
        }
        if let Some(m) = &mut self.model {
            if !m.place_recorded(game, at, basis, &t, paused, draw) { self.clear(); }
        }
    }
}
