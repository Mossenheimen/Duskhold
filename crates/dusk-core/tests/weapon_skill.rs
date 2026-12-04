//! The weapons' skills (`spell.rs`'s `deliver`, the fifteenth of `BACKLOG.md`): a slam strikes
//! every one beside you, a sweep the three tiles before you, a thrust every one along a spear's
//! reach, a rend bleeds long; each wants a weapon of its class in hand, and costs stamina.

use std::sync::Arc;

use dusk_core::world::Swing;
use dusk_core::{
    ActorId, ActorKind, Attack, Class, Defs, Element, Intent, Item, ItemDef, ItemKind, Kit, NoCast,
    Pool, Skill, SpellDef, SpellKind, Tile, TilePos, World,
};

const SLAM: u16 = 0;
const SWEEP: u16 = 1;
const THRUST: u16 = 2;
const REND: u16 = 3;
const CLUB: u16 = 4;
const BLADE: u16 = 5;
const SPEAR: u16 = 6;
const AXE: u16 = 7;

/// The four skills (each a blow of the weapon's whole harm, 10 points of stamina, a tell of 3
/// ticks), their shards, and a weapon of each class (sure blows of 5 points; the spear reaching
/// two tiles); a class whose kit sets all four.
fn defs() -> Defs {
    let skill = |id: &str, kind: SpellKind, weapon: Skill, bleed: u32| SpellDef {
        id: id.into(),
        name: id.into(),
        line: String::new(),
        kind,
        mana: 0,
        cast: 3,
        range: 2,
        radius: 0,
        light: 0,
        lasts: 0,
        noise: 0,
        boom: 0,
        damage: (0, 0),
        element: Element::Fire,
        chains: 0,
        component: None,
        requires: Vec::new(),
        attack: Some(Attack {
            weapon,
            stamina: 100,
            blow: 1000,
            fell: 0,
            push: 0,
            bleed,
        }),
    };
    let swing = Swing {
        wind_up: 3,
        recovery: 3,
        endurance: 0,
        hit: 10_000,
        damage: (50, 50),
        noise: 1,
    };
    let item = |id: &str, kind: ItemKind| ItemDef {
        id: id.into(),
        name: id.into(),
        weight: 500,
        stack: 1,
        kind,
        worth: 0,
    };
    let weapon = |id: &str, skill: Skill| {
        item(
            id,
            ItemKind::Weapon {
                swing,
                wear: 0,
                skill: Some(skill),
            },
        )
    };
    Defs {
        items: vec![
            item("slam_shard", ItemKind::Shard { spell: 0 }),
            item("sweep_shard", ItemKind::Shard { spell: 1 }),
            item("thrust_shard", ItemKind::Shard { spell: 2 }),
            item("rend_shard", ItemKind::Shard { spell: 3 }),
            weapon("club", Skill::Blunt),
            weapon("blade", Skill::Blade),
            weapon("spear", Skill::Spear),
            weapon("axe", Skill::Axe),
        ],
        reaches: vec![0, 0, 0, 0, 0, 0, 2, 0],
        spells: vec![
            skill("slam", SpellKind::Slam, Skill::Blunt, 1000),
            skill("sweep", SpellKind::Sweep, Skill::Blade, 1000),
            skill("thrust", SpellKind::Thrust, Skill::Spear, 1000),
            skill("rend", SpellKind::Rend, Skill::Axe, 4000),
        ],
        classes: vec![Class {
            id: "fighter".into(),
            name: "fighter".into(),
            learn: 1000,
            endurance: 1000,
            staggered: 1000,
            kit: Some(Kit {
                wield: None,
                pack: (0..4).map(|n| Item::new(n, 1)).collect(),
            }),
            ..Class::default()
        }],
        carry: 30_000,
        ..Defs::default()
    }
}

/// A field of grass, you at its middle with `weapon` in hand, and one of the dead (still,
/// harmless) on each of `dead`.
fn field(weapon: u16, dead: &[(i32, i32)]) -> (World, ActorId, Vec<ActorId>) {
    let mut w = World::new(8);
    w.defs = Arc::new(defs());
    w.rules.needs.hunger.rise = 0;
    w.rules.needs.thirst.rise = 0;
    (w.rules.combat.grab, w.rules.combat.parting_grab) = (0, 0);
    (w.rules.endurance.walk, w.rules.endurance.rest) = (0, 0);
    for y in -5..6 {
        for x in -5..6 {
            w.grid.set_tile(TilePos::new(x, y, 0), Tile::GRASS);
        }
    }
    let c = w.creature_mut(0);
    (c.wander, c.attack.hit) = (0, 0);
    let me = w
        .spawn(ActorKind::Character, TilePos::new(0, 0, 0))
        .unwrap();
    assert!(w.choose_class(me, 0));
    let dead = dead
        .iter()
        .map(|&(x, y)| {
            w.spawn(ActorKind::Creature(0), TilePos::new(x, y, 0))
                .unwrap()
        })
        .collect();
    assert!(w.give(me, Item::new(weapon, 1)));
    let slot = w
        .actor(me)
        .unwrap()
        .items
        .iter()
        .position(|i| i.def == weapon)
        .unwrap() as u16;
    w.intent(me, Intent::Wield { slot, def: weapon });
    w.step(5);
    (w, me, dead)
}

/// Uses `skill` toward (x, y), and steps till it's done; which of `dead` were hurt.
fn use_skill(
    w: &mut World,
    me: ActorId,
    skill: u16,
    x: i32,
    y: i32,
    dead: &[ActorId],
) -> Vec<bool> {
    let full: Vec<i32> = dead
        .iter()
        .map(|&z| w.actor(z).unwrap().body.health)
        .collect();
    w.intent(
        me,
        Intent::Cast {
            spell: skill,
            at: TilePos::new(x, y, 0),
        },
    );
    w.step(12);
    dead.iter()
        .zip(full)
        .map(|(&z, h)| w.actor(z).unwrap().body.health < h)
        .collect()
}

#[test]
fn a_slam_strikes_every_one_beside_you_and_nobody_further() {
    let (mut w, me, dead) = field(CLUB, &[(0, -1), (1, 0), (-1, 1), (3, 0)]);
    let stamina = w.actor(me).unwrap().body.endurance;
    assert_eq!(w.spell_cost(me, SLAM), (Pool::Stamina, 100));
    assert_eq!(
        use_skill(&mut w, me, SLAM, 1, 0, &dead),
        [true, true, true, false]
    );
    assert_eq!(w.actor(me).unwrap().body.endurance, stamina - 100);
}

#[test]
fn a_sweep_strikes_the_three_tiles_before_you() {
    let (mut w, me, dead) = field(BLADE, &[(1, -1), (1, 0), (1, 1), (-1, 0)]);
    assert_eq!(
        use_skill(&mut w, me, SWEEP, 1, 0, &dead),
        [true, true, true, false]
    );
}

#[test]
fn a_thrust_runs_through_every_one_along_a_spears_reach() {
    let (mut w, me, dead) = field(SPEAR, &[(1, 0), (2, 0), (0, 1)]);
    assert_eq!(
        use_skill(&mut w, me, THRUST, 2, 0, &dead),
        [true, true, false]
    );
}

#[test]
fn a_rend_bleeds_four_times_as_long_as_an_axes_blow() {
    let (mut w, me, dead) = field(AXE, &[(1, 0)]);
    w.rules.edges.axe.bleed = 20;
    assert_eq!(use_skill(&mut w, me, REND, 1, 0, &dead), [true]);
    let bleeding = w
        .actor(dead[0])
        .unwrap()
        .body
        .wounds
        .iter()
        .map(|wd| wd.bleeding)
        .max();
    assert!(bleeding.is_some_and(|b| b > 20 * 3), "{bleeding:?}");
}

#[test]
fn a_weapon_skill_wants_a_weapon_of_its_class_in_hand() {
    let (w, me, _) = field(BLADE, &[]);
    let at = TilePos::new(1, 0, 0);
    assert_eq!(w.can_cast(me, SLAM, at), Err(NoCast::NoWeapon));
    assert_eq!(w.can_cast(me, SWEEP, at), Ok(()));
}
