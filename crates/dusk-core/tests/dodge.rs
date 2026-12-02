//! The dodge roll (`dodge.rs`, Path of Exile 2's): two tiles along its way for stamina, a wall
//! stopping it, none out of breath; out of a tell's reach the blow misses; it cuts a recovery
//! short, never a wind-up.

use dusk_core::{ActionKind, ActorId, Dir8, Event, Intent, TilePos, World};

/// A field, you in its middle, nobody else; the needs stilled.
fn field() -> (World, ActorId) {
    let (mut w, _) = World::from_text(
        1,
        "\
+-+-+-+-+-+-+-+
|. . . . . . .|
+             +
|. . . . . . .|
+             +
|. . . @ . . .|
+             +
|. . . . . . .|
+             +
|. . . . . . .|
+-+-+-+-+-+-+-+
",
    )
    .unwrap();
    w.rules.needs.hunger.rise = 0;
    w.rules.needs.thirst.rise = 0;
    w.rules.needs.fatigue.rise = 0;
    let me = w.character().unwrap();
    (w, me)
}

/// Asks for a roll and steps until it's done.
fn roll(w: &mut World, me: ActorId, dir: Dir8) -> Vec<Event> {
    w.intent(me, Intent::Dodge { dir });
    let mut seen = Vec::new();
    for _ in 0..20 {
        w.step(1);
        seen.extend(w.events());
        let a = w.actor(me).unwrap();
        if a.action.is_none() && a.intent == Intent::Idle {
            break;
        }
    }
    seen
}

#[test]
fn a_roll_carries_you_two_tiles_its_way_for_stamina() {
    let (mut w, me) = field();
    // None back while it rolls, so its cost is all that's seen.
    (w.rules.endurance.walk, w.rules.endurance.rest) = (0, 0);
    let before = w.actor(me).unwrap().body.endurance;
    let seen = roll(&mut w, me, Dir8::E);
    let a = w.actor(me).unwrap();
    assert_eq!(a.pos, TilePos::new(5, 2, 0), "two tiles east");
    assert_eq!(a.offset, (0, 0), "to the middle of its tile");
    assert_eq!(a.facing, Dir8::E);
    assert_eq!(before - a.body.endurance, w.rules.dodge.endurance);
    assert!(seen.contains(&Event::Rolled {
        who: me,
        dir: Dir8::E
    }));
    // A diagonal goes as far, not further: about a tile and a half each way.
    let (mut w, me) = field();
    roll(&mut w, me, Dir8::SE);
    let a = w.actor(me).unwrap();
    let (dx, dy) = (
        (a.pos.x - 3) * 1000 + a.offset.0,
        (a.pos.y - 2) * 1000 + a.offset.1,
    );
    assert!((1400..=1420).contains(&dx) && dx == dy, "({dx}, {dy})");
}

#[test]
fn a_wall_stops_a_roll_short_of_it() {
    let (mut w, me) = field();
    w.grid
        .set_edge(TilePos::new(4, 2, 0), Dir8::E, dusk_core::Edge::Wall);
    roll(&mut w, me, Dir8::E);
    let a = w.actor(me).unwrap();
    assert_eq!(a.pos, TilePos::new(4, 2, 0), "one tile, then the wall");
    assert_eq!(a.offset.0, 250, "a quarter of a tile short of it");
}

#[test]
fn out_of_breath_theres_no_roll() {
    let (mut w, me) = field();
    let mut rolls = 0;
    while w.can_roll(me).is_some() {
        roll(&mut w, me, if rolls % 2 == 0 { Dir8::W } else { Dir8::E });
        rolls += 1;
        assert!(rolls < 30, "breath never ran out");
    }
    assert!(w.actor(me).unwrap().body.exhausted);
    assert!(rolls >= 9, "ten points a roll: {rolls}");
    let at = w.actor(me).unwrap().pos;
    let seen = roll(&mut w, me, Dir8::W);
    assert_eq!(w.actor(me).unwrap().pos, at, "it stays put");
    assert!(!seen.iter().any(|e| matches!(e, Event::Rolled { .. })));
}

/// A corridor running south: one of the dead at its north end, facing you beside it, its blows
/// always landing; no grabs.
fn corridor() -> (World, ActorId, ActorId) {
    let (mut w, ids) = World::from_text(
        1,
        "\
+-+
|z|
+ +
|@|
+ +
|.|
+ +
|.|
+ +
|.|
+-+
",
    )
    .unwrap();
    let z = w.creature_mut(0);
    z.wander = 0;
    z.attack.hit = 10_000;
    (w.rules.combat.grab, w.rules.combat.parting_grab) = (0, 0);
    let me = w.character().unwrap();
    let foe = ids.into_iter().find(|&id| id != me).unwrap();
    (w, me, foe)
}

#[test]
fn a_roll_out_of_a_tells_reach_makes_the_blow_miss() {
    let (mut w, me, foe) = corridor();
    // Until it leans in to strike.
    for _ in 0..60 {
        w.step(1);
        if w.actor(foe)
            .unwrap()
            .action
            .is_some_and(|a| a.kind == ActionKind::Attack && a.winding_up())
        {
            break;
        }
    }
    assert!(
        w.actor(foe).unwrap().action.is_some(),
        "it leaned in to strike"
    );
    let mut seen = roll(&mut w, me, Dir8::S);
    for _ in 0..20 {
        w.step(1);
        seen.extend(w.events());
    }
    assert!(seen.contains(&Event::Missed {
        who: foe,
        at: TilePos::new(0, 1, 0)
    }));
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, Event::Struck { target, .. } if *target == me)),
        "nothing landed on you"
    );
}

#[test]
fn a_roll_cuts_a_recovery_short_but_never_a_wind_up() {
    let (mut w, me) = field();
    w.intent(me, Intent::Attack { dir: Some(Dir8::N) });
    w.step(1);
    // Asked for in the wind-up: the swing goes on to its strike.
    w.intent(me, Intent::Dodge { dir: Dir8::S });
    let swing = w.actor(me).unwrap().action.unwrap();
    assert_eq!(swing.kind, ActionKind::Attack);
    let mut ticks = 0;
    loop {
        w.step(1);
        ticks += 1;
        let now = w.actor(me).unwrap().action;
        if now.is_some_and(|a| matches!(a.kind, ActionKind::Dodge { .. })) {
            break;
        }
        assert!(ticks < 30, "never rolled");
    }
    // It rolled once the strike was made, before the recovery was out.
    assert!(
        ticks >= swing.strike - 1,
        "{ticks} against {}",
        swing.strike
    );
    assert!(ticks < swing.length - 1, "{ticks} against {}", swing.length);
}
