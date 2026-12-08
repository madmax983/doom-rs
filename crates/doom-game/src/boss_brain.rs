//! Vanilla ports of the Icon of Sin (MAP30 boss) code pointers from
//! `p_enemy.c`: `A_BrainAwake`, `A_BrainPain`, `A_BrainScream`,
//! `A_BrainExplode`, `A_BrainDie`, `A_BrainSpit`, `A_SpawnSound` and
//! `A_SpawnFly`.
//!
//! The boss is three kinds of thing. `MT_BOSSBRAIN` (`DoomEd` 88) is the
//! exposed brain that takes damage and dies. `MT_BOSSSPIT` (`DoomEd` 89) is an
//! invisible shooter that wakes when it sees the player and spits spawn cubes.
//! `MT_BOSSTARGET` (`DoomEd` 87) marks the spots the cubes fly to, where they
//! teleport in a random monster and telefrag whatever stands there.
//!
//! As in [`crate::monster_attacks`], `P_Random` draw order, `P_SpawnMobj`
//! calls (each draws `lastlook`) and state changes follow the C source exactly.

use doom_map::Level;
use doom_types::Fixed16_16;
use doom_types::mobj_kind::MobjKind;

use crate::mobj::{MobjHandle, StateNum, flags};
use crate::mobjinfo::MOBJINFO;
use crate::sound_prop::{ActorSfx, SoundRequest};
use crate::spawn::Skill;
use crate::state::GameState;
use crate::states::{STATES, ids};

/// `FRACUNIT` as a raw 16.16 value.
const FRACUNIT: i32 = 1 << 16;
/// `MAXRADIUS` (32 map units), used to widen blockmap searches.
const MAXRADIUS: i32 = 32 * FRACUNIT;
/// `MAPBLOCKSHIFT = FRACBITS + 7` (128-unit blockmap cells).
const MAPBLOCKSHIFT: i32 = 16 + 7;

/// Queue an origin-less sound (vanilla `S_StartSound(NULL, sfx)`).
fn global_sound(gs: &mut GameState, sfx: ActorSfx) {
    gs.sound.sound_queue.push(SoundRequest::GlobalSfx(sfx));
}

/// `A_BrainAwake`: collect every `MT_BOSSTARGET` in thinker order and shriek.
///
/// Vanilla walks the thinker list, which is spawn order. Spawn spots are map
/// things, so their slab generations are in spawn order too.
pub(crate) fn a_brain_awake(gs: &mut GameState) {
    let mut targets: Vec<MobjHandle> = gs
        .mobjslab
        .iter_handles()
        .filter(|h| {
            gs.mobjslab
                .get(*h)
                .is_some_and(|m| m.kind == MobjKind::BossTarget)
        })
        .collect();
    targets.sort_by_key(|h| h.generation);
    gs.brain_targets = targets;
    gs.brain_target_on = 0;
    global_sound(gs, ActorSfx::BossSight);
}

/// `A_BrainPain`: the pain shriek, heard everywhere.
pub(crate) fn a_brain_pain(gs: &mut GameState) {
    global_sound(gs, ActorSfx::BossPain);
}

/// Spawn one brain-death explosion: a rocket set straight to
/// `S_BRAINEXPLODE1`, launched upward with a random phase.
///
/// Vanilla computes `z = 128 + P_Random()*2*FRACUNIT` (a raw 128, not 128
/// map units) before `P_SpawnMobj`, so that draw comes first.
fn spawn_brain_explosion(gs: &mut GameState, x: i32, y: i32, level: Option<&Level>) {
    let z = 128 + i32::from(gs.p_random()) * 2 * FRACUNIT;
    let th = crate::spawn::p_spawn_mobj(
        gs,
        level,
        Fixed16_16::from_raw(x),
        Fixed16_16::from_raw(y),
        Fixed16_16::from_raw(z),
        MobjKind::Rocket,
    );
    let momz = i32::from(gs.p_random()) * 512;
    if let Some(m) = gs.mobjslab.get_mut(th) {
        m.momz = Fixed16_16::from_raw(momz);
    }
    crate::tic::p_set_mobj_state(gs, th, StateNum(ids::S_BRAINEXPLODE1), level);
    let r = i16::from(gs.p_random() & 7);
    if let Some(m) = gs.mobjslab.get_mut(th) {
        m.tics -= r;
        if m.tics < 1 {
            m.tics = 1;
        }
    }
}

/// `A_BrainScream`: a row of explosions across the brain, then the death cry.
pub(crate) fn a_brain_scream(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (mx, my) = (mo.x.raw(), mo.y.raw());
    let y = my - 320 * FRACUNIT;
    let mut x = mx - 196 * FRACUNIT;
    while x < mx + 320 * FRACUNIT {
        spawn_brain_explosion(gs, x, y, level);
        x += 8 * FRACUNIT;
    }
    global_sound(gs, ActorSfx::BossDeath);
}

/// `A_BrainExplode`: one more explosion at a random spot along the brain.
pub(crate) fn a_brain_explode(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (mx, my) = (mo.x.raw(), mo.y.raw());
    let x = mx.wrapping_add(gs.p_subrandom().wrapping_mul(2048));
    spawn_brain_explosion(gs, x, my, level);
}

/// `A_BrainDie`: the brain's last frame ends the level.
pub(crate) const fn a_brain_die(gs: &mut GameState) {
    gs.exit_request = Some(crate::state::ExitRequest::Normal);
}

/// `A_BrainSpit`: fire a spawn cube at the next boss target in turn.
///
/// On the two easiest skills only every other call fires. Vanilla keeps the
/// toggle in a function-level `static`, so it is never reset between levels;
/// doom-rs keeps it on [`GameState`], which is rebuilt per level.
///
/// Vanilla aborts with `I_Error` when the map has no boss targets, and divides
/// by the cube's `momy` (a crash when a target is level with the shooter).
/// doom-rs does nothing in the first case and gives the cube a zero flight
/// time in the second (like any cube whose flight rounds down to zero, it then
/// never lands, as in vanilla).
pub(crate) fn a_brain_spit(gs: &mut GameState, handle: MobjHandle) {
    let _rng = crate::random::rng_ctx("A_BrainSpit");
    gs.brain_spit_easy = !gs.brain_spit_easy;
    if matches!(gs.skill, Skill::Baby | Skill::Easy) && !gs.brain_spit_easy {
        return;
    }
    if gs.brain_targets.is_empty() {
        return;
    }
    let on = gs.brain_target_on % gs.brain_targets.len();
    let targ = gs.brain_targets[on];
    gs.brain_target_on = (on + 1) % gs.brain_targets.len();

    let Some(cube) = crate::projectile::p_spawn_missile(gs, handle, targ, MobjKind::BossCube)
    else {
        return;
    };
    let ty = gs.mobjslab.get(targ).map_or(0, |t| t.y.raw());
    let my = gs.mobjslab.get(handle).map_or(0, |m| m.y.raw());
    if let Some(c) = gs.mobjslab.get_mut(cube) {
        c.target = targ;
        let state_tics = STATES
            .get(usize::from(c.state.0))
            .map_or(1, |st| i32::from(st.tics).max(1));
        let steps = (ty - my).checked_div(c.momy.raw()).unwrap_or(0);
        c.reactiontime = steps / state_tics;
    }
    global_sound(gs, ActorSfx::BossSpit);
}

/// `A_SpawnSound`: the cube's flight hum, then `A_SpawnFly`.
pub(crate) fn a_spawn_sound(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    if let Some(mo) = gs.mobjslab.get(handle) {
        let (x, y) = (mo.x, mo.y);
        gs.sound
            .sound_queue
            .push(SoundRequest::ActorSfx(ActorSfx::BossCube, handle, x, y));
    }
    a_spawn_fly(gs, handle, level);
}

/// Pick the monster a spawn cube turns into from one `P_Random()` byte, with
/// vanilla's falling probability table.
#[must_use]
pub const fn spawn_fly_kind(r: u8) -> MobjKind {
    match r {
        0..50 => MobjKind::Imp,
        50..90 => MobjKind::Demon,
        90..120 => MobjKind::Spectre,
        120..130 => MobjKind::PainElemental,
        130..160 => MobjKind::Cacodemon,
        160..162 => MobjKind::ArchVile,
        162..172 => MobjKind::Revenant,
        172..192 => MobjKind::Arachnotron,
        192..222 => MobjKind::Mancubus,
        222..246 => MobjKind::HellKnight,
        _ => MobjKind::BaronOfHell,
    }
}

/// `A_SpawnFly`: count down the flight; on arrival spawn teleport fog and a
/// random monster on the target, telefrag the spot and remove the cube.
pub(crate) fn a_spawn_fly(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_SpawnFly");
    let Some(mo) = gs.mobjslab.get_mut(handle) else {
        return;
    };
    mo.reactiontime -= 1;
    if mo.reactiontime != 0 {
        return; // still flying
    }
    let target = mo.target;
    // `P_SubstNullMobj`: a missing target means a dummy at the origin.
    let (tx, ty, tz) = gs.mobjslab.get(target).map_or(
        (Fixed16_16::ZERO, Fixed16_16::ZERO, Fixed16_16::ZERO),
        |t| (t.x, t.y, t.z),
    );

    // First spawn teleport fog.
    let fog = crate::spawn::p_spawn_mobj(gs, level, tx, ty, tz, MobjKind::SpawnFire);
    if let Some(f) = gs.mobjslab.get(fog) {
        let (fx, fy) = (f.x, f.y);
        gs.sound.sound_queue.push(SoundRequest::Teleport(fx, fy));
    }

    // Randomly select the monster to spawn.
    let kind = spawn_fly_kind(gs.p_random());
    let newmobj = crate::spawn::p_spawn_mobj(gs, level, tx, ty, tz, kind);
    if crate::actions::p_look_for_players(gs, newmobj, true, level) {
        let see = MOBJINFO[kind as usize].see_state;
        crate::tic::p_set_mobj_state(gs, newmobj, see, level);
    }

    // Telefrag anything in this spot.
    p_teleport_stomp(gs, newmobj);

    // Remove self (i.e., the cube).
    gs.mobjslab.free(handle);
}

/// The stomping half of vanilla `P_TeleportMove(thing, thing->x, thing->y)`:
/// kill every shootable thing overlapping `thing`, walking the blockmap in
/// vanilla order (`PIT_StompThing`).
///
/// Monsters only telefrag on MAP30 (`gamemap == 30`); elsewhere the first
/// overlapping thing stops the walk. Returns whether the walk completed.
pub(crate) fn p_teleport_stomp(gs: &mut GameState, thing: MobjHandle) -> bool {
    let Some(t) = gs.mobjslab.get(thing) else {
        return false;
    };
    let (tmx, tmy, radius) = (t.x.raw(), t.y.raw(), t.radius.raw());
    let is_player = thing == gs.player.handle;
    let boss_map = crate::phase::MapId::from_name(&gs.level_name).is_some_and(|m| m.map == 30);
    let (orgx, orgy) = (gs.mobjslab.bmap_orgx(), gs.mobjslab.bmap_orgy());
    let xl = (tmx - radius - orgx - MAXRADIUS) >> MAPBLOCKSHIFT;
    let xh = (tmx + radius - orgx + MAXRADIUS) >> MAPBLOCKSHIFT;
    let yl = (tmy - radius - orgy - MAXRADIUS) >> MAPBLOCKSHIFT;
    let yh = (tmy + radius - orgy + MAXRADIUS) >> MAPBLOCKSHIFT;
    for bx in xl..=xh {
        for by in yl..=yh {
            let mut h = gs.mobjslab.block_things_head(bx, by);
            while h != MobjHandle::NULL {
                let Some(m) = gs.mobjslab.get(h) else {
                    break;
                };
                let next = m.bnext;
                let blockdist = m.radius.raw() + radius;
                let touching = m.flags & flags::MF_SHOOTABLE != 0
                    && (m.x.raw() - tmx).abs() < blockdist
                    && (m.y.raw() - tmy).abs() < blockdist
                    && h != thing;
                if touching {
                    if !is_player && !boss_map {
                        return false;
                    }
                    crate::combat::damage_mobj(gs, h, thing, 10000);
                }
                h = next;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::Mobj;
    use crate::player::PlayerState;
    use crate::state::ExitRequest;
    use doom_types::Bam;

    fn game(level_name: &str) -> GameState {
        Bam::init_trig_tables();
        let mut gs = GameState::new(level_name);
        gs.mobjslab.setup_blockmap(-2048, -2048, 32, 32);
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
        mo.radius = Fixed16_16::from_int(16);
        mo.height = Fixed16_16::from_int(56);
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs
    }

    fn spawn(gs: &mut GameState, kind: MobjKind, x: i32, y: i32) -> MobjHandle {
        crate::spawn::p_spawn_mobj(
            gs,
            None,
            Fixed16_16::from_int(x),
            Fixed16_16::from_int(y),
            Fixed16_16::ZERO,
            kind,
        )
    }

    fn of_kind(gs: &GameState, kind: MobjKind) -> Vec<MobjHandle> {
        gs.mobjslab
            .iter_handles()
            .filter(|h| gs.mobjslab.get(*h).is_some_and(|m| m.kind == kind))
            .collect()
    }

    fn queued_global(gs: &GameState, sfx: ActorSfx) -> bool {
        gs.sound.sound_queue.contains(&SoundRequest::GlobalSfx(sfx))
    }

    /// A shooter at (0, 1024) with boss targets south of it.
    fn boss_room(gs: &mut GameState) -> (MobjHandle, Vec<MobjHandle>) {
        let spit = spawn(gs, MobjKind::BossSpit, 0, 1024);
        let targets = vec![
            spawn(gs, MobjKind::BossTarget, -512, -512),
            spawn(gs, MobjKind::BossTarget, 512, -512),
            spawn(gs, MobjKind::BossTarget, 0, -768),
        ];
        (spit, targets)
    }

    #[test]
    fn spawn_fly_kind_follows_the_vanilla_table() {
        let cases = [
            (0, MobjKind::Imp),
            (49, MobjKind::Imp),
            (50, MobjKind::Demon),
            (89, MobjKind::Demon),
            (90, MobjKind::Spectre),
            (120, MobjKind::PainElemental),
            (130, MobjKind::Cacodemon),
            (160, MobjKind::ArchVile),
            (161, MobjKind::ArchVile),
            (162, MobjKind::Revenant),
            (172, MobjKind::Arachnotron),
            (192, MobjKind::Mancubus),
            (222, MobjKind::HellKnight),
            (245, MobjKind::HellKnight),
            (246, MobjKind::BaronOfHell),
            (255, MobjKind::BaronOfHell),
        ];
        for (r, kind) in cases {
            assert_eq!(spawn_fly_kind(r), kind, "r = {r}");
        }
    }

    #[test]
    fn brain_awake_collects_targets_in_spawn_order() {
        let mut gs = game("MAP30");
        let (_, targets) = boss_room(&mut gs);
        gs.brain_target_on = 2;
        a_brain_awake(&mut gs);
        assert_eq!(gs.brain_targets, targets);
        assert_eq!(gs.brain_target_on, 0);
        assert!(queued_global(&gs, ActorSfx::BossSight));
    }

    #[test]
    fn brain_pain_and_die() {
        let mut gs = game("MAP30");
        a_brain_pain(&mut gs);
        assert!(queued_global(&gs, ActorSfx::BossPain));
        a_brain_die(&mut gs);
        assert_eq!(gs.exit_request, Some(ExitRequest::Normal));
    }

    #[test]
    fn brain_scream_lays_a_row_of_explosions() {
        let mut gs = game("MAP30");
        let brain = spawn(&mut gs, MobjKind::BossBrain, 0, 0);
        a_brain_scream(&mut gs, brain, None);
        let rockets = of_kind(&gs, MobjKind::Rocket);
        // x runs from -196 up to (not including) +320 in steps of 8.
        assert_eq!(rockets.len(), 65);
        for h in rockets {
            let m = gs.mobjslab.get(h).expect("rocket");
            assert!(
                (ids::S_BRAINEXPLODE1..=ids::S_BRAINEXPLODE3).contains(&m.state.0),
                "rocket must be in the brain explosion chain"
            );
            assert_eq!(m.y, Fixed16_16::from_int(-320));
            assert!((1..=10).contains(&m.tics));
            assert!(m.momz.raw() >= 0);
        }
        assert!(queued_global(&gs, ActorSfx::BossDeath));
    }

    #[test]
    fn brain_explode_adds_one_explosion_on_the_brain_line() {
        let mut gs = game("MAP30");
        let brain = spawn(&mut gs, MobjKind::BossBrain, 100, 200);
        a_brain_explode(&mut gs, brain, None);
        let rockets = of_kind(&gs, MobjKind::Rocket);
        assert_eq!(rockets.len(), 1);
        let m = gs.mobjslab.get(rockets[0]).expect("rocket");
        assert_eq!(m.y, Fixed16_16::from_int(200));
        assert_eq!(m.state.0, ids::S_BRAINEXPLODE1);
        // P_SubRandom()*2048 is at most 255*2048 raw units off centre.
        assert!((m.x.raw() - 100 * FRACUNIT).abs() <= 255 * 2048);
    }

    #[test]
    fn brain_spit_round_robins_cubes_at_the_targets() {
        let mut gs = game("MAP30");
        let (spit, targets) = boss_room(&mut gs);
        a_brain_awake(&mut gs);
        for expect in [0, 1, 2, 0] {
            a_brain_spit(&mut gs, spit);
            let cubes = of_kind(&gs, MobjKind::BossCube);
            let newest = *cubes
                .iter()
                .max_by_key(|h| h.generation)
                .expect("a cube was spat");
            let c = gs.mobjslab.get(newest).expect("cube");
            assert_eq!(c.target, targets[expect]);
            // Flight time in state cycles: (dy / momy) / S_SPAWN1 tics.
            let ty = gs.mobjslab.get(targets[expect]).expect("target").y.raw();
            let want = ((ty - 1024 * FRACUNIT) / c.momy.raw()) / 3;
            assert_eq!(c.reactiontime, want);
            assert!(c.reactiontime > 0);
        }
        assert_eq!(of_kind(&gs, MobjKind::BossCube).len(), 4);
        assert!(queued_global(&gs, ActorSfx::BossSpit));
    }

    #[test]
    fn brain_spit_fires_every_other_time_on_easy_skills() {
        for skill in [Skill::Baby, Skill::Easy] {
            let mut gs = game("MAP30");
            gs.skill = skill;
            let (spit, _) = boss_room(&mut gs);
            a_brain_awake(&mut gs);
            for _ in 0..4 {
                a_brain_spit(&mut gs, spit);
            }
            assert_eq!(of_kind(&gs, MobjKind::BossCube).len(), 2, "{skill:?}");
        }
    }

    #[test]
    fn brain_spit_without_targets_does_nothing() {
        let mut gs = game("MAP30");
        let spit = spawn(&mut gs, MobjKind::BossSpit, 0, 1024);
        a_brain_spit(&mut gs, spit);
        assert_eq!(of_kind(&gs, MobjKind::BossCube), Vec::<MobjHandle>::new());
    }

    #[test]
    fn spawn_fly_keeps_flying_until_its_countdown_ends() {
        let mut gs = game("MAP30");
        let (spit, _) = boss_room(&mut gs);
        a_brain_awake(&mut gs);
        a_brain_spit(&mut gs, spit);
        let cube = of_kind(&gs, MobjKind::BossCube)[0];
        gs.mobjslab.get_mut(cube).expect("cube").reactiontime = 2;
        a_spawn_sound(&mut gs, cube, None);
        assert!(gs.mobjslab.get(cube).is_some(), "still flying");
        assert!(gs.sound.sound_queue.iter().any(|r| matches!(
            r,
            SoundRequest::ActorSfx(ActorSfx::BossCube, h, ..) if *h == cube
        )));
    }

    #[test]
    fn spawn_fly_teleports_a_monster_onto_the_target() {
        let mut gs = game("MAP30");
        let (spit, targets) = boss_room(&mut gs);
        a_brain_awake(&mut gs);
        a_brain_spit(&mut gs, spit);
        let cube = of_kind(&gs, MobjKind::BossCube)[0];
        gs.mobjslab.get_mut(cube).expect("cube").reactiontime = 1;
        let before = gs.mobjslab.len();

        a_spawn_fly(&mut gs, cube, None);

        assert!(gs.mobjslab.get(cube).is_none(), "the cube is removed");
        // +fog +monster -cube
        assert_eq!(gs.mobjslab.len(), before + 1);
        assert_eq!(of_kind(&gs, MobjKind::SpawnFire).len(), 1);
        let t = gs.mobjslab.get(targets[0]).expect("target");
        let (tx, ty) = (t.x, t.y);
        let monster = gs
            .mobjslab
            .iter_handles()
            .filter_map(|h| gs.mobjslab.get(h))
            .find(|m| m.flags & flags::MF_COUNTKILL != 0)
            .expect("a monster was spawned");
        // It appears on the target; if it saw the player its see state's
        // A_Chase may already have taken one step.
        assert!((monster.x - tx).raw().abs() <= 32 * FRACUNIT);
        assert!((monster.y - ty).raw().abs() <= 32 * FRACUNIT);
        assert!(
            gs.sound
                .sound_queue
                .iter()
                .any(|r| matches!(r, SoundRequest::Teleport(..)))
        );
    }

    #[test]
    fn teleport_stomp_telefrags_only_on_map30() {
        for (map, frags) in [("MAP30", true), ("MAP29", false)] {
            let mut gs = game(map);
            let victim = spawn(&mut gs, MobjKind::Imp, 300, 300);
            let arrival = spawn(&mut gs, MobjKind::BaronOfHell, 310, 300);
            let completed = p_teleport_stomp(&mut gs, arrival);
            let hp = gs.mobjslab.get(victim).expect("imp").health;
            assert_eq!(completed, frags, "{map}");
            assert_eq!(hp <= 0, frags, "{map}: imp health {hp}");
            assert!(gs.mobjslab.get(arrival).expect("baron").health > 0);
        }
    }

    #[test]
    fn teleport_stomp_ignores_things_out_of_reach() {
        let mut gs = game("MAP30");
        let bystander = spawn(&mut gs, MobjKind::Imp, 600, 600);
        let arrival = spawn(&mut gs, MobjKind::BaronOfHell, 300, 300);
        assert!(p_teleport_stomp(&mut gs, arrival));
        assert_eq!(gs.mobjslab.get(bystander).expect("imp").health, 60);
    }
}
