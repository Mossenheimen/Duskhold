//! Statuses (`status.rs`, the blend's third foundation): Path of Exile 2's ailments, brought on by
//! the elements as they land. Fire ignites and burns, cold chills and builds frost to a freeze,
//! lightning shocks; the frozen are helpless and shatter, the shocked take more.

use dusk_core::{ActorId, Ailment, Dir8, Element, Event, GetUp, Hit, Intent, Remains, Stat, World};

/// One of the dead (300 health: 30 points) beside you, in a room.
fn beside() -> (World, ActorId, ActorId) {
    let (mut w, ids) = World::from_text(
        1,
        "\
+-+-+
|z @|
+-+-+
",
    )
    .unwrap();
    let me = w.character().unwrap();
    let z = ids.into_iter().find(|&id| id != me).unwrap();
    let c = w.creature_mut(0);
    (c.wander, c.attack.hit) = (0, 0);
    w.rules.needs.hunger.rise = 0;
    w.rules.needs.thirst.rise = 0;
    (w.rules.combat.grab, w.rules.combat.parting_grab) = (0, 0);
    (w, me, z)
}

fn health(w: &World, id: ActorId) -> i32 {
    w.actor(id).unwrap().body.health
}

fn afflicted(w: &mut World, who: ActorId, ailment: Ailment) -> bool {
    w.events().any(
        |e| matches!(e, Event::Afflicted { who: x, ailment: a, .. } if x == who && a == ailment),
    )
}

#[test]
fn fire_ignites_by_chance_and_burns_its_share_over_time() {
    let (mut w, _, z) = beside();
    // A hit for a tenth of its health ignites it every time.
    w.rules.ailments.ignite = 100_000;
    let full = health(&w, z);
    w.deal(None, z, Hit::of(Element::Fire, 30));
    assert!(w.ailing(z, Ailment::Burning));
    assert!(afflicted(&mut w, z, Ailment::Burning));
    // Four fifths of the fire again, over its four seconds, all of it by the end.
    w.step(40);
    assert_eq!(health(&w, z), full - 30 - 24);
    assert!(!w.ailing(z, Ailment::Burning), "burnt out");
    // Without the rule's help, a hit for a tenth of its health ignites one time in ten: over many
    // seeds, some and not all.
    let lit = (0..40u64)
        .filter(|&seed| {
            let (mut w, _, z) = beside();
            w.seed = seed;
            w.deal(None, z, Hit::of(Element::Fire, 30));
            w.ailing(z, Ailment::Burning)
        })
        .count();
    assert!((1..20).contains(&lit), "{lit} in 40");
}

#[test]
fn a_burn_that_puts_one_down_burns_on_as_a_body() {
    let (mut w, me, z) = beside();
    (w.rules.ailments.ignite, w.rules.ailments.burn) = (1_000_000, 2000);
    // Left with 4 points, then set burning for 4 more over four seconds.
    w.deal(Some(me), z, Hit::physical(health(&w, z) - 40));
    w.deal(Some(me), z, Hit::of(Element::Fire, 20));
    assert!(w.ailing(z, Ailment::Burning));
    let mut died = false;
    for _ in 0..40 {
        w.step(1);
        died |= w.events().any(|e| e == Event::Died { who: z });
    }
    let a = w.actor(z).unwrap();
    assert!(died && a.dead, "put down by the burn");
    assert!(
        matches!(a.remains, Remains::Burning { .. }),
        "the body burns on: it won't get up"
    );
    assert!(w.statuses(z).is_empty(), "what worked on it ends with it");
}

#[test]
fn cold_chills_by_how_much_and_builds_frost_to_a_freeze() {
    let (mut w, _, z) = beside();
    // A fifth of its health in cold: a fifth slower, its pace, swings and words.
    w.deal(None, z, Hit::of(Element::Cold, 60));
    assert!(w.ailing(z, Ailment::Chilled));
    for stat in [Stat::MoveSpeed, Stat::AttackSpeed, Stat::CastSpeed] {
        assert_eq!(w.stat(z, &[stat], 1000), 800, "{stat:?}");
    }
    // Twice the cold builds up as frost: 120 of its 300.
    let frost = |w: &World| {
        w.statuses(z)
            .iter()
            .find(|s| s.kind == Ailment::Frost)
            .map_or(0, |s| s.magnitude)
    };
    assert_eq!(frost(&w), 120);
    // A harder hit chills harder, never more than half.
    w.deal(None, z, Hit::of(Element::Cold, 20));
    assert_eq!(frost(&w), 160);
    assert_eq!(
        w.stat(z, &[Stat::MoveSpeed], 1000),
        800,
        "the stronger chill"
    );
    // Frost that reaches its health freezes it, and the frost is spent.
    w.deal(None, z, Hit::of(Element::Cold, 70));
    assert!(w.is_frozen(z));
    assert!(afflicted(&mut w, z, Ailment::Frozen));
    assert_eq!(frost(&w), 0);
    // Frost with no more cold fades.
    let (mut w, _, z) = beside();
    w.deal(None, z, Hit::of(Element::Cold, 30));
    w.step(31);
    assert!(w.statuses(z).is_empty(), "the chill and the frost gone");
}

#[test]
fn the_frozen_stop_what_they_were_doing_and_stand_still_until_they_thaw() {
    let (mut w, me, z) = beside();
    // It leans in to strike you; frozen, the blow never comes.
    w.creature_mut(0).attack.hit = 10_000;
    w.intent(z, Intent::Attack { dir: Some(Dir8::E) });
    w.step(2);
    assert!(w.actor(z).unwrap().action.is_some(), "winding up");
    w.deal(None, z, Hit::of(Element::Cold, 160));
    assert!(w.is_frozen(z));
    let at = w.actor(z).unwrap().pos;
    for _ in 0..19 {
        w.step(1);
        let a = w.actor(z).unwrap();
        assert!(a.action.is_none() && a.pos == at, "still");
        assert!(
            !w.events()
                .any(|e| matches!(e, Event::Struck { who, .. } if who == z))
        );
    }
    w.step(1);
    assert!(!w.is_frozen(z), "thawed after its two seconds");
    // And it goes on: it strikes you again.
    w.intent(z, Intent::Attack { dir: Some(Dir8::E) });
    let mut struck = false;
    for _ in 0..30 {
        w.step(1);
        struck |= w
            .events()
            .any(|e| matches!(e, Event::Struck { who, target, .. } if who == z && target == me));
    }
    assert!(struck);
}

#[test]
fn a_blow_on_one_frozen_always_lands_and_put_down_frozen_it_shatters() {
    // Your fists never land, but put it down at a blow; it always gets up, unless...
    let fight = |freeze: bool| {
        let (mut w, me, z) = beside();
        (w.rules.combat.attack.damage, w.rules.combat.attack.hit) = ((10_000, 10_000), 0);
        w.creature_mut(0).get_up = GetUp {
            chance: 10_000,
            after: (600, 600),
        };
        // Turned to you (its own blows never land), so yours is no sneak attack.
        w.intent(z, Intent::Attack { dir: Some(Dir8::E) });
        w.step(1);
        if freeze {
            w.deal(None, z, Hit::of(Element::Cold, 160));
        }
        w.intent(me, Intent::Attack { dir: Some(Dir8::W) });
        let mut seen = Vec::new();
        for _ in 0..12 {
            w.step(1);
            seen.extend(w.events());
        }
        (w, z, seen)
    };
    let (w, z, seen) = fight(false);
    assert!(!w.actor(z).unwrap().dead, "a miss");
    assert!(seen.iter().any(|e| matches!(e, Event::Missed { .. })));
    let (w, z, seen) = fight(true);
    let a = w.actor(z).unwrap();
    assert!(a.dead, "frozen, the blow lands");
    assert!(seen.contains(&Event::Shattered { who: z }));
    assert_eq!(a.remains, Remains::Lying, "shattered: it won't get up");
}

#[test]
fn lightning_shocks_by_chance_and_the_shocked_take_more_of_every_hit() {
    let (mut w, _, z) = beside();
    w.rules.ailments.shock = 1_000_000;
    w.deal(None, z, Hit::of(Element::Lightning, 30));
    assert!(w.ailing(z, Ailment::Shocked));
    assert!(afflicted(&mut w, z, Ailment::Shocked));
    // A fifth more of every hit, whatever its kind.
    assert_eq!(w.deal(None, z, Hit::physical(100)).total(), 120);
    assert_eq!(w.deal(None, z, Hit::of(Element::Fire, 50)).total(), 60);
    // For its four seconds.
    w.step(40);
    assert!(!w.ailing(z, Ailment::Shocked));
    assert_eq!(w.deal(None, z, Hit::physical(100)).total(), 100);
}

#[test]
fn harm_over_time_brings_on_nothing_and_a_dying_hit_nothing_either() {
    let (mut w, _, z) = beside();
    w.rules.ailments.ignite = 1_000_000;
    w.deal(None, z, Hit::of(Element::Cold, 60).over_time());
    w.deal(None, z, Hit::of(Element::Fire, 30).over_time());
    assert!(w.statuses(z).is_empty());
    // A hit that takes all its health brings nothing on: it's put down, not burning.
    let all = health(&w, z);
    w.deal(None, z, Hit::of(Element::Fire, all));
    assert!(w.statuses(z).is_empty());
}
