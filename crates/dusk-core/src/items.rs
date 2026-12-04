//! Items: what they are (definitions, from the data), what a container holds, and the timed
//! actions that move them (`ARCHITECTURE.md`: items are values; containers fill from the seed).
//!
//! An item is a value: a definition's number, a count and a condition. A container's contents
//! are a function of the seed, its place and its loot table, worked out whenever someone looks.
//! They're stored only once something changes, so an unopened cupboard costs nothing. The floor
//! of a tile holds what's dropped there.

use crate::actor::{ActorId, ActorKind};
use crate::barricade::Boarding;
use crate::creature::CreatureDef;
use crate::geom::{Dir8, TilePos};
use crate::grid::Grid;
use crate::hash::{Purpose, below, mix64, roll};
use crate::skills::{On, Skill};
use crate::world::{Event, Swing, World};

/// A full condition: a new weapon.
pub const NEW: u16 = 1000;

/// A container's grid, cells across and down, where its fixture doesn't say (`pack.rs`): room
/// enough for tests and tools.
pub const CONTAINER_GRID: (u8, u8) = (16, 16);

/// One item, or a stack of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "save", derive(serde::Serialize, serde::Deserialize))]
pub struct Item {
    /// Its definition's number: its place in `Defs::items`.
    pub def: u16,
    pub count: u16,
    /// Out of `NEW`. Weapons wear with every blow and break at 0.
    pub condition: u16,
    /// A find: it came out of the world and hasn't been home yet (`home.rs`).
    pub found: bool,
    /// What makes it magic, if anything (`magic.rs`).
    pub magic: crate::magic::Magic,
    /// How well it was made (`quality.rs`): plain for anything not found.
    pub quality: u8,
    /// In the bag on its carrier's back, not its pockets (`bag.rs`): only ever so in a pack.
    pub bagged: bool,
    /// A bag lying full: what's in it is `World::held`'s, under this number (0: empty).
    pub holds: u32,
    /// The loop of its carrier's belt it's in, from 1 (`potion.rs`); 0 for none: only ever so in
    /// a pack.
    #[cfg_attr(feature = "save", serde(default))]
    pub belt: u8,
    /// Where it sits in its grid (`pack.rs`): its top-left cell, in a pack's pockets or bag, or in
    /// a container. None on a floor, on the belt, in hand or worn, or where it has no place yet.
    #[cfg_attr(feature = "save", serde(default))]
    pub cell: Option<crate::pack::Cell>,
    /// A flask's charges spent (`potion.rs`): 0, full, as one is found and as an older save's.
    #[cfg_attr(feature = "save", serde(default))]
    pub spent: u16,
    /// A shard's growth (`shard.rs`): a point each time its spell is cast; its level by them.
    #[cfg_attr(feature = "save", serde(default))]
    pub grown: u32,
    /// The support shards set into a skill shard (`support.rs`), each its item definition and
    /// one (0: an empty socket), the first ones first.
    #[cfg_attr(feature = "save", serde(default))]
    pub supports: [u16; 4],
}

impl Item {
    /// An item that isn't a find: what you start with, or what a test or a tool puts down.
    pub fn new(def: u16, count: u16) -> Item {
        Item {
            def,
            count,
            condition: NEW,
            found: false,
            magic: crate::magic::Magic::MUNDANE,
            quality: crate::quality::PLAIN,
            bagged: false,
            holds: 0,
            belt: 0,
            cell: None,
            spent: 0,
            grown: 0,
            supports: [0; 4],
        }
    }
}

/// What an item does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// Swung in hand: its swing, the condition it loses a blow, and the skill it trains and uses
    /// (`skills.rs`; None for one that needs no skill).
    Weapon {
        swing: Swing,
        wear: u16,
        skill: Option<Skill>,
    },
    /// Put on a bleeding wound, it stops the bleeding: `time` ticks to put on. A poultice has a
    /// salve: the wound it dresses keeps only `salve` per mille of the healing it has left, so
    /// it closes sooner and hurts the less for it (1000: a plain bandage; `forage.rs`).
    Bandage { time: u32, salve: u16 },
    /// Eaten: hunger falls by `nutrition` (thousandths of a point), and dread by `comfort`
    /// (less than none: it rises); `time` ticks to eat. It loses `spoils` of its condition a
    /// game hour, and at none it's gone (0: it keeps: `cooking.rs`).
    Food {
        nutrition: i32,
        time: u32,
        comfort: i32,
        spoils: u16,
    },
    /// Drunk: thirst falls by `water`, and dread by `comfort` (a tea: `forage.rs`); `time`
    /// ticks to drink.
    Drink { water: i32, time: u32, comfort: i32 },
    /// Taken with ghoul fever, it cures it, at any stage (`fever.rs`): `time` ticks to take.
    Cure { time: u32 },
    /// Held up lit (`light.rs`): it lights `radius` tiles round it, and loses `wane` of its
    /// condition a game minute until it burns out.
    Light { radius: i32, wane: u16 },
    /// Poured on a body and set alight, it burns it (`remains.rs`): one a body.
    Oil,
    /// Holy water: poured on a body, it consecrates it, and it never gets up (`faith.rs`): one a
    /// body.
    Holy,
    /// Carried on the off arm, it blocks blows while you brace, and bashes (`shield.rs`).
    Shield(crate::shield::Guard),
    /// Taken in hand as a weapon is, it shoots arrows (`archery.rs`).
    Bow(crate::archery::Ranged),
    /// Worn, it covers places on the body and may turn the blows that land there (`armour.rs`).
    Armour(crate::armour::Armour),
    /// Worn on the back, it holds more, and what's in it weighs less (`bag.rs`).
    Bag(crate::bag::Bag),
    /// Wound and set down, it rattles on a beat for a while, drawing the dead (`decoy.rs`).
    Decoy(crate::decoy::Decoy),
    /// A door or a wall of planks, to put up on the side you face (`build.rs`).
    Piece(crate::build::Piece),
    /// Drunk, it works on you a while: life or mana back, haste, iron skin, vigour, courage
    /// (`potion.rs`). Quickest from the belt.
    Potion(crate::potion::Draught),
    /// A wardstone shard (`shard.rs`): set in a socket (used), the spell it holds, by its number
    /// in `Defs::spells`, is yours.
    Shard { spell: u16 },
    /// A support shard (`support.rs`): set into a skill shard, it changes its spell; by its number
    /// in `Defs::supports`.
    Support { support: u16 },
    /// Everything else: materials, junk.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    /// Grams, for one.
    pub weight: u32,
    /// How many make one stack.
    pub stack: u16,
    pub kind: ItemKind,
    /// The XP one brings home, the first time (thousandths: `home.rs`).
    pub worth: u32,
}

/// One line of a loot table: an item, how likely it is against the others, how many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LootEntry {
    pub item: u16,
    pub weight: u32,
    pub count: (u16, u16),
    /// Out of 10,000: how often what it gives is magic (`magic.rs`).
    pub magic: u32,
    /// Out of 10,000: how often it's one of the uniques made on its item instead (`magic.rs`).
    pub unique: u32,
}

/// What a kind of container holds: so many draws, each an entry picked by weight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LootTable {
    pub id: String,
    pub rolls: (u32, u32),
    /// Tiers its magic reaches past where it lies (`World::find_level`): a rare's pack, an old
    /// tomb.
    pub level: u8,
    pub entries: Vec<LootEntry>,
}

/// The game's definitions that the core needs while it runs, shared read-only by every world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defs {
    /// The kinds of creature (`creature.rs`): `ActorKind::Creature(n)` is `creatures[n]`.
    pub creatures: Vec<CreatureDef>,
    pub items: Vec<ItemDef>,
    pub loot: Vec<LootTable>,
    /// By fixture number: its id in the data ("" for 0, nothing). What a save names a fixture by
    /// (`save.rs`).
    pub fixtures: Vec<String>,
    /// By fixture number: the loot table of a container (None for a fixture that isn't one).
    pub containers: Vec<Option<u16>>,
    /// By fixture number: a container's grid, cells across and down (`pack.rs`; (0, 0) or left
    /// out: `CONTAINER_GRID`).
    pub grids: Vec<(u8, u8)>,
    /// By fixture number: whether it's a bed (sleep beside one rests you twice as fast).
    pub beds: Vec<bool>,
    /// By fixture number: whether it's water to drink from, as a pond is (a well).
    pub wells: Vec<bool>,
    /// By fixture number: whether it's a shrine to pray at (an altar: `faith.rs`).
    pub shrines: Vec<bool>,
    /// By fixture number: the wild plant it is, to pick (`forage.rs`; None for a fixture that
    /// isn't one); and the fixture a plant becomes once it's picked bare (0: none, the tile's
    /// left clear).
    pub plants: Vec<Option<crate::forage::Plant>>,
    pub bare: u16,
    /// By fixture number: how far a fire in it lights, in tiles (0: it takes no fire:
    /// `fire.rs`). And what burns in one, with the game minutes each piece burns, the
    /// longest-burning first.
    pub hearths: Vec<i32>,
    pub fuel: Vec<(u16, u32)>,
    /// What can be made (`craft.rs`), and breaking furniture down: what it takes, and by
    /// fixture number, the planks each gives (0: it doesn't break down).
    pub recipes: Vec<crate::craft::Recipe>,
    pub breaking: Option<crate::craft::Breaking>,
    pub planks: Vec<u16>,
    /// What a character starts with: in hand, and carried.
    pub wield: Option<u16>,
    pub kit: Vec<Item>,
    /// Grams a character carries before it's weighed down (no running).
    pub carry: u32,
    /// A character's pockets, cells across and down: what fits there with no bag (`pack.rs`).
    pub pockets: (u8, u8),
    /// By item number: the cells each takes up, across and down (`pack.rs`; left out: one).
    pub sizes: Vec<(u8, u8)>,
    /// By item number: the tiles a weapon's blow reaches (`combat.rs`; left out, or 0: one). A
    /// spear, a pitchfork, a scythe or a staff two (the third notes: "Different weapons should
    /// have different range").
    pub reaches: Vec<u8>,
    /// How long item actions take, in ticks: taking (plus `take_per_kg` for each kilogram),
    /// dropping, taking something in hand, putting it away, lighting a light and holding it up,
    /// and putting it out.
    pub take: u32,
    pub take_per_kg: u32,
    pub drop: u32,
    pub wield_time: u32,
    pub unwield_time: u32,
    pub light_time: u32,
    pub douse_time: u32,
    /// Ticks more to reach into the bag on your back, to put a bag on, and to move a stack
    /// between the pockets and the bag (`bag.rs`).
    pub from_bag: u32,
    pub bag_on: u32,
    pub shift: u32,
    /// What boarding up takes (`barricade.rs`); None: nobody can.
    pub boarding: Option<Boarding>,
    /// The holdouts' trade (`holdout.rs`), and by fixture number, the holdout a counter is
    /// the counter of.
    pub holdouts: Vec<crate::holdout::Holdout>,
    pub counters: Vec<Option<u16>>,
    /// The item that's coin.
    pub coin: Option<u16>,
    /// Characters' names: given and family (`legacy.rs`).
    pub given: Vec<String>,
    pub family: Vec<String>,
    /// What a character's unburned body rises as, and at what game minute of the day
    /// (`legacy.rs`): None, and it stays down.
    pub revenant: Option<(u16, u32)>,
    /// Rares' affixes and given names (`rare.rs`).
    pub affixes: Vec<crate::rare::Affix>,
    pub rare_names: Vec<String>,
    /// Words for Rare things' made-up names (`magic.rs`).
    pub thing_names: crate::magic::ThingNames,
    /// Magic items' properties and curses, and how magic is rolled and learnt (`magic.rs`).
    pub properties: Vec<crate::magic::Property>,
    pub magic: crate::magic::MagicRules,
    /// How well weapons found were made (`quality.rs`).
    pub quality: crate::quality::QualityRules,
    /// The uniques: weapons made by hand, each with a name of its own (`magic.rs`).
    pub uniques: Vec<crate::magic::Unique>,
    /// The classes and their talents (`class.rs`). A character is the first class.
    pub classes: Vec<crate::class::Class>,
    pub talents: Vec<crate::class::Talent>,
    /// The spells (`spell.rs`): a class knows some of them, by their numbers here.
    pub spells: Vec<crate::spell::SpellDef>,
    /// The support shards' supports (`support.rs`), by their numbers.
    pub supports: Vec<crate::support::SupportDef>,
}

impl Default for Defs {
    /// The fixed test set: one creature, the test shambler (`Creature::default`), and no items.
    fn default() -> Defs {
        Defs {
            creatures: vec![CreatureDef::shambler()],
            items: Vec::new(),
            loot: Vec::new(),
            fixtures: Vec::new(),
            containers: Vec::new(),
            grids: Vec::new(),
            beds: Vec::new(),
            wells: Vec::new(),
            shrines: Vec::new(),
            plants: Vec::new(),
            bare: 0,
            hearths: Vec::new(),
            fuel: Vec::new(),
            recipes: Vec::new(),
            breaking: None,
            planks: Vec::new(),
            wield: None,
            kit: Vec::new(),
            carry: 0,
            // Room enough: tests that aren't about the pack carry what they like.
            pockets: (16, 16),
            sizes: Vec::new(),
            reaches: Vec::new(),
            take: 0,
            take_per_kg: 0,
            drop: 0,
            wield_time: 0,
            unwield_time: 0,
            light_time: 0,
            douse_time: 0,
            from_bag: 0,
            bag_on: 0,
            shift: 0,
            boarding: None,
            holdouts: Vec::new(),
            counters: Vec::new(),
            coin: None,
            given: Vec::new(),
            family: Vec::new(),
            revenant: None,
            affixes: Vec::new(),
            rare_names: Vec::new(),
            thing_names: crate::magic::ThingNames::default(),
            properties: Vec::new(),
            magic: crate::magic::MagicRules::default(),
            quality: crate::quality::QualityRules::default(),
            uniques: Vec::new(),
            classes: Vec::new(),
            talents: Vec::new(),
            spells: Vec::new(),
            supports: Vec::new(),
        }
    }
}

impl Defs {
    pub fn item(&self, def: u16) -> Option<&ItemDef> {
        self.items.get(usize::from(def))
    }

    /// Whether a fixture is a bed.
    pub fn is_bed(&self, fixture: u16) -> bool {
        self.beds
            .get(usize::from(fixture))
            .copied()
            .unwrap_or(false)
    }

    /// Whether a fixture is water to drink from (a well).
    pub fn is_well(&self, fixture: u16) -> bool {
        self.wells
            .get(usize::from(fixture))
            .copied()
            .unwrap_or(false)
    }

    /// How far a fire in a fixture lights, in tiles: 0 if it takes no fire (`fire.rs`).
    pub fn hearth(&self, fixture: u16) -> i32 {
        self.hearths.get(usize::from(fixture)).copied().unwrap_or(0)
    }

    /// Whether a fixture is a container, and its loot table.
    pub fn container(&self, fixture: u16) -> Option<Option<u16>> {
        if fixture == 0 {
            return None;
        }
        self.containers
            .get(usize::from(fixture))
            .copied()
            .flatten()
            .map(Some)
    }

    /// The weight of an item or stack, in grams.
    pub fn weight(&self, item: &Item) -> u32 {
        self.item(item.def)
            .map_or(0, |d| d.weight * u32::from(item.count))
    }

    /// The tiles a weapon's blow reaches: one for any the data gives no reach.
    pub fn reach(&self, def: u16) -> i32 {
        let n = self.reaches.get(usize::from(def)).copied().unwrap_or(0);
        i32::from(n.max(1))
    }

    /// The cells an item takes up in a grid, across and down (`pack.rs`): one for any the data
    /// gives no size.
    pub fn size(&self, def: u16) -> (u8, u8) {
        self.sizes
            .get(usize::from(def))
            .copied()
            .filter(|&(w, h)| w > 0 && h > 0)
            .unwrap_or((1, 1))
    }

    /// A container fixture's grid, across and down: its own, else `CONTAINER_GRID`.
    pub fn container_grid(&self, fixture: u16) -> (u8, u8) {
        self.grids
            .get(usize::from(fixture))
            .copied()
            .filter(|&(w, h)| w > 0 && h > 0)
            .unwrap_or(CONTAINER_GRID)
    }

    /// Whether two stacks are alike enough to be one: the same thing, in the same condition,
    /// a find or not, its magic and making the same, a full bag never (where they are aside).
    pub fn alike(&self, a: &Item, b: &Item) -> bool {
        a.def == b.def
            && a.condition == b.condition
            && a.found == b.found
            && a.magic == b.magic
            && a.quality == b.quality
            && a.holds == 0
            && b.holds == 0
    }

    /// How a stack goes into a list with no grid (a floor, a creature's pack): onto a stack alike,
    /// in the same place (pockets, bag or a loop of the belt), that has room (a half-burnt candle
    /// doesn't join new ones), else on its own. A grid's own goes through `pack::place`.
    pub fn stow(&self, list: &mut Vec<Item>, item: Item) {
        let stack = self.item(item.def).map_or(1, |d| d.stack.max(1));
        let mut left = item.count;
        if stack > 1 {
            for held in list.iter_mut() {
                let same =
                    self.alike(held, &item) && held.bagged == item.bagged && held.belt == item.belt;
                if same && held.count < stack && left > 0 {
                    let room = (stack - held.count).min(left);
                    held.count += room;
                    left -= room;
                }
            }
        }
        while left > 0 {
            let n = left.min(stack);
            list.push(Item { count: n, ..item });
            left -= n;
        }
    }
}

/// The tiles round `pos` a verb looks at for what it acts on, in the order it looks: the one
/// faced, then (with `own`) `pos` itself, then the rest clockwise from the faced one; only those
/// within reach (`within_reach`). One order for every verb (a plant, a carcass, a body, a fire, a
/// counter), so what E does beside you is decided the same way whichever thing it is.
pub(crate) fn tiles_beside(
    grid: &Grid,
    pos: TilePos,
    facing: Dir8,
    own: bool,
) -> impl Iterator<Item = TilePos> + '_ {
    std::iter::once(pos.step(facing))
        .chain(own.then_some(pos))
        .chain((1..8).map(move |t| pos.step(facing.turned(t))))
        .filter(move |&at| within_reach(grid, pos, at))
}

/// Where a container or a floor can be reached from: the tile itself, or one beside it with no
/// wall or shut door between (furniture is solid, so this isn't `reaches`).
pub(crate) fn within_reach(grid: &Grid, from: TilePos, to: TilePos) -> bool {
    if from == to {
        return true;
    }
    if from.z != to.z || from.steps_to(to) != 1 {
        return false;
    }
    let Some(dir) = Dir8::toward(to.x - from.x, to.y - from.y) else {
        return false;
    };
    match dir.split() {
        None => grid.edge(from, dir).walkable(),
        // Round either corner, if that way is open.
        Some((a, b)) => [(a, b), (b, a)].iter().any(|&(first, second)| {
            let via = from.step(first);
            grid.edge(from, first).walkable()
                && grid.tile(via).walkable()
                && grid.edge(via, second).walkable()
        }),
    }
}

/// A tile's place as one number, for the rolls that fill its container.
fn place_key(at: TilePos) -> u64 {
    mix64((at.x as u32 as u64) | ((at.y as u32 as u64) << 32)) ^ (at.z as u8 as u64)
}

impl World {
    /// Puts a thing in an actor's pack as it is, at once and whatever it weighs (a trial run's
    /// `--give`, for pictures and checks; tools): where it fits in the bag, then the pockets, and
    /// what doesn't fit into the pockets with no place (`pack.rs`). False for no such actor.
    pub fn give(&mut self, id: ActorId, item: Item) -> bool {
        if self.actors.get(id).is_none() {
            return false;
        }
        let left = self.stow_in(id, item);
        if left > 0 {
            let defs = self.defs.clone();
            if let Some(a) = self.actors.get_mut(id) {
                let rest = Item {
                    count: left,
                    bagged: false,
                    belt: 0,
                    cell: None,
                    ..item
                };
                defs.stow(&mut a.items, rest);
            }
        }
        true
    }

    /// What a tile holds: its container's contents (worked out from the seed if nobody has
    /// changed them, and laid out on its grid), or what lies on its floor.
    pub fn store(&self, at: TilePos) -> Vec<Item> {
        if let Some(held) = self.stores.get(&at) {
            return held.clone();
        }
        let fixture = self.grid.tile(at).fixture;
        match self.defs.container(fixture) {
            Some(Some(table)) => self.laid_out(at, self.fill(at, table)),
            _ => Vec::new(),
        }
    }

    /// Whether a tile's fixture is a container.
    pub fn is_container(&self, at: TilePos) -> bool {
        self.defs.container(self.grid.tile(at).fixture).is_some()
    }

    /// A container's contents from its loot table: a function of the seed and its place.
    pub(crate) fn fill(&self, at: TilePos, table: u16) -> Vec<Item> {
        let Some(t) = self.defs.loot.get(usize::from(table)) else {
            return Vec::new();
        };
        let key = place_key(at);
        let r = |k: u64, why| roll(self.seed, key, k, why);
        let (lo, hi) = t.rolls;
        let draws = lo + below(r(0, Purpose::Loot), hi.saturating_sub(lo) + 1);
        let total: u32 = t.entries.iter().map(|e| e.weight).sum();
        let mut out = Vec::new();
        if total == 0 {
            return out;
        }
        let hours = self.hours();
        // How far out it lies, and what holds it: the best tier its magic reaches.
        let level = self.find_level(at, t.level);
        for k in 1..=u64::from(draws) {
            let mut pick = below(r(k, Purpose::Loot), total);
            let Some(entry) = t.entries.iter().find(|e| {
                let hit = pick < e.weight;
                pick = pick.saturating_sub(e.weight);
                hit
            }) else {
                continue;
            };
            let (clo, chi) = entry.count;
            let span = u32::from(chi.saturating_sub(clo)) + 1;
            let count = clo + below(r(k, Purpose::LootCount), span) as u16;
            // Food has aged as if it had lain there from the first hour (`cooking.rs`).
            let Some(condition) = self.defs.aged(entry.item, hours) else {
                continue;
            };
            if count > 0 {
                let mut item = Item::found(entry.item, count);
                item.condition = condition;
                // A weapon, a bow, a shield or a piece of armour was made well or badly
                // (`quality.rs`).
                if matches!(
                    self.defs.item(entry.item).map(|d| &d.kind),
                    Some(
                        ItemKind::Weapon { .. }
                            | ItemKind::Bow(_)
                            | ItemKind::Shield(_)
                            | ItemKind::Armour(_)
                    )
                ) {
                    item.quality = self.defs.quality.roll(r(k, Purpose::Quality));
                }
                // Now and then, what's drawn is one of the uniques made on it; else, now and
                // then, magic (`magic.rs`).
                let one = r(k, Purpose::Unique);
                let uniques = if entry.unique > 0 && below(one, 10_000) < entry.unique {
                    self.defs.uniques_on(entry.item)
                } else {
                    Vec::new()
                };
                let pick = below(mix64(one), uniques.len() as u32) as usize;
                if let Some(made) = uniques.get(pick).and_then(|&u| self.defs.unique_item(u)) {
                    item = Item { condition, ..made };
                } else if entry.magic > 0 && below(r(k, Purpose::Magic), 10_000) < entry.magic {
                    item.magic = self.defs.roll_magic(&item, level, self.magic_roll(key, k));
                }
                self.defs.stow(&mut out, item);
            }
        }
        out
    }

    /// The containers and floors `id` can reach, its own tile first, then clockwise from north:
    /// each with its fixture (0 for a bare floor) and what it holds. Floors with nothing on them
    /// are left out; containers aren't, empty or not.
    pub fn stores_in_reach(&self, id: ActorId) -> Vec<(TilePos, u16, Vec<Item>)> {
        let Some(a) = self.actors.get(id).filter(|a| !a.dead) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for at in std::iter::once(a.pos).chain(Dir8::ALL.iter().map(|&d| a.pos.step(d))) {
            if !within_reach(&self.grid, a.pos, at) {
                continue;
            }
            let container = self.is_container(at);
            let held = self.store(at);
            if container || !held.is_empty() {
                let fixture = if container {
                    self.grid.tile(at).fixture
                } else {
                    0
                };
                out.push((at, fixture, held));
            }
        }
        out
    }

    /// The tiles with something lying on the floor (not in a container), in order.
    pub fn floors(&self) -> Vec<TilePos> {
        self.stores
            .iter()
            .filter(|(at, held)| !held.is_empty() && !self.is_container(**at))
            .map(|(&at, _)| at)
            .collect()
    }

    /// Puts an item on a tile's floor, or into its container where its grid has room (what
    /// doesn't fit goes in with no place): for tests, tools and scripted events.
    pub fn put(&mut self, at: TilePos, item: Item) {
        let mut held = self.store(at);
        match self.store_grid(at) {
            Some(size) => {
                let mut cells = crate::pack::cells_of(&self.defs, size, &held, |_| true, None);
                let piece = Item {
                    cell: None,
                    ..item.loose()
                };
                let left =
                    crate::pack::place(&self.defs, &mut held, &mut cells, piece, |_| true, None);
                if left > 0 {
                    held.push(Item {
                        count: left,
                        ..piece
                    });
                }
            }
            None => self.defs.stow(&mut held, item.loose()),
        }
        self.stores.insert(at, held);
    }

    /// What an actor carries, in hand, in its pack and worn, in grams: worn armour weighs a
    /// share of what it would in the pack (`armour.rs`), and what's in a bag the bag's share less
    /// (`bag.rs`).
    pub fn load(&self, id: ActorId) -> u32 {
        self.actors.get(id).map_or(0, |a| {
            a.hands
                .iter()
                .chain(&a.light)
                .chain(&a.shield)
                .map(|i| self.defs.weight(i))
                .sum::<u32>()
                + self.pack_weight(id)
                + self.worn_weight(id)
        })
    }

    /// Weighed down: carrying more than a character can and still run.
    pub fn weighed_down(&self, id: ActorId) -> bool {
        self.actors
            .get(id)
            .is_some_and(|a| a.kind == ActorKind::Character)
            && self.load(id) > self.carry(id)
    }

    /// The swing an actor makes now: its weapon's, as its skill, its weapon's magic and its
    /// talents make it, else bare hands (for a creature, its own).
    pub fn swing(&self, id: ActorId) -> Swing {
        self.swing_of(id)
    }

    /// The swing an actor makes, and a character's as its dread shakes its aim (`dread.rs`)
    /// and its wounds hamper it (`injury.rs`).
    pub(crate) fn swing_of(&self, id: ActorId) -> Swing {
        // And as its wounds hamper it (`injury.rs`).
        let mut swing = self.hampered(id, self.steady_swing(id));
        // And as the cold makes it shiver (`cold.rs`).
        swing.hit = self.numbed(id, self.shaken(id, swing.hit));
        // And as the stats make it quicker (`stats.rs`): "10% increased attack speed".
        let quick = [crate::stats::Stat::AttackSpeed];
        swing.wind_up = self.quicken(id, &quick, swing.wind_up);
        swing.recovery = self.quicken(id, &quick, swing.recovery);
        swing
    }

    /// The swing an actor makes, steady: its weapon's, as its skill with it makes it, else
    /// bare hands (for a creature, its own).
    fn steady_swing(&self, id: ActorId) -> Swing {
        let c = self.rules.combat;
        let Some(a) = self.actors.get(id) else {
            return c.attack;
        };
        if let Some(creature) = self.stats(id) {
            return creature.attack;
        }
        let Some(held) = a.hands else {
            return self.talent_swing(id, None, c.attack);
        };
        match self.defs.item(held.def).map(|d| &d.kind) {
            Some(ItemKind::Weapon { swing, skill, .. }) => {
                let level = skill.map_or(0, |s| self.skill_level(id, s));
                // Its magic and your talents on top of what skill makes of it.
                let swing = self.magic_swing(&held, self.rules.skills.swing(*swing, level));
                self.talent_swing(id, *skill, swing)
            }
            _ => self.talent_swing(id, None, c.attack),
        }
    }

    /// A blow landed: the weapon in hand wears (less in skilled hands), and breaks at 0.
    pub(crate) fn wear(&mut self, id: ActorId) {
        let defs = self.defs.clone();
        let level = self.weapon_skill(id).map_or(0, |s| self.skill_level(id, s));
        let rules = self.rules.skills;
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let Some(mut held) = a.hands else { return };
        let Some(ItemKind::Weapon { wear, .. }) = defs.item(held.def).map(|d| &d.kind) else {
            return;
        };
        let worn = rules.wear(*wear, level);
        let worn = (u64::from(worn) * u64::from(self.magic_wear(&held)) / 1000) as u16;
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        held.condition = held.condition.saturating_sub(worn);
        if held.condition == 0 {
            a.hands = None;
            self.events.push(Event::WeaponBroke {
                who: id,
                item: held.def,
            });
        } else {
            a.hands = Some(held);
        }
    }

    /// Takes the stack at `slot` of what's on `at` (it must still be `def`, within reach, with
    /// room for some of it): as many as fit, a potion onto the belt (`potion.rs`), then into the
    /// bag, then the pockets (`bag.rs`), each where its grid has room (`pack.rs`); or where `to`
    /// asks (the bag's grid or the pockets', and a cell), first. A full bag is taken whole.
    pub(crate) fn take(
        &mut self,
        id: ActorId,
        at: TilePos,
        slot: u16,
        def: u16,
        to: Option<(bool, crate::pack::Cell)>,
    ) {
        let Ok(n) = self.can_take(id, at, slot, def) else {
            return;
        };
        let mut held = self.store(at);
        let slot = usize::from(slot);
        let item = held[slot];
        if item.holds != 0 || n >= item.count {
            held.remove(slot);
        } else {
            held[slot].count -= n;
        }
        self.stores.insert(at, held);
        if item.holds != 0 {
            self.take_full_bag(id, at, item);
            return;
        }
        // A bag there's no room for, taken with a bare back: it goes straight on.
        if self.room_for(id, &item) == (0, 0) && self.belt_room(id, &item) == 0 {
            self.don_bag(id, Item { count: 1, ..item });
            return;
        }
        let taken = Item { count: n, ..item };
        let left = match to {
            Some((bagged, cell)) => self.stow_grid(id, taken, bagged, Some(cell)),
            None => n,
        };
        if left > 0 {
            self.carry_in(
                id,
                Item {
                    count: left,
                    ..item
                },
            );
        }
        self.events.push(Event::Took {
            who: id,
            item: def,
            count: n,
        });
    }

    /// Drops the stack at `slot` onto the actor's own tile.
    pub(crate) fn drop_item(&mut self, id: ActorId, slot: u16, def: u16) {
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let slot = usize::from(slot);
        if a.items.get(slot).is_none_or(|i| i.def != def) {
            return;
        }
        let (item, pos) = (a.items.remove(slot), a.pos);
        self.put(pos, item);
        self.events.push(Event::Dropped {
            who: id,
            item: def,
            count: item.count,
        });
    }

    /// Takes the weapon at `slot` in hand; what was in hand goes into the pack.
    pub(crate) fn wield(&mut self, id: ActorId, slot: u16, def: u16) {
        let defs = self.defs.clone();
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let slot = usize::from(slot);
        if a.items.get(slot).is_none_or(|i| i.def != def) {
            return;
        }
        let mut item = a.items.remove(slot);
        if item.count > 1 {
            // One in hand, the rest stay in the pack.
            let rest = Item {
                count: item.count - 1,
                ..item
            };
            a.items.insert(slot, rest);
            item.count = 1;
        }
        // In hand, it has no cell (`pack.rs`).
        item.cell = None;
        // A shield goes on the off arm, and the light held there goes out, into the pack.
        let shield = matches!(defs.item(def).map(|d| &d.kind), Some(ItemKind::Shield(_)));
        let back = if shield {
            [a.shield.replace(item), a.light.take()]
        } else {
            [a.hands.replace(item), None]
        };
        for was in back.into_iter().flatten() {
            self.carry_in(id, was);
        }
        self.events.push(Event::Wielded { who: id, item: def });
        // A curse shows itself now, and the weapon (or bow) clings; a shield on the arm shows what
        // it is, as armour put on does, and its curse doesn't cling.
        if shield {
            self.know_shield(id);
        } else {
            self.cling(id);
        }
    }

    /// Puts the shield on `id`'s arm into the pack.
    pub(crate) fn unshield(&mut self, id: ActorId) {
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        a.bracing = false;
        if let Some(s) = a.shield.take() {
            self.carry_in(id, s);
        }
    }

    /// Puts what's in hand into the pack.
    pub(crate) fn unwield(&mut self, id: ActorId) {
        if let Some(was) = self.actors.get_mut(id).and_then(|a| a.hands.take()) {
            self.carry_in(id, was);
        }
    }

    /// Uses the item at `slot`: a bandage goes on the worst wound that's bleeding, else the worst
    /// not yet dressed (a dressed wound hurts less: `dread.rs`); food is eaten and drink drunk;
    /// the cure is taken for a fever. One of the stack is used up.
    pub(crate) fn use_item(&mut self, id: ActorId, slot: u16, def: u16) {
        let defs = self.defs.clone();
        // A decoy is set down where you stand, wound (`decoy.rs`).
        if let Some(ItemKind::Decoy(decoy)) = defs.item(def).map(|d| &d.kind) {
            self.set_decoy(id, slot, def, *decoy);
            return;
        }
        // A door or a wall is put up on the side you face (`build.rs`).
        if let Some(ItemKind::Piece(piece)) = defs.item(def).map(|d| &d.kind) {
            self.put_up(id, slot, def, *piece);
            return;
        }
        // A potion is drunk, and works on you a while (`potion.rs`).
        if let Some(ItemKind::Potion(d)) = defs.item(def).map(|d| &d.kind) {
            self.drink_potion(id, slot, def, *d);
            return;
        }
        // A shard is set in a socket, and its spell is yours (`shard.rs`).
        if let Some(ItemKind::Shard { .. }) = defs.item(def).map(|d| &d.kind) {
            self.set_shard(id, slot, def);
            return;
        }
        // A support into the first set shard it fits (`support.rs`).
        if let Some(ItemKind::Support { .. }) = defs.item(def).map(|d| &d.kind) {
            if let Ok(socket) = self.support_target(id, slot, def) {
                self.set_support(id, socket, slot, def);
            }
            return;
        }
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let slot = usize::from(slot);
        if a.items.get(slot).is_none_or(|i| i.def != def) {
            return;
        }
        let mut bled = false;
        let event = match defs.item(def).map(|d| &d.kind) {
            Some(ItemKind::Bandage { salve, .. }) => {
                let wounds = &mut a.body.wounds;
                let worst = |bleeding: bool| {
                    wounds
                        .iter()
                        .enumerate()
                        .filter(|(_, w)| !w.bandaged && (w.bleeding > 0) == bleeding)
                        .max_by_key(|(_, w)| (w.kind, w.bleeding, w.heal_left))
                        .map(|(i, _)| i)
                };
                let Some(i) = worst(true).or_else(|| worst(false)) else {
                    return;
                };
                let wound = &mut wounds[i];
                bled = wound.bleeding > 0;
                wound.bleeding = 0;
                wound.bandaged = true;
                // A poultice's salve: the wound closes sooner, and hurts the less for it.
                let left = u64::from(wound.heal_left) * u64::from((*salve).min(1000)) / 1000;
                wound.heal_left = left as u32;
                Event::Bandaged {
                    who: id,
                    part: wound.part,
                }
            }
            Some(ItemKind::Food {
                nutrition, comfort, ..
            }) => {
                a.body.hunger = (a.body.hunger - nutrition).max(0);
                a.body.dread = (a.body.dread - comfort).clamp(0, 100_000);
                Event::Ate { who: id, item: def }
            }
            Some(ItemKind::Drink { water, comfort, .. }) => {
                a.body.thirst = (a.body.thirst - water).max(0);
                a.body.dread = (a.body.dread - comfort).clamp(0, 100_000);
                Event::Drank { who: id, item: def }
            }
            Some(ItemKind::Cure { .. }) => {
                if a.body.fever.take().is_none() {
                    return;
                }
                Event::Cured { who: id }
            }
            _ => return,
        };
        a.items[slot].count -= 1;
        if a.items[slot].count == 0 {
            a.items.remove(slot);
        }
        let bandaged = matches!(event, Event::Bandaged { .. });
        self.events.push(event);
        // A wound that was really bleeding: First Aid learns from every one.
        if bandaged && bled {
            self.train(id, Skill::FirstAid, self.rules.skills.bandage, On::Once);
        }
    }

    /// The ticks it takes to use the item at `slot` (`using`) or take it in hand, if that can
    /// start: it's there (as `def`), a weapon to take in hand, a bandage with a wound to dress,
    /// food or drink, the cure with a fever, or a potion (`potion.rs`: quickest from the belt).
    /// From the bag, it takes longer (`bag.rs`).
    pub(crate) fn item_ticks(&self, id: ActorId, slot: u16, def: u16, using: bool) -> Option<u32> {
        let a = self.actors.get(id)?;
        a.items.get(usize::from(slot)).filter(|i| i.def == def)?;
        let reach = self.reach_into(id, slot);
        let ticks = match (using, &self.defs.item(def)?.kind) {
            (false, ItemKind::Weapon { .. } | ItemKind::Shield(_) | ItemKind::Bow(_)) => {
                Some(self.defs.wield_time)
            }
            (true, ItemKind::Bandage { time, .. }) if a.body.wounds.iter().any(|w| !w.bandaged) => {
                let level = self.skill_level(id, Skill::FirstAid);
                Some(self.rules.skills.bandage(*time, level))
            }
            (true, ItemKind::Food { time, .. } | ItemKind::Drink { time, .. }) => {
                Some((*time).max(1))
            }
            (true, ItemKind::Cure { time }) if a.body.fever.is_some() => Some((*time).max(1)),
            (true, ItemKind::Decoy(d)) => Some(d.wind.max(1)),
            (true, ItemKind::Piece(p)) if self.can_put_up(id, *p).is_ok() => {
                Some(self.rules.building.time.max(1))
            }
            (true, ItemKind::Potion(d)) => self.drink_ticks(id, slot, d),
            // A shard is set in a socket (`shard.rs`); a support into the first set shard it
            // fits (`support.rs`).
            (true, ItemKind::Shard { .. }) if self.can_set_shard(id, slot, def).is_ok() => {
                Some(self.rules.shards.time.max(1))
            }
            (true, ItemKind::Support { .. }) if self.support_target(id, slot, def).is_ok() => {
                Some(self.rules.shards.time.max(1))
            }
            _ => None,
        };
        // Taking a thing in hand is at once out of a fight (`guard.rs`).
        ticks.map(|t| {
            if using {
                t + reach
            } else {
                self.equip_ticks(id, t + reach)
            }
        })
    }

    /// The ticks `id` would take to use the item at `slot` of its pack (still `def`) now, if it
    /// can: as `Intent::Use` would start it (for the client's bar and buttons).
    pub fn use_ticks(&self, id: ActorId, slot: u16, def: u16) -> Option<u32> {
        self.item_ticks(id, slot, def, true)
    }

    /// Ticks for `id` to take a stack, if it can: a moment, and more the heavier what it takes
    /// (a full bag, with what's in it).
    pub(crate) fn take_ticks(&self, id: ActorId, at: TilePos, slot: u16, def: u16) -> Option<u32> {
        let n = self.can_take(id, at, slot, def).ok()?;
        let item = *self.store(at).get(usize::from(slot))?;
        let kg = self.weight_of(&Item { count: n, ..item }) / 1000;
        Some(self.defs.take + self.defs.take_per_kg * kg)
    }
}
