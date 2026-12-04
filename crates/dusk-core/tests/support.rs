//! Support shards (`support.rs`, the blend's: Path of Exile 2's support gems): set into a skill
//! shard whose spell they fit by its tags, they stay in it and change that spell (harm, cost,
//! words, reach, leaps); refused for a spell they don't fit, twice, or with no socket free; a
//! shard's support sockets grow with it; and a save keeps them.

use std::sync::Arc;

use dusk_core::{
    ActorId, ActorKind, Class, Defs, Element, Event, Intent, Item, ItemDef, ItemKind, Kit,
    NoSupport, Pool, SpellDef, SpellKind, SupportDef, Tag, Tile, TilePos, World,
};

const BOLT: u16 = 0;
const BURST: u16 = 1;
const BOLT_SHARD: u16 = 0;
const BURST_SHARD: u16 = 1;
const CHAINING: u16 = 2;
const EMPOWERED: u16 = 3;
const WIDENED: u16 = 4;
const SWIFT: u16 = 5;

/// A bolt (6 mana, 10 points of fire, 10 ticks of words) and a burst (a fireball, 1 tile), each
/// with its shard; four supports, each its item: Chaining (a bolt's, a leap more, a tenth less
/// harm, three tenths more cost), Empowered (a quarter more harm, four tenths more cost), Widened
/// (a burst's or a zone's, a tile more) and Swift (any spell's, words a fifth quicker); a wizard
/// with both shards in its kit, 60 mana.
fn defs() -> Defs {
    let bolt = SpellDef {
        id: "bolt".into(),
        name: "Bolt".into(),
        line: String::new(),
        kind: SpellKind::Bolt,
        mana: 6_000,
        cast: 10,
        range: 8,
        radius: 0,
        light: 0,
        lasts: 0,
        noise: 4,
        boom: 0,
        damage: (100, 100),
        element: Element::Fire,
        chains: 0,
        component: None,
        requires: Vec::new(),
        attack: None,
    };
    let burst = SpellDef {
        id: "burst".into(),
        name: "Burst".into(),
        kind: SpellKind::Fireball,
        radius: 1,
        ..bolt.clone()
    };
    let support = |id: &str, tags: Vec<Tag>| SupportDef {
        id: id.into(),
        name: id.into(),
        line: String::new(),
        tags,
        ..SupportDef::default()
    };
    let item = |id: &str, kind: ItemKind| ItemDef {
        id: id.into(),
        name: id.into(),
        weight: 100,
        stack: 1,
        kind,
        worth: 0,
    };
    Defs {
        items: vec![
            item("bolt_shard", ItemKind::Shard { spell: BOLT }),
            item("burst_shard", ItemKind::Shard { spell: BURST }),
            item("chaining", ItemKind::Support { support: 0 }),
            item("empowered", ItemKind::Support { support: 1 }),
            item("widened", ItemKind::Support { support: 2 }),
            item("swift", ItemKind::Support { support: 3 }),
        ],
        spells: vec![bolt, burst],
        supports: vec![
            SupportDef {
                leaps: 1,
                harm: -100,
                cost: 300,
                ..support("chaining", vec![Tag::Projectile])
            },
            SupportDef {
                harm: 250,
                cost: 400,
                ..support("empowered", vec![Tag::Harm])
            },
            SupportDef {
                area: 1,
                cost: 300,
                ..support("widened", vec![Tag::Area, Tag::Zone])
            },
            SupportDef {
                cast: -200,
                ..support("swift", vec![Tag::Spell])
            },
        ],
        classes: vec![Class {
            id: "wizard".into(),
            name: "wizard".into(),
            learn: 1000,
            endurance: 1000,
            staggered: 1000,
            mana: 60_000,
            kit: Some(Kit {
                wield: None,
                pack: vec![Item::new(BOLT_SHARD, 1), Item::new(BURST_SHARD, 1)],
            }),
            ..Class::default()
        }],
        carry: 30_000,
        ..Defs::default()
    }
}

/// A field of grass at noon, the needs stilled, and you, a wizard with the bolt in your first
/// socket and the burst in your second.
fn field() -> (World, ActorId) {
    let mut w = World::new(8);
    w.defs = Arc::new(defs());
    w.rules.clock.start = 12 * 60;
    w.rules.needs.hunger.rise = 0;
    w.rules.needs.thirst.rise = 0;
    w.rules.needs.fatigue.rise = 0;
    for y in -6..6 {
        for x in -6..12 {
            w.grid.set_tile(TilePos::new(x, y, 0), Tile::GRASS);
        }
    }
    let me = w
        .spawn(ActorKind::Character, TilePos::new(0, 0, 0))
        .unwrap();
    assert!(w.choose_class(me, 0));
    (w, me)
}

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

/// Gives `def` and uses it: into the first set shard it fits.
fn support(w: &mut World, me: ActorId, def: u16) -> Vec<Event> {
    assert!(w.give(me, Item::new(def, 1)));
    let slot = slot(w, me, def).unwrap();
    act(w, me, Intent::Use { slot, def })
}

#[test]
fn a_support_goes_into_a_shard_whose_spell_it_fits_and_stays_in_it() {
    let (mut w, me) = field();
    // A bolt's: into the bolt's shard (the first socket), not the burst's.
    let seen = support(&mut w, me, CHAINING);
    assert!(seen.contains(&Event::Supported {
        who: me,
        item: CHAINING
    }));
    assert_eq!(w.supports_in(&w.shards(me)[0]), [CHAINING]);
    assert!(w.supports_in(&w.shards(me)[1]).is_empty());
    assert_eq!(slot(&w, me, CHAINING), None, "out of the pack");
    // An area's: past the bolt, into the burst's.
    support(&mut w, me, WIDENED);
    assert_eq!(w.supports_in(&w.shards(me)[1]), [WIDENED]);
    // Taken out of the shard, into the pack; the shard taken out keeps the rest.
    let seen = act(&mut w, me, Intent::Unsupport { socket: 0, at: 0 });
    assert!(seen.contains(&Event::Unsupported {
        who: me,
        item: CHAINING
    }));
    assert!(w.supports_in(&w.shards(me)[0]).is_empty());
    assert!(slot(&w, me, CHAINING).is_some());
    act(
        &mut w,
        me,
        Intent::Unshard {
            socket: 1,
            def: BURST_SHARD,
        },
    );
    let s = slot(&w, me, BURST_SHARD).unwrap();
    let shard = w.actor(me).unwrap().items[usize::from(s)];
    assert_eq!(w.supports_in(&shard), [WIDENED], "it stays in the shard");
}

#[test]
fn a_support_wants_a_spell_it_fits_a_socket_free_and_to_be_there_once() {
    let (mut w, me) = field();
    // Widened fits no bolt; the burst's shard it does.
    assert!(w.give(me, Item::new(WIDENED, 1)));
    let s = slot(&w, me, WIDENED).unwrap();
    assert_eq!(w.can_support(me, 0, s, WIDENED), Err(NoSupport::Unfit));
    assert_eq!(w.support_target(me, s, WIDENED), Ok(1));
    // Twice in one shard: no.
    support(&mut w, me, SWIFT);
    assert!(w.give(me, Item::new(SWIFT, 1)));
    let s = slot(&w, me, SWIFT).unwrap();
    assert_eq!(w.can_support(me, 0, s, SWIFT), Err(NoSupport::Twice));
    // Its sockets full: two at first.
    support(&mut w, me, EMPOWERED);
    assert!(w.give(me, Item::new(CHAINING, 1)));
    let s = slot(&w, me, CHAINING).unwrap();
    assert_eq!(w.can_support(me, 0, s, CHAINING), Err(NoSupport::Full));
}

#[test]
fn supports_change_the_spell_they_are_in() {
    let (mut w, me) = field();
    assert_eq!(w.spell_harm(me, BOLT), (100, 100));
    assert_eq!(w.spell_cost(me, BOLT), (Pool::Mana, 6_000));
    assert_eq!(w.cast_ticks(me, BOLT), 10);
    support(&mut w, me, EMPOWERED);
    support(&mut w, me, SWIFT);
    // A quarter more harm; four tenths more cost; words a fifth quicker.
    assert_eq!(w.spell_harm(me, BOLT), (125, 125));
    assert_eq!(w.spell_cost(me, BOLT), (Pool::Mana, 8_400));
    assert_eq!(w.cast_ticks(me, BOLT), 8);
    // And only the spell they're in: the burst's as it was.
    assert_eq!(w.spell_harm(me, BURST), (100, 100));
    // Widened: the burst a tile further.
    assert_eq!(w.spell_radius(me, BURST), 1);
    support(&mut w, me, WIDENED);
    assert_eq!(w.spell_radius(me, BURST), 2);
}

#[test]
fn a_chaining_bolt_leaps_on_to_the_next() {
    let (mut w, me) = field();
    w.rules.ailments.ignite = 0; // its fire burning nobody: only the leap's harm counted
    support(&mut w, me, CHAINING);
    let near = w
        .spawn(ActorKind::Creature(0), TilePos::new(2, 0, 0))
        .unwrap();
    let next = w
        .spawn(ActorKind::Creature(0), TilePos::new(4, 1, 0))
        .unwrap();
    let full = w.actor(near).unwrap().body.health;
    let at = TilePos::new(2, 0, 0);
    let seen = act(&mut w, me, Intent::Cast { spell: BOLT, at });
    assert!(seen.contains(&Event::Leapt {
        who: me,
        from: near,
        to: next
    }));
    // A tenth less harm, on each.
    assert_eq!(w.actor(near).unwrap().body.health, full - 90);
    assert_eq!(w.actor(next).unwrap().body.health, full - 90);
}

#[test]
fn a_shards_support_sockets_grow_with_it() {
    let (mut w, me) = field();
    w.rules.shards.levels = [1, 2, 3, 4, 5, 6, 7, 8, 9];
    let shard = |w: &World| w.shards(me)[0];
    assert_eq!(w.support_sockets(&shard(&w)), 2);
    // Four casts: level 5, a socket more.
    for _ in 0..4 {
        act(
            &mut w,
            me,
            Intent::Cast {
                spell: BOLT,
                at: TilePos::new(3, 0, 0),
            },
        );
    }
    assert_eq!(w.shard_level(&shard(&w)), 5);
    assert_eq!(w.support_sockets(&shard(&w)), 3);
}

#[cfg(feature = "save")]
#[test]
fn supports_set_in_a_shard_outlast_a_save() {
    let (mut w, me) = field();
    support(&mut w, me, EMPOWERED);
    let bytes = w.save("test", &[]);
    let mut back = World::new(8);
    back.defs = Arc::new(defs());
    back.restore(&bytes).unwrap();
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.supports_in(&back.shards(me)[0]), [EMPOWERED]);
}
