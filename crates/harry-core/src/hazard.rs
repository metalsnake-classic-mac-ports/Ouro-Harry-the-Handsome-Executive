//! The hazard (3001): thumbtacks on the floor (HrSp 6032, from cicn 3001)
//! that do nothing. `HandleHazardSprite`, `HitHazardSprite` and
//! `InitHazardSprite` are empty, and `HitPlayerSprite` passes a hazard by
//! (its chain ends "anything but a hazard"); no other kind asks for one.
//! The tacks only show and take a place among the sprites: the feature
//! was left unfinished. Episode 1 has none; 5 levels of the custom worlds
//! do.

use crate::sprite::{HitTask, Sprite, Task};

/// The tacks: `InitFaces` loads cicn 3001 as HrSp 6032, and
/// `GenerateSprite` gives it to `AddIdleSprite`, so the hazard shows it
/// although its setup clears the face.
pub const FACE: i16 = 6032;

/// `SetupHazardSprite` (0x1003fb80): no face, hot rect (8, 8, 24, 24).
pub fn setup_hazard(sp: &mut Sprite) {
    sp.init();
    sp.dir = 0;
    sp.task = Some(Task::Hazard);
    sp.hit_task = Some(HitTask::Hazard);
    sp.hit_tile_task = None;
    sp.hot_rect = [8, 8, 24, 24];
    sp.face = 0;
    sp.at_from_pos();
    sp.b8b = false;
}
