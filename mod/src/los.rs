//! A tap selects the gameplay camera. Holding F1 latches the pilot's tracking camera.
use super::{bridge, camera_guard, Airframe, Camera, Error, Flight, Game, Result, Vec3, HOLD_MS};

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

#[derive(Clone, Copy)]
pub struct Tracking {
    cam: Camera,
    pub(super) view: View,
    pub(super) chase: crate::chase::Chase,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Pilot,
    Inspection,
    Chase,
}

// Look past one side of the actual drone at the pane. Keep the horizon level so the
// direct and reflected silhouettes can be compared even with high FPV camera tilt.
fn inspection_pose(drone: Vec3, nose: Vec3, kind: Airframe) -> Option<(Vec3, Vec3)> {
    let flat = Vec3::new(nose.x, nose.y, 0.0);
    let len = flat.length();
    if !drone.is_finite() || !len.is_finite() || len < 0.25 {
        return None;
    }
    let forward = flat * (1.0 / len);
    let right = Vec3::new(forward.y, -forward.x, 0.0);
    // A higher angle shows the open centres of the rings. Move the inspection
    // camera closer for these small frames, keeping their world size intact.
    let (scale, height, lower) = match kind {
        Airframe::Air65 => (0.24, 0.095, 0.050),
        Airframe::Meteor75 => (0.32, 0.125, 0.060),
        // Clear the cargo and look along the team in the inspection view.
        Airframe::Sleigh => (7.0, 3.1, 0.0),
        _ => (1.0, 0.18, 0.0),
    };
    let eye = drone - forward * (0.74 * scale) + right * (0.55 * scale) + Vec3::UP * height;
    let to = drone + forward * (0.58 * scale) - Vec3::UP * lower - eye;
    Some((eye, to * (1.0 / to.length())))
}

fn inspection(game: &Game<'_>, drone: Vec3, rotation: [f32; 4], kind: Airframe) -> Result<(Vec3, Vec3)> {
    let (eye, dir) = inspection_pose(drone, super::model::rows(rotation)[1], kind)
        .ok_or(Error::Refused("inspection needs a level heading"))?;
    // Don't place the camera on the other side of a building.
    let probe = || game.raycast(drone, eye, zrox::query::Hits::MAP, None);
    if probe().or_else(|_| probe())?.is_some() {
        return Err(Error::Refused("inspection camera obstructed"));
    }
    Ok((eye, dir))
}

pub fn enter(game: &Game<'_>, f: &mut Flight, view: View) -> Result<()> {
    if f.los.is_some_and(|old| old.view == view) {
        return Ok(());
    }
    let b = bridge::get()?;
    let mut chase = crate::chase::Chase::default();
    if f.kind == Airframe::Sleigh { chase.frame_sleigh(); }
    else { chase.frame_wing(f.kind == Airframe::MojitoGT); }
    let (at, dir) = match view {
        // The first follow call checks clearance after the wing moves this tick.
        View::Chase => chase.pose(b.position(), super::model::rows(b.rotation()), &[], game.now_ms())
            .ok_or(Error::Refused("invalid wing pose"))?,
        View::Inspection => inspection(game, b.position(), b.rotation(), f.kind)?,
        View::Pilot => pose(game.player()?.position()?, b.position()).ok_or(Error::Refused("no LOS target"))?,
    };
    let cam = game.create_camera(at, zrox::camera::look_at(Vec3::ZERO, dir), 55.0)?;
    let far = f.camera.far_clip().unwrap_or(1000.0).max(500.0);
    if let Err(e) = cam
        .set_clip(if view == View::Pilot { 0.35 } else { 0.02 }, far)
        .and_then(|_| game.render_cameras(&cam, 0))
    {
        cam.destroy();
        if !f.outside {
            let _ = game.render_cameras(&f.camera, 0);
        }
        return Err(e);
    }
    destroy(f.los.replace(Tracking { cam, view, chase }));
    f.outside = true;
    f.next_model_check = game.now_ms();
    b.set_view(true);
    camera_guard::renew(game.now_ms() + HOLD_MS);
    zrox::log!("larp-fpv: {:?} camera {} on, kind={:?}", view, cam.id(), f.kind);
    Ok(())
}

pub fn follow(
    game: &Game<'_>, tracking: &mut Tracking, drone: Vec3, rotation: [f32; 4],
    kind: Airframe, now: u64, surfaces: &[bridge::Plane],
) -> Result<Option<Vec3>> {
    let cam = tracking.cam;
    if !cam.exists() {
        return Err(Error::Refused("outside camera gone"));
    }
    camera_guard::renew(now + HOLD_MS);
    let (at, dir) = match tracking.view {
        View::Inspection => inspection(game, drone, rotation, kind)?,
        View::Chase if kind.wing() => {
            if kind == Airframe::Sleigh { tracking.chase.frame_sleigh(); }
            else { tracking.chase.frame_wing(kind == Airframe::MojitoGT); }
            tracking.chase.pose(drone, super::model::rows(rotation), surfaces, now)
                .ok_or(Error::Refused("no room for chase camera"))?
        }
        View::Chase => return Err(Error::Refused("switched away from wing")),
        View::Pilot => match pose(game.player()?.position()?, drone) {
            Some(p) => p,
            None => return Ok(None),
        },
    };
    cam.set_position(at)?;
    cam.set_look_direction(dir)?;
    if !game.cameras_rendering() || !cam.is_rendering() {
        game.render_cameras(&cam, 0)?;
    }
    Ok((tracking.view == View::Pilot).then_some(dir))
}

pub fn destroy(camera: Option<Tracking>) {
    if let Some(c) = camera.map(|view| view.cam).filter(|c| c.exists()) {
        c.destroy();
    }
}
