//! A tap selects the gameplay camera. Holding F1 latches the pilot's tracking camera.
use super::{bridge, camera_guard, Camera, Error, Flight, Game, Result, Vec3, HOLD_MS};

#[derive(Default)]
pub struct Key {
    down: bool,
    since: Option<u64>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Tap,
    Track,
}
impl Key {
    pub fn poll(&mut self, down: bool, allowed: bool, now: u64) -> Option<Action> {
        let pressed = down && !self.down;
        self.down = down;
        if !allowed {
            self.since = None;
            return None;
        }
        if pressed {
            self.since = Some(now);
        }
        let since = self.since?;
        if now.saturating_sub(since) >= 600 {
            self.since = None;
            Some(Action::Track)
        } else if !down {
            self.since = None;
            Some(Action::Tap)
        } else {
            None
        }
    }
}

const EYE_HEIGHT: f32 = 0.70; // player position is the body origin, as in the audio listener
fn pose(player: Vec3, drone: Vec3) -> Option<(Vec3, Vec3)> {
    let eye = player + Vec3::UP * EYE_HEIGHT;
    let delta = drone - eye;
    let d = delta.length();
    if !d.is_finite() || d < 0.08 {
        return None;
    }
    let dir = delta * (1.0 / d);
    // Move past the goggles along the sightline, leaving the target centered.
    Some((eye + dir * 0.12_f32.min(d * 0.2), dir))
}

pub fn enter(game: &Game<'_>, f: &mut Flight) -> Result<()> {
    if f.los.is_some() {
        return Ok(());
    }
    let b = bridge::get()?;
    let (at, dir) =
        pose(game.player()?.position()?, b.position()).ok_or(Error::Refused("no LOS target"))?;
    // Keep the host camera writes on the original FPV camera only.
    let cam = game.create_camera(at, zrox::camera::look_at(Vec3::ZERO, dir), 55.0)?;
    let far = f.camera.far_clip().unwrap_or(1000.0).max(500.0);
    if let Err(e) = cam
        .set_clip(0.35, far)
        .and_then(|_| game.render_cameras(&cam, 0))
    {
        cam.destroy();
        if !f.outside {
            let _ = game.render_cameras(&f.camera, 0);
        }
        return Err(e);
    }
    f.los = Some(cam);
    f.outside = true;
    f.next_model_check = game.now_ms();
    b.set_view(true);
    camera_guard::renew(game.now_ms() + HOLD_MS);
    zrox::log!(
        "larp-fpv: LOS tracking on, camera {}, pilot eye +0.70m, 55 deg vertical",
        cam.id()
    );
    Ok(())
}

pub fn follow(game: &Game<'_>, cam: Camera, drone: Vec3, now: u64) -> Result<Option<Vec3>> {
    if !cam.exists() {
        return Err(Error::Refused("LOS camera gone"));
    }
    camera_guard::renew(now + HOLD_MS);
    let Some((at, dir)) = pose(game.player()?.position()?, drone) else {
        return Ok(None);
    };
    cam.set_position(at)?;
    cam.set_look_direction(dir)?;
    if !game.cameras_rendering() || !cam.is_rendering() {
        game.render_cameras(&cam, 0)?;
    }
    Ok(Some(dir))
}

pub fn destroy(camera: Option<Camera>) {
    if let Some(c) = camera.filter(|c| c.exists()) {
        c.destroy();
    }
}
