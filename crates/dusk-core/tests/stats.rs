//! Stats and modifiers (`stats.rs`, the blend's first foundation): Path of Exile's sum (added,
//! then all the increased together, then each more), a talent's and gear's modifiers changing
//! what each system works out, and their words on a card.

use std::sync::Arc;

use dusk_core::stats::apply;
use dusk_core::{
    ActorId, Class, Defs, Dir8, Intent, ModKind, Modifier, Stat, Talent, Tile, TilePos, World,
};

fn m(stat: Stat, kind: ModKind, value: i32) -> Modifier {
    Modifier { stat, kind, value }
}

#[test]
fn added_then_all_the_increased_together_then_each_more() {
    let mods = [
        m(Stat::Damage, ModKind::Added, 20),
        m(Stat::Damage, ModKind::Increased, 200),
        m(Stat::AttackDamage, ModKind::Increased, 100),
        m(Stat::Damage, ModKind::More, 500),
        m(Stat::SpellDamage, ModKind::Increased, 900),
    ];
    // A blow asks for damage and attack damage, not spell damage: (100 + 20) x 1.3 x 1.5.
    assert_eq!(apply(100, &mods, &[Stat::Damage, Stat::AttackDamage]), 234);
    // Two mores multiply; reduced past nothing is nothing.
    let more = [
        m(Stat::Damage, ModKind::More, 500),
        m(Stat::Damage, ModKind::More, 500),
    ];
    assert_eq!(apply(100, &more, &[Stat::Damage]), 225);
    let gone = [m(Stat::MoveSpeed, ModKind::Increased, -1500)];
    assert_eq!(apply(100, &gone, &[Stat::MoveSpeed]), 0);
    assert_eq!(apply(100, &[], &[Stat::MoveSpeed]), 100, "none: as it was");
}

#[test]
fn a_modifier_reads_as_path_of_exiles_do() {
    let words = |s, k, v| m(s, k, v).words();
    assert_eq!(
        words(Stat::MoveSpeed, ModKind::Increased, 80),
        "8% increased movement speed"
    );
    assert_eq!(
        words(Stat::StaminaCost, ModKind::Increased, -150),
        "15% reduced stamina costs"
    );
    assert_eq!(words(Stat::Damage, ModKind::More, 200), "20% more damage");
    assert_eq!(
        words(Stat::Damage, ModKind::More, -125),
        "12.5% less damage"
    );
    assert_eq!(
        words(Stat::MaxLife, ModKind::Added, 120),
        "+12 to maximum life"
    );
    // Rolled within its tier: at 120% of the data's.
    assert_eq!(
        m(Stat::MoveSpeed, ModKind::Increased, 80)
            .scaled(1200)
            .value,
        96
    );
}

/// A class with one talent, the modifiers `mods`: its first pick, at level 2.
fn picked(mods: Vec<Modifier>) -> (World, ActorId) {
    let mut w = World::new(5);
    w.defs = Arc::new(Defs {
        classes: vec![Class {
            id: "tester".into(),
            name: "Tester".into(),
            learn: 1000,
            endurance: 1000,
            staggered: 1000,
            talents: vec![0],
            ..Class::default()
        }],
        talents: vec![Talent {
            id: "built".into(),
            name: "Built".into(),
            mods,
            ..Talent::default()
        }],
        ..Defs::default()
    });
    w.rules.needs.hunger.rise = 0;
    w.rules.needs.thirst.rise = 0;
    w.rules.needs.fatigue.rise = 0;
    for y in -5..5 {
        for x in -5..10 {
            w.grid.set_tile(TilePos::new(x, y, 0), Tile::GRASS);
        }
    }
    let me = w
        .spawn(dusk_core::ActorKind::Character, TilePos::new(0, 0, 0))
        .unwrap();
    w.gain_deeds(me, 30_000);
    assert!(w.choose_talent(me, 0), "level 2: its one talent offered");
    (w, me)
}

#[test]
fn a_talents_modifiers_change_what_the_systems_work_out() {
    let (plain, me) = picked(Vec::new());
    let (built, _) = picked(vec![
        m(Stat::MaxLife, ModKind::Added, 100),
        m(Stat::MoveSpeed, ModKind::Increased, 200),
        m(Stat::AttackSpeed, ModKind::Increased, 1000),
        m(Stat::StaminaCost, ModKind::Increased, -500),
    ]);
    // Ten more health.
    assert_eq!(built.max_health(me), plain.max_health(me) + 100);
    // A swing twice as quick.
    let (a, b) = (plain.swing(me), built.swing(me));
    assert_eq!(b.wind_up, (a.wind_up / 2).max(1));
    assert_eq!(b.recovery, a.recovery / 2);
    // A fifth quicker on your feet: a tick's walk east.
    let walked = |mut w: World| {
        w.intent(
            me,
            Intent::Move {
                dir: Dir8::E,
                run: false,
            },
        );
        w.step(1);
        w.actor(me).unwrap().offset.0
    };
    let (slow, quick) = (walked(plain.clone()), walked(built.clone()));
    assert_eq!(quick, slow * 6 / 5, "{quick} against {slow}");
    // A swing at nothing costs half the stamina.
    let swung = |mut w: World| {
        let before = w.actor(me).unwrap().body.endurance;
        w.intent(me, Intent::Attack { dir: Some(Dir8::N) });
        w.step(1);
        before - w.actor(me).unwrap().body.endurance
    };
    let (dear, cheap) = (swung(plain), swung(built));
    assert!(dear > 0);
    assert_eq!(cheap, dear / 2);
}
