//! Support shards (the blend's: Path of Exile 2's support gems; `BACKLOG.md`'s fourteenth): what
//! changes a spell, set into the shard that holds it.
//!
//! - **A support shard** (`ItemKind::Support`, `data/supports.toml`, `items/supports.toml`) changes
//!   the spells whose tags it names (`Tag`, worked out from what a spell does: a bolt is a
//!   projectile, a fireball or a nova an area, Light, Silence and Fog zones; one that harms has
//!   its element's tag too).
//! - **Set into a skill shard** (`Intent::Support`), one in each of its support sockets: two at
//!   first, one more every few levels it grows (rules.toml's `[shards] supports` and
//!   `support_every`), each support once. It stays in the shard (`Item::supports`), taken out or
//!   traded with it; `Intent::Unsupport` takes one out into the pack.
//! - **What a support does** is to the spell it's in, as you cast it (`World::supported`): more
//!   or less harm, reach, leaps for a bolt, quicker words; Duskhold's own, Hushed (its words and
//!   burst heard less far), Shrouded (no flash: the dead don't see it go off) and Frugal (cheaper);
//!   and most cost more mana (or faith, or stamina). More harm, cost and words multiply, each
//!   support in turn, as Path of Exile's "more" does; reach and leaps add.

use crate::actor::ActorId;
use crate::hit::Element;
use crate::items::{Item, ItemKind};
use crate::spell::{SpellDef, SpellKind};
use crate::world::{Event, World};

/// What a spell is, for the supports: worked out from what it does (`SpellDef::has`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tag {
    Spell,
    /// A weapon's skill.
    Attack,
    Projectile,
    Area,
    Zone,
    Harm,
    Fire,
    Cold,
    Lightning,
}

impl Tag {
    pub const ALL: [Tag; 9] = [
        Tag::Spell,
        Tag::Attack,
        Tag::Projectile,
        Tag::Area,
        Tag::Zone,
        Tag::Harm,
        Tag::Fire,
        Tag::Cold,
        Tag::Lightning,
    ];

    /// Its name in the data (`supports.toml`'s `tags`).
    pub fn id(self) -> &'static str {
        match self {
            Tag::Spell => "spell",
            Tag::Attack => "attack",
            Tag::Projectile => "projectile",
            Tag::Area => "area",
            Tag::Zone => "zone",
            Tag::Harm => "harm",
            Tag::Fire => "fire",
            Tag::Cold => "cold",
            Tag::Lightning => "lightning",
        }
    }

    /// The tag its data name names.
    pub fn from_id(id: &str) -> Option<Tag> {
        Tag::ALL.into_iter().find(|t| t.id() == id)
    }

    /// What a card calls the spells of it: "projectile spells", "spells that harm".
    pub fn words(self) -> &'static str {
        match self {
            Tag::Spell => "any spell",
            Tag::Attack => "weapons' skills",
            Tag::Projectile => "bolts",
            Tag::Area => "spells that burst",
            Tag::Zone => "spells that last on their spot",
            Tag::Harm => "spells that harm",
            Tag::Fire => "fire spells",
            Tag::Cold => "cold spells",
            Tag::Lightning => "lightning spells",
        }
    }
}

impl SpellDef {
    /// Whether it's of `tag`: every spell is a spell; a bolt a projectile; a fireball or a nova an
    /// area; Light, Silence and Fog zones; one that harms harms, in its element.
    pub fn has(&self, tag: Tag) -> bool {
        let harms = self.damage.1 > 0 || self.attack.is_some();
        match tag {
            Tag::Spell => self.attack.is_none(),
            Tag::Attack => self.attack.is_some(),
            Tag::Projectile => self.kind == SpellKind::Bolt,
            Tag::Area => matches!(self.kind, SpellKind::Fireball | SpellKind::Nova),
            Tag::Zone => matches!(
                self.kind,
                SpellKind::Light | SpellKind::Silence | SpellKind::Fog
            ),
            Tag::Harm => harms,
            Tag::Fire => harms && self.element == Element::Fire,
            Tag::Cold => harms && self.element == Element::Cold,
            Tag::Lightning => harms && self.element == Element::Lightning,
        }
    }
}

/// A support, in the core's units (`supports.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SupportDef {
    pub id: String,
    pub name: String,
    /// What it does, in a line.
    pub line: String,
    /// The spells it supports: those of any of these tags.
    pub tags: Vec<Tag>,
    /// Per mille more harm (less below 0).
    pub harm: i32,
    /// Tiles more reach round its spot (a burst's, a zone's), and more leaps for a bolt.
    pub area: i32,
    pub leaps: u8,
    /// Per mille more cost, and more time for its words (quicker below 0).
    pub cost: i32,
    pub cast: i32,
    /// Per mille more noise (its words, its burst) and light (its flash, its glow); less below 0.
    pub noise: i32,
    pub light: i32,
}

impl SupportDef {
    /// Whether it supports `spell`.
    pub fn fits(&self, spell: &SpellDef) -> bool {
        self.tags.iter().any(|&t| spell.has(t))
    }
}

/// Why a support can't be set into a shard now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoSupport {
    /// Not a support, no shard in that socket, or not there (a stale slot).
    NotSupport,
    /// It doesn't support that shard's spell (its tags).
    Unfit,
    /// The shard holds it already.
    Twice,
    /// Every support socket of the shard holds one.
    Full,
}

/// A bolt's leaps from its supports, when it has no reach of its own: as far as a Spark's.
pub const LEAP_REACH: i32 = 3;

/// `n` as `per` per mille more makes it (less below 0).
fn more(n: i64, per: i32) -> i64 {
    n * i64::from(1000 + per).max(0) / 1000
}

impl World {
    /// A support, by its number in `Defs::supports`.
    pub fn support(&self, n: u16) -> Option<&SupportDef> {
        self.defs.supports.get(usize::from(n))
    }

    /// The support an item (by definition) is.
    pub fn support_of(&self, def: u16) -> Option<&SupportDef> {
        match self.defs.item(def)?.kind {
            ItemKind::Support { support } => self.support(support),
            _ => None,
        }
    }

    /// The support sockets a skill shard has: the rules' at first, one more every so many levels
    /// it grows, as many as `Item::supports` holds at most.
    pub fn support_sockets(&self, shard: &Item) -> u8 {
        let r = self.rules.shards;
        let grown = (self.shard_level(shard) - 1) / r.support_every.max(1);
        (r.supports + grown).min(shard.supports.len() as u8)
    }

    /// The supports set in a shard, as their item definitions.
    pub fn supports_in(&self, shard: &Item) -> Vec<u16> {
        shard
            .supports
            .iter()
            .filter(|&&s| s > 0)
            .map(|&s| s - 1)
            .collect()
    }

    /// The supports `id`'s shard holding `spell` has set in it.
    fn spell_supports(&self, id: ActorId, spell: u16) -> Vec<&SupportDef> {
        let Some(shard) = self
            .shards(id)
            .iter()
            .find(|i| self.shard_spell(i.def) == Some(spell))
        else {
            return Vec::new();
        };
        self.supports_in(shard)
            .into_iter()
            .filter_map(|def| self.support_of(def))
            .collect()
    }

    /// `spell` as `id` would cast it, as its supports make it: its reach, its leaps (as far as
    /// a Spark's when it has none of its own), the noise of its words and its burst, its light.
    pub fn supported(&self, id: ActorId, spell: u16) -> Option<SpellDef> {
        let mut s = self.spell(spell)?.clone();
        for p in self.spell_supports(id, spell) {
            if s.radius > 0 || matches!(s.kind, SpellKind::Fireball | SpellKind::Nova) {
                s.radius = (s.radius + p.area).max(1);
            }
            if p.leaps > 0 && s.kind == SpellKind::Bolt {
                s.chains = s.chains.saturating_add(p.leaps);
                s.radius = s.radius.max(LEAP_REACH);
            }
            s.noise = more(i64::from(s.noise), p.noise) as i32;
            s.boom = more(i64::from(s.boom), p.noise) as i32;
            s.light = more(i64::from(s.light), p.light) as i32;
        }
        Some(s)
    }

    /// A spell's `harm`, its `cost` or its words' `ticks` as `id`'s supports on it make them.
    pub(crate) fn support_harm(&self, id: ActorId, spell: u16, harm: i64) -> i64 {
        let supports = self.spell_supports(id, spell);
        supports.iter().fold(harm, |n, p| more(n, p.harm))
    }

    pub(crate) fn support_cost(&self, id: ActorId, spell: u16, cost: i64) -> i64 {
        let supports = self.spell_supports(id, spell);
        supports.iter().fold(cost, |n, p| more(n, p.cost))
    }

    pub(crate) fn support_words(&self, id: ActorId, spell: u16, ticks: u32) -> u32 {
        let supports = self.spell_supports(id, spell);
        let t = supports
            .iter()
            .fold(i64::from(ticks), |n, p| more(n, p.cast));
        (t as u32).max(u32::from(ticks > 0))
    }

    /// Whether the support at `slot` of `id`'s pack (still `def`) can be set into the shard in
    /// `socket` now: a support, a shard there whose spell it supports, not in it already, and a
    /// support socket free.
    pub fn can_support(
        &self,
        id: ActorId,
        socket: u8,
        slot: u16,
        def: u16,
    ) -> Result<(), NoSupport> {
        let a = self
            .actors
            .get(id)
            .filter(|a| !a.dead)
            .ok_or(NoSupport::NotSupport)?;
        a.items
            .get(usize::from(slot))
            .filter(|i| i.def == def)
            .ok_or(NoSupport::NotSupport)?;
        let support = self.support_of(def).ok_or(NoSupport::NotSupport)?;
        let shard = a
            .shards
            .get(usize::from(socket))
            .ok_or(NoSupport::NotSupport)?;
        let spell = self
            .shard_spell(shard.def)
            .and_then(|s| self.spell(s))
            .ok_or(NoSupport::NotSupport)?;
        if !support.fits(spell) {
            return Err(NoSupport::Unfit);
        }
        let held = self.supports_in(shard);
        if held.contains(&def) {
            return Err(NoSupport::Twice);
        }
        if held.len() >= usize::from(self.support_sockets(shard)) {
            return Err(NoSupport::Full);
        }
        Ok(())
    }

    /// The first shard set in `id`'s sockets the support at `slot` (still `def`) can go into.
    pub fn support_target(&self, id: ActorId, slot: u16, def: u16) -> Result<u8, NoSupport> {
        let n = self.shards(id).len() as u8;
        let mut why = NoSupport::NotSupport;
        for socket in 0..n {
            match self.can_support(id, socket, slot, def) {
                Ok(()) => return Ok(socket),
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    /// Sets the support at `slot` of `id`'s pack (still `def`) into the shard in `socket`.
    pub(crate) fn set_support(&mut self, id: ActorId, socket: u8, slot: u16, def: u16) {
        if self.can_support(id, socket, slot, def).is_err() {
            return;
        }
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let s = usize::from(slot);
        if a.items[s].count > 1 {
            a.items[s].count -= 1;
        } else {
            a.items.remove(s);
        }
        let shard = &mut a.shards[usize::from(socket)];
        if let Some(free) = shard.supports.iter_mut().find(|s| **s == 0) {
            *free = def + 1;
        }
        self.events.push(Event::Supported { who: id, item: def });
    }

    /// Whether `id` can take the support `at` out of the shard in `socket` now.
    pub fn can_unsupport(&self, id: ActorId, socket: u8, at: u8) -> bool {
        self.actors
            .get(id)
            .filter(|a| !a.dead)
            .and_then(|a| a.shards.get(usize::from(socket)))
            .and_then(|s| s.supports.get(usize::from(at)))
            .is_some_and(|&s| s > 0)
    }

    /// Takes the support `at` out of the shard in `id`'s `socket`, into the pack (at its feet
    /// with no room); the ones after it move up.
    pub(crate) fn unsupport(&mut self, id: ActorId, socket: u8, at: u8) {
        if !self.can_unsupport(id, socket, at) {
            return;
        }
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let supports = &mut a.shards[usize::from(socket)].supports;
        let k = usize::from(at);
        let def = supports[k] - 1;
        supports.copy_within(k + 1.., k);
        let last = supports.len() - 1;
        supports[last] = 0;
        self.carry_in(id, Item::new(def, 1));
        self.events.push(Event::Unsupported { who: id, item: def });
    }
}
