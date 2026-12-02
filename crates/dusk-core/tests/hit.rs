//! One hit (`hit.rs`, the blend's second foundation): each element's harm lands as much as the
//! one it lands on takes of it (the dead's resistances by kind), holy harm is the dead's only,
//! and nothing lands on the dead.

use dusk_core::{ActorId, Dir8, Element, Hit, Intent, World};

/// One of the dead in a room, alone.
fn alone() -> (World, ActorId) {
    let (w, ids) = World::from_text(
        1,
        "\
+-+-+
|z .|
+-+-+
",
    )
    .unwrap();
    (w, ids[0])
}

#[test]
fn each_element_lands_as_much_as_its_kind_takes_of_it() {
    let (mut w, z) = alone();
    // Fire half again, a quarter of cold, all of lightning, none of the holy.
    w.creature_mut(0).elements = [1500, 250, 1000, 0];
    assert_eq!(Element::ALL.map(|e| w.takes(z, e)), [1500, 250, 1000, 0]);
    let before = w.actor(z).unwrap().body.health;
    let fire = w.deal(None, z, Hit::of(Element::Fire, 100));
    assert_eq!((fire.total(), fire.element(Element::Fire)), (150, 150));
    assert_eq!(w.actor(z).unwrap().body.health, before - 150);
    assert_eq!(w.deal(None, z, Hit::of(Element::Cold, 100)).total(), 25);
    // Physical harm is the striker's to work out (bone's turning, armour's): all of it here.
    let mixed = w.deal(None, z, Hit::physical(40).with(Element::Lightning, 20));
    assert_eq!((mixed.physical, mixed.total()), (40, 60));
    assert_eq!(w.deal(None, z, Hit::of(Element::Holy, 100)).total(), 0);
    assert_eq!(w.actor(z).unwrap().body.health, before - 150 - 25 - 60);
}

#[test]
fn holy_harm_is_the_deads_only() {
    let (mut w, z) = alone();
    assert_eq!(w.deal(None, z, Hit::of(Element::Holy, 100)).total(), 100);
    // A wild kind (a wolf, a deer) takes none, whatever its numbers say.
    w.creature_mut(0).wild = true;
    assert_eq!(w.takes(z, Element::Holy), 0);
    assert_eq!(w.deal(None, z, Hit::of(Element::Holy, 100)).total(), 0);
    assert_eq!(w.deal(None, z, Hit::of(Element::Fire, 100)).total(), 100);
}

#[test]
fn deal_kills_nobody_and_nothing_lands_on_the_dead() {
    let (mut w, z) = alone();
    let all = w.actor(z).unwrap().body.health;
    assert_eq!(w.deal(None, z, Hit::physical(all)).total(), all);
    // Its health gone, but `deal` kills nobody: each caller does, as it tells what happened.
    let a = w.actor(z).unwrap();
    assert_eq!((a.body.health, a.dead), (0, false));
    // Put down by a blow, nothing more lands on it.
    let (mut w, ids) = World::from_text(
        1,
        "+-+-+
|z @|
+-+-+
",
    )
    .unwrap();
    let me = w.character().unwrap();
    let z = ids.into_iter().find(|&id| id != me).unwrap();
    w.creature_mut(0).wander = 0;
    (w.rules.combat.attack.damage, w.rules.combat.attack.hit) = ((10_000, 10_000), 10_000);
    w.intent(me, Intent::Attack { dir: Some(Dir8::W) });
    w.step(20);
    assert!(w.actor(z).unwrap().dead, "put down at a blow");
    assert_eq!(w.deal(None, z, Hit::of(Element::Fire, 100)), Hit::default());
}
