//! Spells (`CONCEPT.md`: the Wizard, "Spells are timed actions, stated by their limits", and
//! "Spells work on the sense fields"): the Wizard's. Since the second playtest (2026-11-17:
//! "Spells are underwhelming") its first are for the fight, as Diablo's and Path of Exile's: a
//! bolt, a ball and a nova of fire, none wanting a reagent; the senses' three after them.
//!
//! - **A spell is data** (`data/spells.toml`): what it does (`SpellKind`), the mana it costs,
//!   its cast time, its range, how far it reaches round the spot, the light it gives and for how
//!   long, the noise of its words, and the component it uses up.
//! - **Casting is a timed action** (`Intent::Cast`) at a tile in range and in sight. The words
//!   are its wind-up and its tell, heard as far as they carry; a blow during them sets them back
//!   a little (rules.toml's `[casting] setback`; it broke them, D&D's concentration, until the
//!   second playtest: "hits set a cast back not break it"). On its strike the mana and the
//!   component go, and it takes effect.
//! - **Mana** (`Actor::mana`; since 2026-11-16, in place of D&D's slots) is the Wizard's
//!   resource, as Diablo's and Path of Exile's: a pool (its class's, more with a talent and with
//!   what it carries: `Boosts::mana`) that comes back by the second, at a rate that's a stat of
//!   its own (`World::mana_regen`: its class's, faster with each level of Arcana and with what it
//!   carries, `Boosts::mana_regen`), asleep or awake. Light costs none.
//! - **Each spell works on a sense,** on its spot (`World::zones`) for as long as it lasts:
//!   - Light: a pale light, to see by; and at night the dead that see it come to it, as to a
//!     fire: a lure.
//!   - Silence: inside it no sound is made at all: not a footstep, a blow, or a hammer.
//!   - Fog: the dead can't see into it or out of it.
//!   - Fireball: a burst on the spot, harming everything within its reach (you too). What it puts
//!     down burns, and the bodies there catch fire, so none of them gets up. It's heard far off,
//!     and lights the street for a moment.
//!   - Firebolt (`SpellKind::Bolt`): fire flies the line to the spot, as an arrow does, and the
//!     first one standing on it burns; a wall stops it. Quick words, little mana.
//!   - Fire Nova (`SpellKind::Nova`): fire bursts out from you, and everyone round you that you
//!     can see burns and is thrown back a tile (the shove's `knock_back`): the way out of a crowd.
//!     Cast on your own tile.
//!   - Frostbolt (a bolt of cold, since 2026-12-02, the blend's): a shard of ice flies the line,
//!     less harm than fire's but chilling what it strikes, slower, and two freeze a shambler still
//!     (`status.rs`).
//!   - Spark (a bolt of lightning that leaps, `SpellDef::chains`): from the one it strikes on to
//!     the nearest other one within its `radius`, twice, each struck once, shocking them; its harm
//!     anything from a tickle to a blow, as lightning's is.
//!
//!   What any of them does is `spell_hit`'s: its element's harm through `deal` (`hit.rs`), with
//!   that element's ailments; fire's sets the bodies it puts down alight.
//! - **Arcana** is the Wizard's skill: each spell cast teaches it, and each level casts faster, a
//!   fireball harms more, and a spell lasts longer on its spot (a fireball's flash is a moment
//!   whatever your Arcana). Its levels are `World::skill_level`'s, so "+3 to Arcana" on a thing
//!   in hand does all of it.

use crate::actor::{ActionKind, ActorId};
use crate::geom::{Dir8, TilePos};
use crate::hash::{Purpose, below, roll};
use crate::hit::{Element, Hit};
use crate::senses::line_of_sight;
use crate::skills::{On, Skill};
use crate::world::{Event, Sound, World};

/// What a spell does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "save", derive(serde::Serialize, serde::Deserialize))]
pub enum SpellKind {
    Light,
    Silence,
    Fog,
    Fireball,
    Bolt,
    Nova,
    /// The weapons' skills (`SpellDef::attack`; the fifteenth of `BACKLOG.md`): a blunt blow
    /// brought down on every one beside you; a blade swept through the three tiles before you; a
    /// spear driven through every one along its reach; an axe's cut that bleeds long.
    Slam,
    Sweep,
    Thrust,
    Rend,
}

/// A weapon's skill (`SpellKind::Slam` and on): the class of weapon it needs in hand, the stamina
/// it costs (`body::FULL` a hundred points), and what each of its blows is: per mille of the
/// weapon's harm, out of 10,000 more chance to knock down and to drive back, and per mille how
/// long an axe's bleeding lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attack {
    pub weapon: Skill,
    pub stamina: i32,
    pub blow: u32,
    pub fell: u32,
    pub push: u32,
    pub bleed: u32,
}

/// A weapon skill's blow, as `strike` reads it while the skill is delivered (`World::blow`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blow {
    pub harm: u32,
    pub fell: u32,
    pub push: u32,
    pub bleed: u32,
}

/// A spell, in the core's units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellDef {
    pub id: String,
    pub name: String,
    /// What it does, in a line.
    pub line: String,
    pub kind: SpellKind,
    /// Mana it costs, in thousandths of a point (0: none).
    pub mana: i32,
    /// Ticks of words: its wind-up.
    pub cast: u32,
    /// Tiles to the spot it's cast on.
    pub range: i32,
    /// Tiles it reaches round the spot: Silence's and Fog's reach, a fireball's burst.
    pub radius: i32,
    /// Tiles it lights round the spot (0: none): Light's light, a fireball's flash.
    pub light: i32,
    /// Ticks it lasts on the spot (its light too); 0: at once.
    pub lasts: u32,
    /// Tiles its words carry from the caster, and its burst from the spot (a fireball's).
    pub noise: i32,
    pub boom: i32,
    /// The harm its burst does, least and most, out of `body::FULL`.
    pub damage: (i32, i32),
    /// What its harm is (`hit.rs`): fire, cold or lightning, each bringing on its ailments
    /// (`status.rs`). Fire's sets the bodies it puts down alight.
    pub element: Element,
    /// A bolt that leaps (a Spark's): how many times it goes on from the one it struck to the
    /// nearest other one standing within `radius` tiles of it, each struck once.
    pub chains: u8,
    /// The item it uses up, by definition number.
    pub component: Option<u16>,
    /// What its shard needs of whoever sets it (`shard.rs`): each a level of a skill, of Strength
    /// or of Fitness.
    pub requires: Vec<(crate::shard::Need, u8)>,
    /// A weapon's skill, not a spell: what it needs in hand, costs and does (`Attack`).
    pub attack: Option<Attack>,
}

/// A spell lasting on a spot: its kind, where, how far it reaches (or lights), and the tick it
/// ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "save", derive(serde::Serialize, serde::Deserialize))]
pub struct Zone {
    pub kind: SpellKind,
    pub at: TilePos,
    pub radius: i32,
    pub until: u64,
}

impl Zone {
    fn holds(&self, at: TilePos) -> bool {
        at.z == self.at.z && at.dist2(self.at) <= i64::from(self.radius).pow(2)
    }
}

/// Why a spell can't be cast now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoCast {
    /// It isn't a spell this one knows (or there's no such spell).
    Unknown,
    /// Something has hold of you.
    Held,
    /// Not mana enough: it comes back by the second.
    NoMana,
    /// Not faith enough (a Cleric pays its spells in faith: `shard.rs`): prayer brings it back.
    NoFaith,
    /// Not stamina enough, or out of breath (anyone with neither mana nor faith pays in stamina).
    Winded,
    /// A weapon's skill, and no weapon of its class in hand.
    NoWeapon,
    /// Its component isn't in your pack.
    NoComponent,
    /// The spot is out of its range.
    TooFar,
    /// You can't see the spot.
    NoSight,
}

/// `n` per mille of `by`.
fn per(n: u32, by: u32) -> u32 {
    (u64::from(n) * u64::from(by) / 1000) as u32
}

impl World {
    /// A spell's definition.
    pub fn spell(&self, spell: u16) -> Option<&crate::spell::SpellDef> {
        self.defs.spells.get(usize::from(spell))
    }

    /// Whether `spell` cast on `at` would catch `id` in it: a fireball's burst harms all it holds,
    /// its caster too (`burst`). The others harm nobody. For aiming: the client warns before you
    /// cast one on yourself.
    pub fn spell_catches(&self, id: ActorId, spell: u16, at: TilePos) -> bool {
        let (Some(a), Some(s)) = (self.actors.get(id), self.supported(id, spell)) else {
            return false;
        };
        let burst = Zone {
            kind: s.kind,
            at,
            radius: s.radius,
            until: 0,
        };
        s.kind == SpellKind::Fireball && burst.holds(a.pos)
    }

    /// How far `spell` reaches round its spot as `id` would cast it, its supports' reach in it
    /// (`support.rs`): for the client's aim.
    pub fn spell_radius(&self, id: ActorId, spell: u16) -> i32 {
        self.supported(id, spell).map_or(0, |s| s.radius)
    }

    /// The spells `id` knows: its class's own, then those of the shards set in its sockets
    /// (`shard.rs`), in the order set.
    pub fn known_spells(&self, id: ActorId) -> Vec<u16> {
        let mut known = self.class_of(id).map_or(Vec::new(), |c| c.spells.clone());
        for shard in self.shards(id) {
            if let Some(spell) = self.shard_spell(shard.def)
                && !known.contains(&spell)
            {
                known.push(spell);
            }
        }
        known
    }

    /// The most mana `id` holds, in thousandths of a point: its class's, its talents' and what
    /// it carries gives (0 for a class without).
    pub fn max_mana(&self, id: ActorId) -> i32 {
        let class = self.class_of(id).map_or(0, |c| c.mana);
        if class <= 0 {
            return 0;
        }
        let talents: i32 = self.talents_of(id).map(|t| t.mana).sum();
        let base = class + talents + self.boosts(id).mana;
        // And as the stats make it (`stats.rs`).
        self.stat(id, &[crate::stats::Stat::MaxMana], i64::from(base)) as i32
    }

    /// The mana `id` has now, in thousandths of a point.
    pub fn mana(&self, id: ActorId) -> i32 {
        self.actors
            .get(id)
            .filter(|a| !a.dead)
            .map_or(0, |a| a.mana)
    }

    /// How fast `id`'s mana comes back, in thousandths of a point a second: its class's, a
    /// twentieth faster for each level of Arcana (`SkillRules::arcana_regen`), and as what it
    /// carries makes it (`Boosts::mana_regen`). 0 for a class without mana.
    pub fn mana_regen(&self, id: ActorId) -> i32 {
        let Some(class) = self.class_of(id).filter(|c| c.mana > 0) else {
            return 0;
        };
        let level = u32::from(self.skill_level(id, Skill::Arcana));
        let more = level * self.rules.skills.arcana_regen + self.boosts(id).mana_regen;
        let base = i64::from(class.mana_regen) * i64::from(1000 + more) / 1000;
        // And as the stats make it (`stats.rs`).
        self.stat(id, &[crate::stats::Stat::ManaRegen], base) as i32
    }

    /// Each tick: the living's mana comes back toward the most they hold (and what's more than
    /// that, once what gave it is put away, is let go).
    pub(crate) fn replenish_mana(&mut self) {
        for i in 0..self.characters.len() {
            let id = self.characters[i];
            let (most, regen) = (self.max_mana(id), self.mana_regen(id));
            if let Some(a) = self.actors.get_mut(id).filter(|a| !a.dead) {
                let back = regen / crate::world::TICKS_PER_SECOND as i32;
                a.mana = (a.mana + back).min(most).max(0);
            }
        }
    }

    /// How far `id` casts a spell, in tiles: the spell's range, and its talents'.
    pub fn spell_range(&self, id: ActorId, spell: u16) -> i32 {
        let more: i32 = self.talents_of(id).map(|t| t.range).sum();
        self.spell(spell).map_or(0, |s| s.range + more)
    }

    /// The ticks `id`'s words take: the spell's, quicker with Arcana and its talents; a weapon's
    /// skill's tell, quicker as attack speed is.
    pub fn cast_ticks(&self, id: ActorId, spell: u16) -> u32 {
        let Some(s) = self.spell(spell) else {
            return 0;
        };
        if s.attack.is_some() {
            let quick = [crate::stats::Stat::AttackSpeed];
            let ticks = self.quicken(id, &quick, s.cast.max(1));
            return self.support_words(id, spell, ticks);
        }
        let level = self.skill_level(id, Skill::Arcana);
        let ticks = self.rules.skills.cast_ticks(s.cast, level);
        let ticks = self
            .talents_of(id)
            .fold(ticks, |t, talent| per(t, talent.cast))
            .max(1);
        // And as its supports make the words (`support.rs`: Swift's quicker).
        let ticks = self.support_words(id, spell, ticks);
        // And as the stats make it quicker (`stats.rs`).
        self.quicken(id, &[crate::stats::Stat::CastSpeed], ticks)
    }

    /// The harm `id`'s `spell` does, least and most: the spell's, more with Arcana, and more with
    /// each level its shard has grown (`shard.rs`); a weapon's skill, its share of the weapon's.
    pub fn spell_harm(&self, id: ActorId, spell: u16) -> (i32, i32) {
        let Some(s) = self.spell(spell) else {
            return (0, 0);
        };
        if let Some(a) = s.attack {
            let (lo, hi) = self.swing_of(id).damage;
            let blow = self.blow_of(id, spell, a).harm;
            let share = |n: i32| (i64::from(n) * i64::from(blow) / 1000) as i32;
            return (share(lo), share(hi));
        }
        let level = self.skill_level(id, Skill::Arcana);
        let (lo, hi) = self.rules.skills.spell_harm(s.damage, level);
        let grown = u32::from(self.spell_level(id, spell).saturating_sub(1));
        let more = i64::from(1000 + grown * self.rules.shards.harm);
        // And as its supports make it (`support.rs`).
        let lift = |n: i32| self.support_harm(id, spell, i64::from(n) * more / 1000) as i32;
        let (lo, hi) = (lift(lo), lift(hi));
        // And as the stats make it (`stats.rs`): "20% increased spell damage".
        let stats = [crate::stats::Stat::Damage, crate::stats::Stat::SpellDamage];
        let more = |n: i32| self.stat(id, &stats, i64::from(n)) as i32;
        (more(lo), more(hi))
    }

    /// The ticks `id`'s `spell` lasts on its spot: the spell's, longer with Arcana. Fire's flash
    /// (a fireball's, a bolt's, a nova's) is a moment, whoever casts it.
    pub fn spell_lasts(&self, id: ActorId, spell: u16) -> u32 {
        let Some(s) = self.spell(spell) else {
            return 0;
        };
        if matches!(
            s.kind,
            SpellKind::Fireball | SpellKind::Bolt | SpellKind::Nova
        ) {
            return s.lasts;
        }
        let level = self.skill_level(id, Skill::Arcana);
        self.rules.skills.spell_lasts(s.lasts, level)
    }

    /// Whether `id` can cast `spell` on `at` now.
    pub fn can_cast(&self, id: ActorId, spell: u16, at: TilePos) -> Result<(), NoCast> {
        let a = self
            .actors
            .get(id)
            .filter(|a| !a.dead)
            .ok_or(NoCast::Unknown)?;
        let s = self.spell(spell).ok_or(NoCast::Unknown)?;
        if !self.known_spells(id).contains(&spell) {
            return Err(NoCast::Unknown);
        }
        if self.is_held(id) {
            return Err(NoCast::Held);
        }
        // Paid from its own pool (`shard.rs`): a Wizard's mana, a Cleric's faith, anyone's stamina.
        if !self.can_pay(id, spell) {
            return Err(match self.spell_cost(id, spell).0 {
                crate::shard::Pool::Mana => NoCast::NoMana,
                crate::shard::Pool::Faith => NoCast::NoFaith,
                crate::shard::Pool::Stamina => NoCast::Winded,
            });
        }
        if let Some(c) = s.component
            && !a.items.iter().any(|i| i.def == c)
        {
            return Err(NoCast::NoComponent);
        }
        // A weapon's skill wants a weapon of its class in hand (`combat.rs`).
        if let Some(attack) = s.attack
            && self.weapon_skill(id) != Some(attack.weapon)
        {
            return Err(NoCast::NoWeapon);
        }
        let range = i64::from(self.spell_range(id, spell));
        if at.z != a.pos.z || a.pos.dist2(at) > range * range {
            return Err(NoCast::TooFar);
        }
        if !line_of_sight(&self.grid, a.pos, at) {
            return Err(NoCast::NoSight);
        }
        Ok(())
    }

    /// The action casting `spell` on `at` is, if it can start: facing the spot, the words its
    /// wind-up.
    pub(crate) fn cast_action(
        &self,
        id: ActorId,
        spell: u16,
        at: TilePos,
    ) -> Option<(ActionKind, Dir8, u32)> {
        self.can_cast(id, spell, at).ok()?;
        Some((
            ActionKind::Cast { spell, at },
            self.toward(id, at),
            self.cast_ticks(id, spell),
        ))
    }

    /// The words are said (the action's strike): the mana and the component go, Arcana learns
    /// from it, and the spell takes effect, as strong and as long as your Arcana before it learnt.
    /// The words are heard as far as they carry.
    pub(crate) fn cast(&mut self, id: ActorId, spell: u16, at: TilePos) {
        if self.can_cast(id, spell, at).is_err() {
            return;
        }
        // As its supports make it (`support.rs`): its reach, leaps, noise and light.
        let Some(s) = self.supported(id, spell) else {
            return;
        };
        let hush = self.talents_of(id).fold(1000, |h, t| per(h, t.hush));
        let (harm, lasts) = (self.spell_harm(id, spell), self.spell_lasts(id, spell));
        self.pay_for_spell(id, spell);
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        if let Some(c) = s.component
            && let Some(slot) = a.items.iter().position(|i| i.def == c)
        {
            a.items[slot].count -= 1;
            if a.items[slot].count == 0 {
                a.items.remove(slot);
            }
        }
        let pos = a.pos;
        let words = (i64::from(s.noise) * i64::from(hush) / 1000) as i32;
        if words > 0 {
            self.emit(Sound {
                at: pos,
                loudness: words,
                by: Some(id),
            });
        }
        // A bolt is told where it stopped (what it struck, or a wall), a nova on you: the flight,
        // or the ring, drawn from there.
        let (at, struck) = match s.kind {
            SpellKind::Bolt => self.bolt_line(id, pos, at),
            SpellKind::Nova => (pos, None),
            _ => (at, None),
        };
        self.events.push(Event::Cast { who: id, spell, at });
        // A weapon's skill: its blows (`deliver`), teaching the weapon's skill as any blow does.
        if let Some(attack) = s.attack {
            self.deliver(id, spell, &s, attack, at);
            self.grow_shard(id, spell);
            return;
        }
        self.train(id, Skill::Arcana, self.rules.skills.cast, On::Once);
        // Its shard grows as it's cast (`shard.rs`).
        self.grow_shard(id, spell);
        let until = self.tick + u64::from(lasts);
        match s.kind {
            SpellKind::Silence | SpellKind::Fog => self.zones.push(Zone {
                kind: s.kind,
                at,
                radius: s.radius,
                until,
            }),
            SpellKind::Light => {}
            SpellKind::Fireball => self.burst(id, &s, at, harm),
            SpellKind::Bolt => {
                if let Some(target) = struck {
                    self.bolt_hits(id, &s, target, harm);
                }
            }
            SpellKind::Nova => self.nova(id, &s, harm),
            SpellKind::Slam | SpellKind::Sweep | SpellKind::Thrust | SpellKind::Rend => {}
        }
        // Its light, if it gives any: Light's own, a fireball's flash.
        if s.light > 0 && lasts > 0 {
            self.zones.push(Zone {
                kind: SpellKind::Light,
                at,
                radius: s.light,
                until,
            });
        }
    }

    /// A weapon's skill's blow for `id`, as its supports make it (`support.rs`).
    pub(crate) fn blow_of(&self, id: ActorId, spell: u16, a: Attack) -> Blow {
        Blow {
            harm: self.support_harm(id, spell, i64::from(a.blow)) as u32,
            fell: a.fell,
            push: a.push,
            bleed: a.bleed,
        }
    }

    /// A weapon's skill delivered toward `at`: its blows, each `strike`'s (the weapon's hit, harm,
    /// edge, armour, bone, wounds and wear), as its kind lays them: a slam on every tile beside you,
    /// a sweep through the three before you, a thrust through every one along the weapon's reach,
    /// a rend once.
    fn deliver(&mut self, id: ActorId, spell: u16, s: &SpellDef, a: Attack, at: TilePos) {
        let Some(me) = self.actors.get(id).map(|a| a.pos) else {
            return;
        };
        let facing = Dir8::toward(at.x - me.x, at.y - me.y).unwrap_or(self.toward(id, at));
        self.blow = Some(self.blow_of(id, spell, a));
        match s.kind {
            SpellKind::Slam => {
                for dir in Dir8::ALL {
                    self.strike_on(id, dir, Some(me.step(dir)));
                }
            }
            SpellKind::Sweep => {
                for turn in [-1, 0, 1] {
                    self.strike_on(id, facing.turned(turn), None);
                }
            }
            SpellKind::Thrust => {
                let mut p = me;
                for _ in 0..self.reach(id) {
                    p = p.step(facing);
                    self.strike_on(id, facing, Some(p));
                }
            }
            _ => self.strike_on(id, facing, None),
        }
        self.blow = None;
    }

    /// A fireball bursts on `at`: everything within its reach is harmed (its caster too), between
    /// `harm`'s least and most; what it puts down burns, as do the bodies lying there. Heard across
    /// the map.
    fn burst(&mut self, id: ActorId, s: &SpellDef, at: TilePos, harm: (i32, i32)) {
        let reach = Zone {
            kind: s.kind,
            at,
            radius: s.radius,
            until: 0,
        };
        let caught: Vec<ActorId> = self
            .actors
            .iter()
            .filter(|(_, a)| reach.holds(a.pos))
            .map(|(n, _)| n)
            .collect();
        for target in caught {
            if self.actors.get(target).is_some_and(|a| a.dead) {
                if s.element == Element::Fire && self.burnable(target) {
                    self.set_alight(target);
                }
                continue;
            }
            let damage = self.harm_roll(target, harm);
            self.spell_hit(id, s.element, target, damage);
        }
        self.emit(Sound {
            at,
            loudness: s.boom,
            by: Some(id),
        });
    }

    /// A spell's harm on `target`, between `harm`'s least and most, by the seed.
    fn harm_roll(&self, target: ActorId, harm: (i32, i32)) -> i32 {
        let (lo, hi) = harm;
        let span = (hi - lo).max(0) as u32 + 1;
        let r = roll(self.seed, self.tick, target.index() as u64, Purpose::Burst);
        lo + below(r, span) as i32
    }

    /// `id`'s spell harms `target` for `damage` of `element`, as much as it takes of it, its
    /// ailments with it (`hit.rs`, `status.rs`): it breaks off a wind-up (sets a spell's words
    /// back), startles it, ends a turning and wakes it; put down, it's `id`'s kill, and fire's
    /// burns on as a body.
    fn spell_hit(&mut self, id: ActorId, element: Element, target: ActorId, damage: i32) {
        let dealt = self.deal(Some(id), target, Hit::of(element, damage));
        let damage = dealt.total();
        self.interrupt(target);
        self.startle_by(target, id);
        self.unturn(target, id);
        self.wake(target, crate::needs::Woke::Hurt);
        self.events.push(Event::Scorched {
            who: id,
            target,
            damage,
            element,
        });
        if self.actors.get(target).is_some_and(|t| t.body.health <= 0) {
            self.put_down(Some(id), target);
            if element == Element::Fire && self.burnable(target) {
                self.set_alight(target);
            }
        }
    }

    /// A bolt strikes `first`; one that leaps (a Spark's `chains`) goes on from the one it struck
    /// to the nearest other one standing within its `radius` tiles that it can see (`Event::Leapt`),
    /// as many times as it leaps, each struck once, each its own harm.
    fn bolt_hits(&mut self, id: ActorId, s: &SpellDef, first: ActorId, harm: (i32, i32)) {
        let damage = self.harm_roll(first, harm);
        self.spell_hit(id, s.element, first, damage);
        let (mut struck, mut from) = (vec![first], first);
        for _ in 0..s.chains {
            let Some(next) = self.next_leap(id, from, s.radius, &struck) else {
                break;
            };
            self.events.push(Event::Leapt {
                who: id,
                from,
                to: next,
            });
            let damage = self.harm_roll(next, harm);
            self.spell_hit(id, s.element, next, damage);
            struck.push(next);
            from = next;
        }
    }

    /// Where a leap from `from` goes: the nearest one standing within `reach` tiles of it, in its
    /// line of sight, that isn't `id` (the caster) nor one already `struck`; the first by number
    /// among the nearest.
    fn next_leap(
        &self,
        id: ActorId,
        from: ActorId,
        reach: i32,
        struck: &[ActorId],
    ) -> Option<ActorId> {
        let at = self.actors.get(from)?.pos;
        self.actors
            .iter()
            .filter(|(n, a)| {
                *n != id
                    && !struck.contains(n)
                    && !a.dead
                    && a.pos.z == at.z
                    && at.steps_to(a.pos) <= reach
                    && line_of_sight(&self.grid, at, a.pos)
            })
            .min_by_key(|(n, a)| (at.dist2(a.pos), n.index()))
            .map(|(n, _)| n)
    }

    /// A bolt's flight from `from` toward `at`: tile to tile until a wall stops it, or the
    /// first one standing on the line (not its caster) takes it. Where it stopped, and who.
    fn bolt_line(&self, id: ActorId, from: TilePos, at: TilePos) -> (TilePos, Option<ActorId>) {
        let (mut last, mut struck) = (from, None);
        crate::senses::walk_line(from, at, |p, dir| {
            let next = p.step(dir);
            if !line_of_sight(&self.grid, p, next) {
                return false;
            }
            last = next;
            if let Some(&who) = self.occupied.get(&next)
                && who != id
                && self
                    .actors
                    .get(who)
                    .is_some_and(|a| !a.dead && a.pos == next)
            {
                struck = Some(who);
                return false;
            }
            true
        });
        (last, struck)
    }

    /// A fire nova bursts out from `id`: everyone within its reach round it that it can see (not
    /// itself) burns, and is thrown back a tile, away from it, if there's room.
    fn nova(&mut self, id: ActorId, s: &SpellDef, harm: (i32, i32)) {
        let Some(me) = self.actors.get(id).map(|a| a.pos) else {
            return;
        };
        let caught: Vec<(ActorId, TilePos)> = self
            .actors
            .iter()
            .filter(|(n, a)| {
                *n != id
                    && !a.dead
                    && a.pos.z == me.z
                    && me.steps_to(a.pos) <= s.radius.max(1)
                    && line_of_sight(&self.grid, me, a.pos)
            })
            .map(|(n, a)| (n, a.pos))
            .collect();
        for (target, at) in caught {
            let damage = self.harm_roll(target, harm);
            self.spell_hit(id, s.element, target, damage);
            let standing = self.actors.get(target).is_some_and(|t| !t.dead);
            if let (true, Some(away)) = (standing, Dir8::toward(at.x - me.x, at.y - me.y))
                && self.knock_back(target, at, away)
            {
                self.events.push(Event::DrivenBack { who: id, target });
            }
        }
        self.emit(Sound {
            at: me,
            loudness: s.boom,
            by: Some(id),
        });
    }

    /// The spells lasting now, on their spots.
    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    /// Whether a Silence holds `at`: no sound is made there.
    pub(crate) fn hushed(&self, at: TilePos) -> bool {
        self.zones
            .iter()
            .any(|z| z.kind == SpellKind::Silence && z.holds(at))
    }

    /// Whether a Fog holds `at`: the dead can't see into it, nor out.
    pub(crate) fn fogged(&self, at: TilePos) -> bool {
        self.zones
            .iter()
            .any(|z| z.kind == SpellKind::Fog && z.holds(at))
    }

    /// The spells' lights: where each is, and how far it lights.
    pub fn spell_lights(&self) -> impl Iterator<Item = (TilePos, i32)> + '_ {
        self.zones
            .iter()
            .filter(|z| z.kind == SpellKind::Light)
            .map(|z| (z.at, z.radius))
    }

    /// Each tick: the spells that have run their time end.
    pub(crate) fn fade_spells(&mut self) {
        if self.zones.is_empty() {
            return;
        }
        let tick = self.tick;
        self.zones.retain(|z| z.until > tick);
    }
}
