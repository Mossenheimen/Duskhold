//! Flasks (`potion.rs`, Path of Exile 2's, the blend's): kept, not drunk away, a drink's charges
//! spent; your kills fill the ones on your belt, and a holdout's hallowed ground fills them all;
//! a flask of life gives health back and nothing more.

use std::sync::Arc;

use dusk_core::holdout::Area;
use dusk_core::{
    ActorId, Defs, Dir8, Draught, Effect, Event, Intent, Item, ItemDef, ItemKind, World,
};

const FLASK: u16 = 0;

/// A flask of life: 60 charges, 20 a drink, 30 health back over a second, half a second to drink.
fn defs() -> Defs {
    Defs {
        items: vec![ItemDef {
            id: "life_flask".into(),
            name: "life flask".into(),
            weight: 500,
            stack: 1,
            kind: ItemKind::Potion(Draught {
                charges: 60,
                per_use: 20,
                effect: Effect::Life,
                amount: 300,
                lasts: 10,
                time: 5,
            }),
            worth: 0,
        }],
        carry: 30_000,
        ..Defs::default()
    }
}

/// A corridor running south: one of the dead at its north end, facing you beside it (its blows
/// landing if `lands`, scratches only; no grabs), and your fists putting it down at a blow; a
/// flask of life put on your belt.
fn corridor(lands: bool) -> (World, ActorId, ActorId) {
    let (mut w, ids) = World::from_text(
        1,
        "\
+-+
|z|
+ +
|@|
+ +
|.|
+-+
",
    )
    .unwrap();
    w.defs = Arc::new(defs());
    let z = w.creature_mut(0);
    z.wander = 0;
    z.attack.hit = if lands { 10_000 } else { 0 };
    z.wounds = [10_000, 0, 0];
    (w.rules.combat.grab, w.rules.combat.parting_grab) = (0, 0);
    w.rules.needs.hunger.rise = 0;
    w.rules.needs.thirst.rise = 0;
    w.rules.needs.fatigue.rise = 0;
    (w.rules.combat.attack.damage, w.rules.combat.attack.hit) = ((10_000, 10_000), 10_000);
    let me = w.character().unwrap();
    let foe = ids.into_iter().find(|&id| id != me).unwrap();
    assert!(w.give(me, Item::new(FLASK, 1)));
    let (slot, _) = flask(&w, me);
    w.intent(me, Intent::Belt { slot, def: FLASK });
    w.step(15);
    (w, me, foe)
}

fn flask(w: &World, me: ActorId) -> (u16, Item) {
    let items = &w.actor(me).unwrap().items;
    let n = items.iter().position(|i| i.def == FLASK).unwrap();
    (n as u16, items[n])
}

/// Drinks from the flask: whether it was drunk.
fn drink(w: &mut World, me: ActorId) -> bool {
    let (slot, _) = flask(w, me);
    w.intent(me, Intent::Use { slot, def: FLASK });
    let mut drunk = false;
    for _ in 0..20 {
        w.step(1);
        drunk |= w.events().any(|e| {
            e == Event::Quaffed {
                who: me,
                item: FLASK,
            }
        });
    }
    drunk
}

#[test]
fn a_flask_is_kept_and_a_drink_spends_its_charges() {
    let (mut w, me, _) = corridor(false);
    let (_, full) = flask(&w, me);
    assert!(full.belt > 0, "on the belt");
    assert_eq!(full.spent, 0, "full as it's found");
    for n in 1..=3 {
        assert!(drink(&mut w, me), "drink {n}");
        let (_, now) = flask(&w, me);
        assert_eq!(now.spent, 20 * n, "a drink's charges spent");
        assert_eq!(now.count, 1, "the flask kept");
    }
    // Empty: no fourth.
    assert!(!drink(&mut w, me));
}

#[test]
fn your_kills_fill_your_flasks_and_a_holdout_fills_them_all() {
    let (mut w, me, foe) = corridor(false);
    for _ in 0..3 {
        drink(&mut w, me);
    }
    assert_eq!(flask(&w, me).1.spent, 60);
    // A kill: the rules' six charges back.
    w.intent(me, Intent::Attack { dir: Some(Dir8::N) });
    for _ in 0..20 {
        w.step(1);
    }
    assert!(w.actor(foe).unwrap().dead, "put down at a blow");
    assert_eq!(flask(&w, me).1.spent, 54);
    // On hallowed ground (the corridor's three tiles), full.
    w.hallowed = vec![Area {
        x0: 0,
        y0: 0,
        x1: 1,
        y1: 3,
        z: 0,
    }];
    w.step(1);
    assert_eq!(flask(&w, me).1.spent, 0);
}

#[test]
fn a_flask_of_life_gives_health_back_and_closes_no_wound() {
    let (mut w, me, _) = corridor(true);
    // Until the dead's blow lands: a scratch.
    for _ in 0..60 {
        w.step(1);
        if !w.actor(me).unwrap().body.wounds.is_empty() {
            break;
        }
    }
    // Its blows missing from now on, then the drink.
    w.creature_mut(0).attack.hit = 0;
    let hurt = w.actor(me).unwrap().body.health;
    assert!(!w.actor(me).unwrap().body.wounds.is_empty(), "wounded");
    assert!(drink(&mut w, me));
    w.step(10);
    let a = w.actor(me).unwrap();
    assert!(a.body.health > hurt, "health back");
    assert!(
        !a.body.wounds.is_empty(),
        "the wound still there: a potion's cure"
    );
}
