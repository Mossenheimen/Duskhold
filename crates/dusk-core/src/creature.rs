//! Creatures as data (`ARCHITECTURE.md`: a region is mostly data).
//!
//! A kind of creature is a row in `Defs::creatures`, and an actor of that kind is
//! `ActorKind::Creature(n)`. Everything the rules need to know about it is in its [`Creature`]:
//! how it moves, what it senses, how it thinks, and what its blows do. A new kind is a new row in
//! `data/creatures/`, not a new field in the rules.

use crate::actor::{ActorKind, Speeds};
use crate::items::Defs;
use crate::senses::Cone;
use crate::world::{Swing, World};

/// A kind of creature's numbers, in the core's units. Plain numbers, so the tick can copy them
/// out while it holds the actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Creature {
    /// Thousandths of a tile a second: about its business, and after something.
    pub speed: Speeds,
    /// At night it moves this much faster, per mille.
    pub night_speed: u32,
    /// How far it sees in full light, in tiles, and how wide: you can get behind one. In less
    /// light it sees less far (`light.rs`), but always `darkvision` tiles.
    pub sight: i32,
    pub cone: Cone,
    pub darkvision: i32,
    /// How far its groan carries as it catches sight of prey, in tiles (0: it makes none). The
    /// others in earshot come to it, and so to you: how one becomes a crowd.
    pub groan: i32,
    /// It thinks every this many ticks, staggered by id.
    pub think_every: u64,
    /// Ticks it keeps after something it heard or saw before giving up on it.
    pub forget_after: u64,
    /// Out of 10,000: how often, after nothing, it shuffles a step when it thinks.
    pub wander: u32,
    /// The most tiles one search for a way explores: a way it can't find nearby, it doesn't find.
    pub path_budget: usize,
    /// Out of `body::FULL`.
    pub health: i32,
    /// Ticks it stays down when knocked down. A blow on one that's down always lands, for double
    /// harm: Zomboid's stomp.
    pub down: u32,
    /// Its swing: it wounds rather than doing `damage`.
    pub attack: Swing,
    /// Out of 10,000, by `WoundKind::ALL`: what its hit leaves.
    pub wounds: [u32; 3],
    /// What its blow does to a shut door in its way (out of `body::FULL`, a range).
    pub thump: (i32, i32),
    /// How far it smells blood, in tiles for each wound that's bleeding (up to three): walls
    /// don't stop it, nor does the dark. 0: it doesn't.
    pub blood: i32,
    /// Whether a wound bleeds it: an axe's edge leaves one (`edge.rs`). Bone has no blood.
    pub bleeds: bool,
    /// Out of 10,000, by `WoundKind::ALL`: the chance a wound it leaves carries ghoul fever
    /// (`fever.rs`).
    pub fever: [u32; 3],
    /// Whether its body gets up again, unless it's burned first (`remains.rs`).
    pub get_up: GetUp,
    /// Lights held up within this many tiles of it go out (0: none). No kind has it; the
    /// Lantern-Eater affix gives it (`rare.rs`).
    pub douses: i32,
    /// What it takes of a blow, per mille, by the weapon's skill (`resist_index`): bone turns a
    /// blade, and a mace shatters it.
    pub resist: [u32; 4],
    /// What it takes of each element's harm, per mille, by `Element::ALL` (fire, cold, lightning,
    /// holy; `hit.rs`): the dead's resistances by kind, Path of Exile's. A wight is the barrow's
    /// cold, and the fire it shuns burns it the more.
    pub elements: [u32; 4],
    /// Only after dark: by day it lies still where it is, deaf and blind, until the night.
    pub nocturnal: bool,
    /// What it adds to the dread of the living near it, over what any of the dead do
    /// (`dread.rs`), in thousandths of a point.
    pub dread: i32,
    /// What it takes of a blow while it stands in the light (its tile lit at half or more),
    /// per mille: a kind that shuns the light is weak in it.
    pub lit_harm: u32,
    /// A beast (`hunting.rs`): it runs from the living it sees within this many tiles, and
    /// from noise and blows, and is after nobody (0: one of the dead).
    pub flees: i32,
    /// What its carcass gives cut up (`hunting.rs`), if it's worth butchering.
    pub butcher: Option<crate::hunting::Butcher>,
    /// Of the living world, not the dead (`hunting.rs`): a wolf hunts as the dead do, but the
    /// pressure doesn't count it, neither the bell nor a fire draws it, and its body neither
    /// gets up nor burns. (A beast, one that flees, is wild too.)
    pub wild: bool,
    /// How long one of its kind stays turned (`faith.rs`), per mille of the turning's time: an old
    /// dead thing's turning is brief (0: it's never turned). The wild are never turned: they
    /// aren't the dead.
    pub turned: u32,
    /// The armour one of its kind wears (`armour.rs`), by item number: a wight's barrow mail.
    /// It turns blows as yours does, and it's left where it falls, a find.
    pub wears: Option<u16>,
    /// How long one of its kind takes to climb through an open window or over a fence
    /// (`climb.rs`), per mille of a character's time (0: it never climbs). It climbs only after
    /// something.
    pub climb: u32,
    /// It tumbles over what it climbs and lies on the far side for its `down` time.
    pub tumble: bool,
}

/// Where a weapon's skill falls in `Creature::resist`: blade, blunt, axe, spear. Bare hands,
/// and a weapon of no skill, strike as blunt.
pub fn resist_index(skill: Option<crate::skills::Skill>) -> usize {
    use crate::skills::Skill;
    match skill {
        Some(Skill::Blade) => 0,
        Some(Skill::Axe) => 2,
        Some(Skill::Spear) => 3,
        _ => 1,
    }
}

/// Whether a kind's body gets up after it's put down, and when: the Hushlands' rule, "the
/// unburned dead get up" (`CONCEPT.md`). It gets up once; put down a second time, it stays down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GetUp {
    /// Out of 10,000: the chance a body of this kind gets up (0: it never does).
    pub chance: u32,
    /// Game minutes after it fell: the soonest and the latest.
    pub after: (u32, u32),
}

impl Default for Creature {
    /// The fixed test set's shambler: it shuffles when it wanders and lurches when it's after
    /// something, sees 8 tiles in a 120° cone, and makes no groan.
    fn default() -> Creature {
        Creature {
            speed: Speeds {
                walk: 500,
                run: 800,
            },
            night_speed: 1250,
            sight: 8,
            // 60° either side of its facing: a 120° cone.
            cone: Cone { cos: 5000 },
            darkvision: 1,
            groan: 0,
            think_every: 5,
            forget_after: 300,
            wander: 1000,
            path_budget: 400,
            health: 300,
            down: 40,
            attack: Swing {
                wind_up: 8,
                recovery: 8,
                endurance: 0,
                hit: 5000,
                damage: (0, 0),
                noise: 3,
            },
            wounds: [7000, 2500, 500],
            thump: (20, 40),
            blood: 0,
            bleeds: true,
            fever: [0; 3],
            get_up: GetUp::default(),
            douses: 0,
            resist: [1000; 4],
            elements: [1000; 4],
            nocturnal: false,
            dread: 0,
            lit_harm: 1000,
            flees: 0,
            butcher: None,
            wild: false,
            turned: 1000,
            wears: None,
            climb: 0,
            tumble: false,
        }
    }
}

/// A kind of creature: its name in the data, its name in the game, and its numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatureDef {
    pub id: String,
    pub name: String,
    pub stats: Creature,
}

impl CreatureDef {
    /// The fixed test set's one creature (`Creature::default`). Test maps' `z` is the first
    /// creature in the definitions: this one, unless the data says otherwise.
    pub fn shambler() -> CreatureDef {
        CreatureDef {
            id: "shambler".into(),
            name: "shambler".into(),
            stats: Creature::default(),
        }
    }
}

impl Defs {
    /// A kind of creature, by its number.
    pub fn creature(&self, n: u16) -> Option<&CreatureDef> {
        self.creatures.get(usize::from(n))
    }

    /// The kind of actor a creature's id in the data stands for.
    pub fn creature_kind(&self, id: &str) -> Option<ActorKind> {
        let n = self.creatures.iter().position(|c| c.id == id)?;
        Some(ActorKind::Creature(n as u16))
    }
}

impl World {
    /// A kind of actor's creature numbers: None for a character, or a kind the data hasn't got.
    pub fn creature(&self, kind: ActorKind) -> Option<Creature> {
        match kind {
            ActorKind::Creature(n) => self.defs.creature(n).map(|c| c.stats),
            ActorKind::Character => None,
        }
    }

    /// A kind of creature's numbers, to change in this world alone: for tests and tools. (The
    /// definitions are shared; this world gets its own copy the first time.)
    ///
    /// # Panics
    /// If there is no creature `n`.
    pub fn creature_mut(&mut self, n: u16) -> &mut Creature {
        &mut std::sync::Arc::make_mut(&mut self.defs).creatures[usize::from(n)].stats
    }
}
