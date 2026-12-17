//! Shared helpers of the differential tests: the recordings and how they
//! are compared (`recording`), the recorder's dump of a sprite and its
//! events (`re/tools/sprites.py`).
#![allow(dead_code)]

mod recording;

pub use recording::*;

use harry_core::sprite::{HitTask, HitTileTask, Sprite, SpriteEvent, Task};

pub fn task_name(t: Option<Task>) -> &'static str {
    match t {
        None => "-",
        Some(Task::Player) => "HandlePlayerSprite",
        Some(Task::PlayerDeath) => "HandlePlayerSpriteDeath",
        Some(Task::HeldWeapon) => "HandleHeldWeaponSprite",
        Some(Task::PlayerShot) => "HandlePlayerShotSprite",
        Some(Task::Bonus) => "HandleBonusSprite",
        Some(Task::Item) => "HandleItemSprite",
        Some(Task::Exit) => "HandleExitSprite",
        Some(Task::Door) => "HandleDoorSprite",
        Some(Task::EnemyShot) => "HandleEnemyShotSprite",
        Some(Task::Effect) => "HandleEffectSprite",
        Some(Task::Cooler) => "HandleCoolerSprite",
        Some(Task::Plant) => "HandlePlantSprite",
        Some(Task::Message) => "HandleMessageSprite",
        Some(Task::Collider) => "HandleColliderSprite",
        Some(Task::DartEnemy) => "HandleDartEnemySprite",
        Some(Task::Ramp) => "HandleRampSprite",
        Some(Task::Barrel) => "HandleBarrelSprite",
        Some(Task::Chair) => "HandleChairSprite",
        Some(Task::Stairs) => "HandleStairsSprite",
        Some(Task::Button) => "HandleButtonSprite",
        Some(Task::SlidingDoor) => "HandleSlidingDoorSprite",
        Some(Task::CoWorker) => "HandleCoWorkerSprite",
        Some(Task::MailGuy) => "HandleMailGuySprite",
        Some(Task::Robot) => "HandleRobotSprite",
        Some(Task::FirePipe) => "HandleFirePipeSprite",
        Some(Task::Grate) => "HandleGrateSprite",
        Some(Task::Ghost) => "HandleGhostSprite",
        Some(Task::Turret) => "HandleTurretSprite",
        Some(Task::Reversor) => "HandleReversorSprite",
        Some(Task::Boulder) => "HandleBoulderSprite",
        Some(Task::Scientist) => "HandleScientistSprite",
        Some(Task::Blob) => "HandleBlobSprite",
        Some(Task::Boss) => "HandleBossSprite",
        Some(Task::BossDeath) => "HandleBossSpriteDeath",
        Some(Task::Desk) => "HandleDeskSprite",
        Some(Task::Hazard) => "HandleHazardSprite",
    }
}

pub fn hit_name(t: Option<HitTask>) -> &'static str {
    match t {
        None => "-",
        Some(HitTask::Player) => "HitPlayerSprite",
        Some(HitTask::PlayerShot) => "HitPlayerShotSprite",
        Some(HitTask::Bonus) => "HitBonusSprite",
        Some(HitTask::Item) => "HitItemSprite",
        Some(HitTask::Exit) => "HitExitSprite",
        Some(HitTask::Door) => "HitDoorSprite",
        Some(HitTask::Cooler) => "HitCoolerSprite",
        Some(HitTask::Plant) => "HitPlantSprite",
        Some(HitTask::Message) => "HitMessageSprite",
        Some(HitTask::Collider) => "HitColliderSprite",
        Some(HitTask::EnemyShot) => "HitEnemyShotSprite",
        Some(HitTask::DartEnemy) => "HitDartEnemySprite",
        Some(HitTask::Ramp) => "HitRampSprite",
        Some(HitTask::Barrel) => "HitBarrelSprite",
        Some(HitTask::Chair) => "HitChairSprite",
        Some(HitTask::Stairs) => "HitStairsSprite",
        Some(HitTask::Button) => "HitButtonSprite",
        Some(HitTask::SlidingDoor) => "HitSlidingDoorSprite",
        Some(HitTask::MailGuy) => "HitMailGuySprite",
        Some(HitTask::Robot) => "HitRobotSprite",
        Some(HitTask::FirePipe) => "HitFirePipeSprite",
        Some(HitTask::Grate) => "HitGrateSprite",
        Some(HitTask::Ghost) => "HitGhostSprite",
        Some(HitTask::Turret) => "HitTurretSprite",
        Some(HitTask::Reversor) => "HitReversorSprite",
        Some(HitTask::Boulder) => "HitBoulderSprite",
        Some(HitTask::Scientist) => "HitScientistSprite",
        Some(HitTask::Blob) => "HitBlobSprite",
        Some(HitTask::Boss) => "HitBossSprite",
        Some(HitTask::Desk) => "HitDeskSprite",
        Some(HitTask::Hazard) => "HitHazardSprite",
    }
}

pub fn tile_name(t: Option<HitTileTask>) -> &'static str {
    match t {
        None => "-",
        Some(HitTileTask::Player) => "HitPlayerTileSprite",
        Some(HitTileTask::PlayerShot) => "HitPlayerShotTileSprite",
        Some(HitTileTask::Plant) => "HitPlantTileSprite",
        Some(HitTileTask::EnemyShot) => "HitEnemyShotTileSprite",
        Some(HitTileTask::Ramp) => "HitRampTileSprite",
        Some(HitTileTask::Barrel) => "HitBarrelTileSprite",
        Some(HitTileTask::Chair) => "HitChairTileSprite",
        Some(HitTileTask::MailGuy) => "HitMailGuyTileSprite",
        Some(HitTileTask::Robot) => "HitRobotTileSprite",
        Some(HitTileTask::Reversor) => "HitReversorTileSprite",
        Some(HitTileTask::Boulder) => "HitBoulderTileSprite",
        Some(HitTileTask::Blob) => "HitBlobTileSprite",
        Some(HitTileTask::Boss) => "HitBossTileSprite",
    }
}

/// The recorders' event names: p:<snd>, 3d:<snd>, 3d:<snd>:<rate>
/// (pitched), x:<h>:<v>:<a>:<b> and x:<h>:<v>:<speed h>:<speed v>:<a>:<b>
/// (EasyExplosion), n:<kind>:<h>:<v>:<speed v>:<speed h> (SATNewSprite).
pub fn event(e: &SpriteEvent) -> String {
    match *e {
        SpriteEvent::Sound(s) => format!("p:{s}"),
        SpriteEvent::SoundVolume { id, .. } => format!("p:{id}"),
        SpriteEvent::Sound3D { id, .. } => format!("3d:{id}"),
        SpriteEvent::Sound3DPitched { id, rate, .. } => format!("3d:{id}:{rate}"),
        SpriteEvent::Explosion { h, v, a, b } => format!("x:{h}:{v}:{a}:{b}"),
        SpriteEvent::MovingExplosion { h, v, speed, a, b } => format!("x:{h}:{v}:{}:{}:{a}:{b}", speed.h, speed.v),
        SpriteEvent::DynamicSound { id, volume, at, speed } => format!("dyn:{id}:{volume}:{}:{}:{}:{}", at.0, at.1, speed.v, speed.h),
        SpriteEvent::Score(n) => format!("score:{n}"),
        SpriteEvent::Ghost { kind, h, v, dir } => format!("ghost:{kind}:{h}:{v}:{dir}"),
        SpriteEvent::GhostsDie => "ghostsdie".into(),
        SpriteEvent::FadeMusic => "fade".into(),
        SpriteEvent::StopSound(id) => format!("stop:{id}"),
        SpriteEvent::BigBlast { h, v } => format!("big:{h}:{v}"),
        SpriteEvent::ExplosionAt { h, v, a, b, timer } => format!("x:{h}:{v}:{a}:{b}:t{timer}"),
        SpriteEvent::Flame { pipe, h, v, kind } => format!("flame:{pipe}:{h}:{v}:{kind}"),
        SpriteEvent::Shot { kind, h, v, speed, dir, fix, timer, f7c, .. } => {
            let (fh, fv) = fix.unwrap_or((i32::from(h) << 8, i32::from(v) << 8));
            let t = timer.map_or(String::new(), |t| format!(":t{t}"));
            let f = f7c.map_or(String::new(), |f| format!(":f{f}"));
            format!("shot:{kind}:{h}:{v}:{}:{}:{dir}:{fh}:{fv}{t}{f}", speed.v, speed.h)
        }
        SpriteEvent::Generate { kind, h, v } => format!("gen:{kind}:{h}:{v}"),
        SpriteEvent::Forget(i) => format!("forget:{i}"),
        SpriteEvent::Spawn { kind, h, v, speed } => {
            let s = speed.unwrap_or_default();
            format!("n:{kind}:{h}:{v}:{}:{}", s.v, s.h)
        }
    }
}

/// The events joined by commas, "-" for none.
pub fn events(events: &[SpriteEvent]) -> String {
    let ev: Vec<String> = events.iter().map(event).collect();
    if ev.is_empty() { "-".into() } else { ev.join(",") }
}

/// The recorder's dump (`re/tools/sprites.py`).
pub fn dump(s: &Sprite) -> String {
    let b = |x: bool| i32::from(x);
    let fields: Vec<(&str, i64)> = vec![
        ("kind", s.kind.into()),
        ("posV", s.pos.0.into()),
        ("posH", s.pos.1.into()),
        ("hotT", s.hot_rect[0].into()),
        ("hotL", s.hot_rect[1].into()),
        ("hotB", s.hot_rect[2].into()),
        ("hotR", s.hot_rect[3].into()),
        ("layer", s.layer.into()),
        ("speedV", s.speed.v.into()),
        ("speedH", s.speed.h.into()),
        ("scale0", s.scale[0].into()),
        ("scale1", s.scale[1].into()),
        ("scale2", s.scale[2].into()),
        ("scale3", s.scale[3].into()),
        ("atV", s.at.0.into()),
        ("atH", s.at.1.into()),
        ("fixH", s.fix.0.into()),
        ("fixV", s.fix.1.into()),
        ("dir", s.dir.into()),
        ("levelIndex", s.level_index.into()),
        ("f6e", s.f6e.into()),
        ("state", s.state.into()),
        ("timer", s.timer.into()),
        ("idleIndex", s.idle_index.into()),
        ("f78", s.f78.into()),
        ("f7c", s.f7c.into()),
        ("f82", s.last_at.0.into()),
        ("f84", s.last_at.1.into()),
        ("f86", s.last_face.into()),
        ("b8a", b(s.b8a).into()),
        ("b8b", b(s.b8b).into()),
        ("b8c", b(s.b8c).into()),
        ("air", s.air.into()),
        ("flip", s.flip.into()),
        ("frozen", b(s.frozen).into()),
        ("f94", s.ramp_cooldown.into()),
        ("blast", s.blast_cooldown.into()),
        ("lastTileH", s.last_tile.0.into()),
        ("lastTileV", s.last_tile.1.into()),
        ("slide", s.slide.into()),
        ("face", s.face.into()),
    ];
    let mut out: Vec<String> = fields.iter().map(|(n, v)| format!("{n}={v}")).collect();
    out.push(format!("task={}", task_name(s.task)));
    out.push(format!("hit={}", hit_name(s.hit_task)));
    out.push(format!("tile={}", tile_name(s.hit_tile_task)));
    out.join(" ")
}


/// CRC-32 (zlib's), continued from `crc`.
pub fn crc32(crc: u32, data: &[u8]) -> u32 {
    let mut c = !crc;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}
