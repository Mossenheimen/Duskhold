//! Wardstone shards (`CONCEPT.md`'s blend: Path of Exile 2's skill gems; `BACKLOG.md`'s
//! thirteenth): the skills you find, not a class's fixed list.
//!
//! - **A shard** (`ItemKind::Shard`, `data/items/shards.toml`) holds a spell: its skill as data
//!   (`spells.toml`: what it does and how, its element, its timing, what it costs, what it needs).
//!   Found as loot (the old tombs, the barrows, a rare's pack), bought at the abbey.
//! - **Set** (used, as a potion is drunk: `Intent::Use`), it moves out of the pack into one of
//!   your sockets (`Actor::shards`, rules.toml's `[shards] sockets`), and the spell it holds is
//!   yours: on the bar, cast as any spell is. Any class can, if it's up to what the spell needs
//!   (`SpellDef::requires`: a level of a skill, of Strength or of Fitness). Taken out
//!   (`Intent::Unshard`), it goes back into the pack, and the spell with it.
//! - **What a spell costs is paid from your own pool** (`World::spell_cost`): a Wizard's mana; a
//!   Cleric's faith, as much; anyone else's stamina, `[shards] stamina` times as much, as the stats
//!   make stamina costs. Zomboid sets the cost.
//! - **A shard grows by use** (`Item::grown`): a point each time its spell is cast; its level by
//!   its points (`[shards] levels`), each level past the first `[shards] harm` more of its spell's
//!   harm. Taken out, dropped or traded, it keeps what it grew.
//! - **A class's kit sets its shards as it starts** (the Wizard's four: `World::equip`); a
//!   character from a save before shards (`Actor::attuned`) gets its kit's set as it loads, so
//!   the spells it knew aren't lost.

use crate::actor::ActorId;
use crate::items::{Item, ItemKind};
use crate::skills::Skill;
use crate::stats::Stat;
use crate::world::{Event, World};

/// What a spell needs of whoever sets its shard: a level of a skill (Arcana), of Strength or of
/// Fitness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Need {
    Skill(Skill),
    Strength,
    Fitness,
}

impl Need {
    /// What it's called on a card.
    pub fn name(self) -> &'static str {
        match self {
            Need::Skill(s) => s.name(),
            Need::Strength => "Strength",
            Need::Fitness => "Fitness",
        }
    }
}

/// Why a shard can't be set now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoShard {
    /// Not a shard, or not there (a stale slot).
    NotShard,
    /// Every socket holds one already.
    NoSocket,
    /// The spell it holds is yours already.
    Known,
    /// Not up to what its spell needs: this, at this level.
    Needs(Need, u8),
}

/// The pool a spell is paid from (`World::spell_cost`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pool {
    Mana,
    Faith,
    Stamina,
}

/// The shards' rules (rules.toml's `[shards]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShardRules {
    /// The sockets a character has.
    pub sockets: u8,
    /// The points a shard needs for each level past the first (level 2 at the first; 0: no more
    /// levels).
    pub levels: [u32; 9],
    /// Per mille more of its spell's harm, each level past the first.
    pub harm: u32,
    /// Per mille: the stamina points one with neither mana nor faith pays for each mana point a
    /// spell costs.
    pub stamina: u32,
    /// Ticks to set a shard, or take one out.
    pub time: u32,
    /// The support sockets a skill shard has at first, and the levels it grows for each one more
    /// (`support.rs`).
    pub supports: u8,
    pub support_every: u8,
}

impl Default for ShardRules {
    fn default() -> ShardRules {
        ShardRules {
            sockets: 6,
            levels: [10, 30, 60, 100, 150, 210, 280, 360, 450],
            harm: 100,
            stamina: 2000,
            time: 10,
            supports: 2,
            support_every: 4,
        }
    }
}

impl World {
    /// The shards set in `id`'s sockets, in the order they were set.
    pub fn shards(&self, id: ActorId) -> &[Item] {
        self.actors.get(id).map_or(&[], |a| &a.shards)
    }

    /// The spell a shard (by its definition) holds.
    pub fn shard_spell(&self, def: u16) -> Option<u16> {
        match self.defs.item(def)?.kind {
            ItemKind::Shard { spell } => Some(spell),
            _ => None,
        }
    }

    /// A shard's level, by what it has grown: 1, and one more for each of the rules' levels it
    /// has reached.
    pub fn shard_level(&self, item: &Item) -> u8 {
        let reached = self.rules.shards.levels.iter();
        1 + reached.filter(|&&p| p > 0 && item.grown >= p).count() as u8
    }

    /// The points a shard needs for its next level (None at its last).
    pub fn shard_next(&self, item: &Item) -> Option<u32> {
        let levels = self.rules.shards.levels.iter().copied();
        levels.filter(|&p| p > 0).find(|&p| item.grown < p)
    }

    /// The level of the shard `id` holds `spell` by: 1 for a spell it knows otherwise.
    pub fn spell_level(&self, id: ActorId, spell: u16) -> u8 {
        self.shards(id)
            .iter()
            .find(|i| self.shard_spell(i.def) == Some(spell))
            .map_or(1, |i| self.shard_level(i))
    }

    /// Whether `id` is up to what `spell` needs: each of its needs met.
    pub fn meets(&self, id: ActorId, spell: u16) -> Result<(), NoShard> {
        let s = self.spell(spell).ok_or(NoShard::NotShard)?;
        for &(need, level) in &s.requires {
            let has = match need {
                Need::Skill(skill) => self.skill_level(id, skill),
                Need::Strength => (self.strength(id) / 1000).min(255) as u8,
                Need::Fitness => (self.fitness(id) / 1000).min(255) as u8,
            };
            if has < level {
                return Err(NoShard::Needs(need, level));
            }
        }
        Ok(())
    }

    /// Whether `id` can set the shard at `slot` of its pack (still `def`) now: a shard, its spell
    /// not already `id`'s, a socket free, and up to what the spell needs.
    pub fn can_set_shard(&self, id: ActorId, slot: u16, def: u16) -> Result<(), NoShard> {
        let a = self
            .actors
            .get(id)
            .filter(|a| !a.dead)
            .ok_or(NoShard::NotShard)?;
        a.items
            .get(usize::from(slot))
            .filter(|i| i.def == def)
            .ok_or(NoShard::NotShard)?;
        let spell = self.shard_spell(def).ok_or(NoShard::NotShard)?;
        if self.known_spells(id).contains(&spell) {
            return Err(NoShard::Known);
        }
        if a.shards.len() >= usize::from(self.rules.shards.sockets) {
            return Err(NoShard::NoSocket);
        }
        self.meets(id, spell)
    }

    /// Sets the shard at `slot` of `id`'s pack (still `def`) in a socket: out of the pack, and its
    /// spell `id`'s.
    pub(crate) fn set_shard(&mut self, id: ActorId, slot: u16, def: u16) {
        if self.can_set_shard(id, slot, def).is_err() {
            return;
        }
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let s = usize::from(slot);
        let shard = Item {
            count: 1,
            bagged: false,
            belt: 0,
            cell: None,
            ..a.items[s]
        };
        if a.items[s].count > 1 {
            a.items[s].count -= 1;
        } else {
            a.items.remove(s);
        }
        a.shards.push(shard);
        self.events.push(Event::ShardSet { who: id, item: def });
    }

    /// Whether `id` can take the shard in its `socket` (still `def`) out now.
    pub fn can_unshard(&self, id: ActorId, socket: u8, def: u16) -> bool {
        self.actors
            .get(id)
            .filter(|a| !a.dead)
            .and_then(|a| a.shards.get(usize::from(socket)))
            .is_some_and(|i| i.def == def)
    }

    /// Takes the shard in `id`'s `socket` (still `def`) out, into the pack (at its feet with no
    /// room): its spell no longer `id`'s, and one of it being readied or cast let go.
    pub(crate) fn unshard(&mut self, id: ActorId, socket: u8, def: u16) {
        if !self.can_unshard(id, socket, def) {
            return;
        }
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let shard = a.shards.remove(usize::from(socket));
        self.carry_in(id, shard);
        self.events.push(Event::ShardUnset { who: id, item: def });
    }

    /// The shard holding `spell` for `id` grows a point as the spell is cast; a level reached is
    /// news.
    pub(crate) fn grow_shard(&mut self, id: ActorId, spell: u16) {
        let Some(k) = self
            .shards(id)
            .iter()
            .position(|i| self.shard_spell(i.def) == Some(spell))
        else {
            return;
        };
        let before = self.shard_level(&self.shards(id)[k]);
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        a.shards[k].grown = a.shards[k].grown.saturating_add(1);
        let shard = a.shards[k];
        let after = self.shard_level(&shard);
        if after > before {
            self.events.push(Event::ShardGrew {
                who: id,
                item: shard.def,
                level: after,
            });
        }
    }

    /// What `spell` costs `id`, and the pool it's paid from: a Wizard's mana (thousandths of a
    /// point); a Cleric's faith, as much; anyone else's stamina (its units, `body::FULL` a hundred
    /// points), `[shards] stamina` points for a mana point, as the stats make stamina costs.
    pub fn spell_cost(&self, id: ActorId, spell: u16) -> (Pool, i32) {
        // A weapon's skill: stamina, whoever swings it.
        if let Some(a) = self.spell(spell).and_then(|s| s.attack) {
            let units = self.support_cost(id, spell, i64::from(a.stamina));
            let units = self.stat(id, &[Stat::StaminaCost], units);
            return (Pool::Stamina, units as i32);
        }
        let mana = self.spell(spell).map_or(0, |s| s.mana);
        // As its supports make it (`support.rs`): most cost more, Frugal less.
        let mana = self.support_cost(id, spell, i64::from(mana)) as i32;
        if self.max_mana(id) > 0 {
            return (Pool::Mana, mana);
        }
        if self.max_faith(id) > 0 {
            return (Pool::Faith, mana);
        }
        // A mana point is a thousand; a stamina point ten of its units.
        let units = i64::from(mana) * i64::from(self.rules.shards.stamina) / 1000 / 100;
        let units = self.stat(id, &[Stat::StaminaCost], units);
        (Pool::Stamina, units as i32)
    }

    /// Whether `id` has what `spell` costs it: the mana or the faith; or the stamina, and not
    /// out of breath.
    pub fn can_pay(&self, id: ActorId, spell: u16) -> bool {
        let (pool, cost) = self.spell_cost(id, spell);
        let Some(a) = self.actors.get(id) else {
            return false;
        };
        match pool {
            Pool::Mana => a.mana >= cost,
            Pool::Faith => a.faith >= cost,
            Pool::Stamina => cost <= 0 || (!a.body.exhausted && a.body.endurance >= cost),
        }
    }

    /// `id` pays for `spell` from its pool.
    pub(crate) fn pay_for_spell(&mut self, id: ActorId, spell: u16) {
        let (pool, cost) = self.spell_cost(id, spell);
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        match pool {
            Pool::Mana => a.mana -= cost,
            Pool::Faith => a.faith -= cost,
            Pool::Stamina => a.body.spend(cost),
        }
    }

    /// The shards in `id`'s class kit (its first ones a new character sets), by definition.
    #[cfg(feature = "save")]
    fn kit_shards(&self, id: ActorId) -> Vec<Item> {
        let kit = self.class_of(id).and_then(|c| c.kit.as_ref());
        kit.map_or(&[][..], |k| k.pack.as_slice())
            .iter()
            .filter(|i| self.shard_spell(i.def).is_some())
            .copied()
            .collect()
    }

    /// The shards a new character's kit holds, set (as many as there are sockets), and the rest
    /// of them back for the pack; it's attuned.
    pub(crate) fn set_kit_shards(&mut self, id: ActorId, shards: Vec<Item>) -> Vec<Item> {
        let sockets = usize::from(self.rules.shards.sockets);
        let Some(a) = self.actors.get_mut(id) else {
            return shards;
        };
        a.attuned = true;
        let mut rest = Vec::new();
        for item in shards {
            for _ in 0..item.count {
                let one = Item { count: 1, ..item };
                if a.shards.len() < sockets {
                    a.shards.push(one);
                } else {
                    rest.push(one);
                }
            }
        }
        rest
    }

    /// As an older save loads (before shards): each character not yet attuned that has no shard
    /// set, nor one in its pack, gets its class kit's shards set (the spells its class knew
    /// then), once.
    #[cfg(feature = "save")]
    pub(crate) fn attune_older(&mut self) {
        for i in 0..self.characters.len() {
            let id = self.characters[i];
            let Some(a) = self.actors.get(id).filter(|a| !a.attuned) else {
                continue;
            };
            let carried = a.items.iter().any(|i| self.shard_spell(i.def).is_some());
            let shards = if a.dead || carried || !a.shards.is_empty() {
                Vec::new()
            } else {
                self.kit_shards(id)
            };
            let rest = self.set_kit_shards(id, shards);
            for item in rest {
                self.carry_in(id, item);
            }
        }
    }
}

#[cfg(all(test, feature = "save"))]
mod tests {
    use crate::actor::ActorKind;
    use crate::class::{Class, Kit};
    use crate::geom::TilePos;
    use crate::items::{Defs, Item, ItemDef, ItemKind};
    use crate::spell::{SpellDef, SpellKind};
    use crate::world::World;
    use std::sync::Arc;

    /// A world whose one class's kit holds a shard of its one spell, and a character of it.
    fn world() -> (World, crate::actor::ActorId) {
        let mut w = World::new(1);
        w.defs = Arc::new(Defs {
            items: vec![ItemDef {
                id: "bolt_shard".into(),
                name: "bolt shard".into(),
                weight: 100,
                stack: 1,
                kind: ItemKind::Shard { spell: 0 },
                worth: 0,
            }],
            spells: vec![SpellDef {
                id: "bolt".into(),
                name: "Bolt".into(),
                line: String::new(),
                kind: SpellKind::Bolt,
                mana: 1000,
                cast: 1,
                range: 4,
                radius: 0,
                light: 0,
                lasts: 0,
                noise: 0,
                boom: 0,
                damage: (10, 10),
                element: crate::hit::Element::Fire,
                chains: 0,
                component: None,
                requires: Vec::new(),
                attack: None,
            }],
            classes: vec![Class {
                id: "wizard".into(),
                mana: 10_000,
                kit: Some(Kit {
                    wield: None,
                    pack: vec![Item::new(0, 1)],
                }),
                ..Class::default()
            }],
            carry: 30_000,
            ..Defs::default()
        });
        w.grid
            .set_tile(TilePos::new(0, 0, 0), crate::grid::Tile::GRASS);
        let me = w
            .spawn(ActorKind::Character, TilePos::new(0, 0, 0))
            .unwrap();
        assert!(w.choose_class(me, 0));
        (w, me)
    }

    #[test]
    fn an_older_saves_character_gets_its_kits_shards_set_once() {
        // From before shards: none set, and not attuned.
        let (mut w, me) = world();
        if let Some(a) = w.actors.get_mut(me) {
            a.shards.clear();
            a.attuned = false;
        }
        w.attune_older();
        assert_eq!(w.known_spells(me), [0], "the spell its class knew");
        // Attuned, it's never given them again: one taken out and dropped stays gone.
        if let Some(a) = w.actors.get_mut(me) {
            a.shards.clear();
        }
        w.attune_older();
        assert!(w.known_spells(me).is_empty());
    }
}
