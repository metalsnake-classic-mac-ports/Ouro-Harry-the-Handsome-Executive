//! What a game started at a later level brings along (a port rule, not
//! the original's): in the original Harry carries his guns from level to
//! level, so a level picked in the level selection would start him
//! without the guns the levels before it gave. He gets every gun that
//! lies in an earlier level of the world - read from the levels
//! themselves, so a fan world works as it is - each with the ammo its
//! first pick-up gives. Keys never carry over (`UpLevel` takes them), and
//! points, meters, ammo packs and the other items stay as a new game has
//! them.

use harry_core::Level;
use harry_core::level::LevelSprite;
use harry_core::frame::PlayerGlobals;
use harry_core::inventory::{get_item, item};

/// The guns, in the order of the 1–4 keys. The power of the swivel needs
/// no ammo (it costs comfort).
const GUNS: [i16; 4] = [item::STAPLE_GUN, item::BADASS, item::SHRAPNEL_GUN, item::POWER_OF_THE_SWIVEL];

/// The ammo a gun's first pick-up gives (`pick_up`: + 50 from none).
const FIRST_AMMO: i16 = 50;

/// Blobs drop the object in their info #3 when they die.
fn is_blob(id: i16) -> bool {
    (1701..=1799).contains(&id)
}

/// The guns lying in the levels before `level`, in the order they come
/// (level by level, the level's sprite order), each once.
pub fn guns_before(levels: &[Level], level: usize) -> Vec<i16> {
    guns_in(levels.iter().take(level).flat_map(|l| &l.sprites))
}

/// The guns among `sprites` (lying there or dropped by a blob), each once.
fn guns_in<'a>(sprites: impl Iterator<Item = &'a LevelSprite>) -> Vec<i16> {
    let mut guns = Vec::new();
    for sprite in sprites.filter(|s| s.present) {
        let dropped = if is_blob(sprite.id) { Some(sprite.info[3]) } else { None };
        for id in [Some(sprite.id), dropped].into_iter().flatten() {
            if GUNS.contains(&id) && !guns.contains(&id) {
                guns.push(id);
            }
        }
    }
    guns
}

/// A new game's globals at `level`: the guns of the levels before it,
/// each with its first ammo.
pub fn new_game_at(levels: &[Level], level: usize) -> PlayerGlobals {
    with_guns(guns_before(levels, level))
}

/// A new game's globals with `guns`, each with its first ammo.
fn with_guns(guns: Vec<i16>) -> PlayerGlobals {
    let mut g = PlayerGlobals::new_game();
    for gun in guns {
        get_item(&mut g, gun);
        match gun {
            item::STAPLE_GUN => g.ammo.staple = FIRST_AMMO,
            item::BADASS => g.ammo.badass = FIRST_AMMO,
            item::SHRAPNEL_GUN => g.ammo.shrapnel = FIRST_AMMO,
            _ => {}
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites(ids: &[(i16, i16)]) -> Vec<LevelSprite> {
        ids.iter().map(|&(id, drop)| LevelSprite { present: true, id, info: [0, 0, 0, drop], ..Default::default() }).collect()
    }

    #[test]
    fn guns_lying_or_dropped_each_once_with_first_ammo() {
        let earlier = sprites(&[(item::STAPLE_GUN, 0), (item::DOOR_KEYS[0], 0), (item::SODA_CAN, 0), (1711, item::SHRAPNEL_GUN), (item::STAPLE_GUN, 0)]);
        let guns = guns_in(earlier.iter());
        assert_eq!(guns, [item::STAPLE_GUN, item::SHRAPNEL_GUN]);
        let g = with_guns(guns);
        assert_eq!(&g.inventory[..3], &[(item::STAPLE_GUN, 1), (item::SHRAPNEL_GUN, 1), (-1, 0)]);
        assert_eq!((g.ammo.staple, g.ammo.badass, g.ammo.shrapnel), (50, 0, 50));
        assert_eq!(g.cur_slot, 0);
        assert_eq!(g.comfort, 72);
        // the item a sprite other than a blob keeps in its info #3 is not dropped
        assert!(guns_in(sprites(&[(901, item::BADASS)]).iter()).is_empty());
    }

    #[test]
    fn episode_one_levels_bring_the_guns_of_the_levels_before() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let (staple, badass, shrapnel, swivel) = (item::STAPLE_GUN, item::BADASS, item::SHRAPNEL_GUN, item::POWER_OF_THE_SWIVEL);
        // level 1's guns are unused entries (not placed): the staple gun
        // comes in level 3, the B.A.D.A.S.S. in 5, the shrapnel gun in 8,
        // the power of the swivel in 11
        assert!(guns_before(&data.levels, 2).is_empty());
        assert_eq!(guns_before(&data.levels, 3), [staple]);
        assert_eq!(guns_before(&data.levels, 5), [staple, badass]);
        assert_eq!(guns_before(&data.levels, 8), [staple, badass, shrapnel]);
        assert_eq!(guns_before(&data.levels, 10), [staple, badass, shrapnel]);
        assert_eq!(guns_before(&data.levels, 11), [staple, badass, shrapnel, swivel]);
        assert_eq!(guns_before(&data.levels, 14), [staple, badass, shrapnel, swivel]);
        // a death restarts the level with them
        let g = new_game_at(&data.levels, 14);
        let game = crate::new_game(&data, 14, g.clone(), 1);
        assert_eq!((game.level_start.inventory, game.level_start.ammo), (g.inventory, g.ammo));
    }
}
