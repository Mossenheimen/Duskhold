//! Each weapon its reach (`combat.rs`; the third notes: "Different weapons should have different
//! range"): a spear's blow reaches two tiles, a knife's one; a wall or a shut door between stops
//! it; the first foe along the way takes it; a pursuit stops as soon as its foe is in reach; and
//! the card says how far.

use std::sync::Arc;

use dusk_core::world::Swing;
use dusk_core::{ActorId, Defs, Dir8, Event, Intent, Item, ItemDef, ItemKind, Skill, World};

const SPEAR: u16 = 0;
const KNIFE: u16 = 1;

/// A spear (reaching two tiles) and a knife (one), each a sure blow that puts one of the dead down.
fn defs() -> Defs {
    let swing = Swing {
        wind_up: 3,
        recovery: 3,
        endurance: 0,
        hit: 10_000,
        damage: (10_000, 10_000),
        noise: 1,
    };
    let weapon = |id: &str, skill: Skill| ItemDef {
        id: id.into(),
        name: id.into(),
        weight: 1000,
        stack: 1,
        kind: ItemKind::Weapon {
            swing,
            wear: 0,
            skill: Some(skill),
        },
        worth: 0,
    };
    Defs {
        items: vec![weapon("spear", Skill::Spear), weapon("knife", Skill::Blade)],
        reaches: vec![2, 1],
        carry: 30_000,
        ..Defs::default()
    }
}

/// A world from a map, the dead still and harmless, and you with `def` in hand.
fn world(map: &str, def: u16) -> (World, ActorId, Vec<ActorId>) {
    let (mut w, ids) = World::from_text(1, map).unwrap();
    w.defs = Arc::new(defs());
    let c = w.creature_mut(0);
    (c.wander, c.attack.hit) = (0, 0);
    (w.rules.combat.grab, w.rules.combat.parting_grab) = (0, 0);
    w.rules.needs.hunger.rise = 0;
    w.rules.needs.thirst.rise = 0;
    let me = w.character().unwrap();
    let dead: Vec<ActorId> = ids.into_iter().filter(|&id| id != me).collect();
    assert!(w.give(me, Item::new(def, 1)));
    let slot = w
        .actor(me)
        .unwrap()
        .items
        .iter()
        .position(|i| i.def == def)
        .unwrap() as u16;
    w.intent(me, Intent::Wield { slot, def });
    w.step(5);
    assert_eq!(w.actor(me).unwrap().hands.map(|h| h.def), Some(def));
    (w, me, dead)
}

/// Swings east; whether each of `dead` was put down.
fn swing(w: &mut World, me: ActorId, dead: &[ActorId]) -> Vec<bool> {
    w.intent(me, Intent::Attack { dir: Some(Dir8::E) });
    w.step(10);
    dead.iter().map(|&z| w.actor(z).unwrap().dead).collect()
}

const OPEN: &str = "\
+-+-+-+
|@ . z|
+-+-+-+
";

#[test]
fn a_spears_blow_reaches_two_tiles_and_a_knifes_one() {
    let (mut w, me, dead) = world(OPEN, SPEAR);
    assert_eq!(w.reach(me), 2);
    assert_eq!(swing(&mut w, me, &dead), [true]);
    let (mut w, me, dead) = world(OPEN, KNIFE);
    assert_eq!(w.reach(me), 1);
    assert_eq!(swing(&mut w, me, &dead), [false]);
}

#[test]
fn a_wall_between_stops_the_reach() {
    let walled = "\
+-+-+-+
|@ .|z|
+-+-+-+
";
    let (mut w, me, dead) = world(walled, SPEAR);
    assert_eq!(swing(&mut w, me, &dead), [false]);
}

#[test]
fn the_first_foe_along_the_way_takes_it() {
    let two = "\
+-+-+-+
|@ z z|
+-+-+-+
";
    let (mut w, me, dead) = world(two, SPEAR);
    assert_eq!(swing(&mut w, me, &dead), [true, false], "the near one");
}

#[test]
fn a_pursuit_stops_as_soon_as_its_foe_is_in_reach() {
    let far = "\
+-+-+-+-+-+
|@ . . . z|
+-+-+-+-+-+
";
    let (mut w, me, dead) = world(far, SPEAR);
    let z = dead[0];
    let at = w.actor(z).unwrap().pos;
    w.intent(
        me,
        Intent::Pursue {
            target: z,
            at,
            heavy: false,
            run: false,
        },
    );
    let mut struck_from = None;
    for _ in 0..200 {
        w.step(1);
        let here = w.actor(me).unwrap().pos;
        if w.events()
            .any(|e| matches!(e, Event::Struck { who, .. } if who == me))
        {
            struck_from = Some(here);
            break;
        }
    }
    let from = struck_from.expect("it struck");
    assert_eq!(
        from.steps_to(at),
        2,
        "from two tiles off, as a spear reaches"
    );
    assert!(w.actor(z).unwrap().dead);
}

#[test]
fn a_weapons_card_says_how_far_it_reaches() {
    let (w, _, _) = world(OPEN, SPEAR);
    let card = w.card(&Item::new(SPEAR, 1), None);
    assert!(
        card.iter()
            .any(|l| l.text == "Reach" && l.value == "2 tiles"),
        "{card:?}"
    );
}
