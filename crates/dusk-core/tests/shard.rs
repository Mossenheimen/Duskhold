//! Wardstone shards (`shard.rs`, the blend's: Path of Exile 2's skill gems): a shard set is your
//! spell whatever your class, paid from your own pool, and taken out it goes; what its spell
//! needs, a socket free, a spell not yours already; growing as it's cast, and harming more a
//! level; a kit's shards set as it starts; and all of it kept by a save.

use std::sync::Arc;

use dusk_core::{
    ActorId, ActorKind, Class, Defs, Element, Event, Intent, Item, ItemDef, ItemKind, Kit, Need,
    NoShard, Pool, Power, Skill, SpellDef, SpellKind, Tile, TilePos, World,
};

const BOLT: u16 = 0;
const BIG: u16 = 1;
const BOLT_SHARD: u16 = 0;
const BIG_SHARD: u16 = 1;
const WIZARD: u8 = 0;
const FIGHTER: u8 = 1;
const CLERIC: u8 = 2;

/// A bolt (6 mana, 10 points of fire) and a big one that needs Arcana 2, each with its shard; a
/// wizard (30 mana, none coming back; a bolt's shard in its kit), a fighter (no mana, no faith)
/// and a cleric (30 faith).
fn defs() -> Defs {
    let bolt = SpellDef {
        id: "bolt".into(),
        name: "Bolt".into(),
        line: "a bolt".into(),
        kind: SpellKind::Bolt,
        mana: 6_000,
        cast: 5,
        range: 8,
        radius: 0,
        light: 0,
        lasts: 0,
        noise: 0,
        boom: 0,
        damage: (100, 100),
        element: Element::Fire,
        chains: 0,
        component: None,
        requires: Vec::new(),
        attack: None,
    };
    let big = SpellDef {
        id: "big".into(),
        name: "Big".into(),
        requires: vec![(Need::Skill(Skill::Arcana), 2)],
        ..bolt.clone()
    };
    let shard = |id: &str, spell: u16| ItemDef {
        id: id.into(),
        name: id.into(),
        weight: 100,
        stack: 1,
        kind: ItemKind::Shard { spell },
        worth: 0,
    };
    let class = |id: &str| Class {
        id: id.into(),
        name: id.into(),
        learn: 1000,
        endurance: 1000,
        staggered: 1000,
        ..Class::default()
    };
    Defs {
        items: vec![shard("bolt_shard", BOLT), shard("big_shard", BIG)],
        spells: vec![bolt, big],
        classes: vec![
            Class {
                mana: 30_000,
                kit: Some(Kit {
                    wield: None,
                    pack: vec![Item::new(BOLT_SHARD, 1)],
                }),
                ..class("wizard")
            },
            class("fighter"),
            Class {
                faith: 30_000,
                ..class("cleric")
            },
        ],
        carry: 30_000,
        ..Defs::default()
    }
}

/// A field of grass at noon, the needs and stamina's coming back stilled, and you, of `class`.
fn field(class: u8) -> (World, ActorId) {
    let mut w = World::new(8);
    w.defs = Arc::new(defs());
    w.rules.clock.start = 12 * 60;
    w.rules.needs.hunger.rise = 0;
    w.rules.needs.thirst.rise = 0;
    w.rules.needs.fatigue.rise = 0;
    (w.rules.endurance.walk, w.rules.endurance.rest) = (0, 0);
    for y in -6..6 {
        for x in -6..10 {
            w.grid.set_tile(TilePos::new(x, y, 0), Tile::GRASS);
        }
    }
    let me = w
        .spawn(ActorKind::Character, TilePos::new(0, 0, 0))
        .unwrap();
    assert!(w.choose_class(me, class));
    (w, me)
}

/// Asks for an act and steps until it's over (or never began); its events.
fn act(w: &mut World, me: ActorId, intent: Intent) -> Vec<Event> {
    w.intent(me, intent);
    let mut seen = Vec::new();
    for _ in 0..60 {
        w.step(1);
        seen.extend(w.events());
        let a = w.actor(me).unwrap();
        if a.action.is_none() && a.intent == Intent::Idle {
            break;
        }
    }
    seen
}

fn slot(w: &World, me: ActorId, def: u16) -> Option<u16> {
    let items = &w.actor(me).unwrap().items;
    items.iter().position(|i| i.def == def).map(|n| n as u16)
}

/// Gives `def`'s shard and sets it (uses it); the events.
fn set(w: &mut World, me: ActorId, def: u16) -> Vec<Event> {
    assert!(w.give(me, Item::new(def, 1)));
    let slot = slot(w, me, def).unwrap();
    act(w, me, Intent::Use { slot, def })
}

fn cast(w: &mut World, me: ActorId, spell: u16) -> Vec<Event> {
    let at = TilePos::new(3, 0, 0);
    act(w, me, Intent::Cast { spell, at })
}

#[test]
fn a_shard_set_is_your_spell_whatever_your_class_and_taken_out_it_goes_with_it() {
    let (mut w, me) = field(FIGHTER);
    assert!(w.known_spells(me).is_empty());
    let seen = set(&mut w, me, BOLT_SHARD);
    assert!(seen.contains(&Event::ShardSet {
        who: me,
        item: BOLT_SHARD
    }));
    assert_eq!(w.known_spells(me), [BOLT]);
    assert!(w.powers(me).contains(&Power::Spell(BOLT)), "on the bar");
    assert_eq!(w.shards(me).len(), 1);
    assert_eq!(slot(&w, me, BOLT_SHARD), None, "out of the pack");
    // Taken out, into the pack, and the spell with it.
    let seen = act(
        &mut w,
        me,
        Intent::Unshard {
            socket: 0,
            def: BOLT_SHARD,
        },
    );
    assert!(seen.contains(&Event::ShardUnset {
        who: me,
        item: BOLT_SHARD
    }));
    assert!(w.known_spells(me).is_empty() && w.shards(me).is_empty());
    assert!(slot(&w, me, BOLT_SHARD).is_some(), "back in the pack");
}

#[test]
fn each_class_pays_a_spell_from_its_own_pool() {
    // A Wizard its mana.
    let (mut w, me) = field(WIZARD);
    assert_eq!(w.spell_cost(me, BOLT), (Pool::Mana, 6_000));
    cast(&mut w, me, BOLT);
    assert_eq!(w.mana(me), 24_000);
    // A Cleric its faith, as much.
    let (mut w, me) = field(CLERIC);
    set(&mut w, me, BOLT_SHARD);
    assert_eq!(w.spell_cost(me, BOLT), (Pool::Faith, 6_000));
    cast(&mut w, me, BOLT);
    assert_eq!(w.faith(me), 24_000);
    // Anyone else its stamina, twice as much: 6 mana, 12 points.
    let (mut w, me) = field(FIGHTER);
    set(&mut w, me, BOLT_SHARD);
    assert_eq!(w.spell_cost(me, BOLT), (Pool::Stamina, 120));
    let full = w.actor(me).unwrap().body.endurance;
    let seen = cast(&mut w, me, BOLT);
    assert!(seen.iter().any(|e| matches!(e, Event::Cast { .. })));
    assert_eq!(w.actor(me).unwrap().body.endurance, full - 120);
}

#[test]
fn a_shard_wants_what_its_spell_needs_a_socket_free_and_a_spell_not_yours() {
    // A spell that needs Arcana 2: not set, and the shard still in the pack.
    let (mut w, me) = field(FIGHTER);
    assert!(w.give(me, Item::new(BIG_SHARD, 1)));
    let s = slot(&w, me, BIG_SHARD).unwrap();
    assert_eq!(
        w.can_set_shard(me, s, BIG_SHARD),
        Err(NoShard::Needs(Need::Skill(Skill::Arcana), 2))
    );
    act(
        &mut w,
        me,
        Intent::Use {
            slot: s,
            def: BIG_SHARD,
        },
    );
    assert!(w.shards(me).is_empty() && slot(&w, me, BIG_SHARD).is_some());
    // No socket free.
    let (mut w, me) = field(FIGHTER);
    w.rules.shards.sockets = 0;
    assert!(w.give(me, Item::new(BOLT_SHARD, 1)));
    let s = slot(&w, me, BOLT_SHARD).unwrap();
    assert_eq!(w.can_set_shard(me, s, BOLT_SHARD), Err(NoShard::NoSocket));
    // A spell that's yours already: a Wizard's kit set its bolt.
    let (mut w, me) = field(WIZARD);
    assert!(w.give(me, Item::new(BOLT_SHARD, 1)));
    let s = slot(&w, me, BOLT_SHARD).unwrap();
    assert_eq!(w.can_set_shard(me, s, BOLT_SHARD), Err(NoShard::Known));
}

#[test]
fn a_shard_grows_as_its_spell_is_cast_and_harms_more_a_level() {
    let (mut w, me) = field(WIZARD);
    w.rules.shards.levels = [2, 4, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(w.spell_harm(me, BOLT), (100, 100));
    cast(&mut w, me, BOLT);
    let seen = cast(&mut w, me, BOLT);
    assert!(seen.contains(&Event::ShardGrew {
        who: me,
        item: BOLT_SHARD,
        level: 2
    }));
    let shard = w.shards(me)[0];
    assert_eq!((shard.grown, w.shard_level(&shard)), (2, 2));
    assert_eq!(w.shard_next(&shard), Some(4));
    assert_eq!(w.spell_harm(me, BOLT), (110, 110), "a tenth more");
    // Its card says so.
    let card = w.card(&shard, Some(me));
    let says = |name: &str, value: &str| card.iter().any(|l| l.text == name && l.value == value);
    assert!(says("Level", "2 (2 / 4)"), "{card:?}");
    assert!(says("Costs", "6 mana"));
}

#[test]
fn a_wizards_kit_sets_its_shards_as_it_starts() {
    let (w, me) = field(WIZARD);
    assert_eq!(w.shards(me).len(), 1);
    assert_eq!(w.shards(me)[0].def, BOLT_SHARD);
    assert_eq!(w.known_spells(me), [BOLT]);
    assert_eq!(slot(&w, me, BOLT_SHARD), None, "set, not carried");
}

#[cfg(feature = "save")]
#[test]
fn set_shards_and_what_they_grew_outlast_a_save() {
    let (mut w, me) = field(WIZARD);
    cast(&mut w, me, BOLT);
    let bytes = w.save("test", &[]);
    let mut back = World::new(8);
    back.defs = Arc::new(defs());
    back.restore(&bytes).unwrap();
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.shards(me), w.shards(me));
    assert_eq!(back.shards(me)[0].grown, 1);
}
