//! Stats and modifiers (`ARCHITECTURE.md`, the 2026-12-02 review: the blend's first foundation).
//!
//! - **A `Stat` is a number a build can change:** your pace, a swing's or a spell's speed, the
//!   harm you do, your life and mana, what stamina costs you.
//! - **Modifiers come in Path of Exile's three kinds:** added (to the base, in the stat's own
//!   units), increased (all of them summed, then applied once), and more (each multiplying in
//!   turn). Reduced and less are the same with a minus.
//! - **Their sources:** gear's properties (what's in hand, on the arm and worn: `Property::mods`,
//!   rolled within their tier as the rest of a property is), talents (`Talent::mods`) and
//!   statuses (`status.rs`: a chill's less speed, a shock's more harm taken) now; passives, shards
//!   and oaths as they come.
//! - **Each system works its number out as before, then asks `World::stat`** for what the
//!   sources make of it; with no source naming a stat, nothing changes. A new number a build can
//!   change goes through here from the start.
//!
//! Integers throughout, in a fixed order (the sources' order, then the kinds'), so a world stays
//! the same tick for tick.

use crate::actor::ActorId;
use crate::world::World;

/// A number a build can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stat {
    /// Your pace, walking and running.
    MoveSpeed,
    /// How quick a swing is: its wind-up and its recovery.
    AttackSpeed,
    /// How quick a spell's words are.
    CastSpeed,
    /// Every harm you do.
    Damage,
    /// A blow's and an arrow's harm.
    AttackDamage,
    /// A spell's harm.
    SpellDamage,
    /// The most health you have (tenths of a point, as health is).
    MaxLife,
    /// The most mana you hold (thousandths of a point, as mana is).
    MaxMana,
    /// How fast mana comes back.
    ManaRegen,
    /// What running, swings and the rest cost in stamina.
    StaminaCost,
    /// What a dodge roll costs in stamina.
    DodgeCost,
    /// The charges your kills give your flasks.
    FlaskCharges,
    /// What a flask gives back.
    FlaskRecovery,
    /// The harm any hit does you (`hit.rs`): a shock's "increased damage taken".
    DamageTaken,
}

impl Stat {
    pub const ALL: [Stat; 14] = [
        Stat::MoveSpeed,
        Stat::AttackSpeed,
        Stat::CastSpeed,
        Stat::Damage,
        Stat::AttackDamage,
        Stat::SpellDamage,
        Stat::MaxLife,
        Stat::MaxMana,
        Stat::ManaRegen,
        Stat::StaminaCost,
        Stat::DodgeCost,
        Stat::FlaskCharges,
        Stat::FlaskRecovery,
        Stat::DamageTaken,
    ];

    /// Its name in the data (`properties.toml`, `talents.toml`).
    pub fn id(self) -> &'static str {
        match self {
            Stat::MoveSpeed => "move_speed",
            Stat::AttackSpeed => "attack_speed",
            Stat::CastSpeed => "cast_speed",
            Stat::Damage => "damage",
            Stat::AttackDamage => "attack_damage",
            Stat::SpellDamage => "spell_damage",
            Stat::MaxLife => "max_life",
            Stat::MaxMana => "max_mana",
            Stat::ManaRegen => "mana_regen",
            Stat::StaminaCost => "stamina_cost",
            Stat::DodgeCost => "dodge_cost",
            Stat::FlaskCharges => "flask_charges",
            Stat::FlaskRecovery => "flask_recovery",
            Stat::DamageTaken => "damage_taken",
        }
    }

    /// The stat its data name names.
    pub fn from_id(id: &str) -> Option<Stat> {
        Stat::ALL.into_iter().find(|s| s.id() == id)
    }

    /// What it's called on a card.
    pub fn words(self) -> &'static str {
        match self {
            Stat::MoveSpeed => "movement speed",
            Stat::AttackSpeed => "attack speed",
            Stat::CastSpeed => "cast speed",
            Stat::Damage => "damage",
            Stat::AttackDamage => "attack damage",
            Stat::SpellDamage => "spell damage",
            Stat::MaxLife => "maximum life",
            Stat::MaxMana => "maximum mana",
            Stat::ManaRegen => "mana regeneration",
            Stat::StaminaCost => "stamina costs",
            Stat::DodgeCost => "stamina a roll costs",
            Stat::FlaskCharges => "flask charges gained",
            Stat::FlaskRecovery => "flask recovery",
            Stat::DamageTaken => "damage taken",
        }
    }

    /// What one of it is, for an added modifier's words: life in tenths of a point and mana in
    /// thousandths, as the core keeps them; 0 for a stat nothing is added to.
    pub fn unit(self) -> i32 {
        match self {
            Stat::MaxLife => 10,
            Stat::MaxMana => 1000,
            _ => 0,
        }
    }
}

/// A modifier's kind (Path of Exile's): added to the base, increased (summed with the rest),
/// or more (multiplying on its own).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModKind {
    Added,
    Increased,
    More,
}

/// One modifier: a stat, its kind, and its value: per mille for increased and more (100 is 10%;
/// below 0, reduced or less), in the stat's own units for added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Modifier {
    pub stat: Stat,
    pub kind: ModKind,
    pub value: i32,
}

impl Modifier {
    /// Its line on a card: "+10 to maximum life", "12% increased movement speed", "20% less
    /// damage".
    pub fn words(&self) -> String {
        let what = self.stat.words();
        let pct = |v: i32| {
            let tenths = v.unsigned_abs();
            if tenths.is_multiple_of(10) {
                format!("{}%", tenths / 10)
            } else {
                format!("{}.{}%", tenths / 10, tenths % 10)
            }
        };
        match self.kind {
            ModKind::Added => {
                let unit = self.stat.unit().max(1);
                let sign = if self.value < 0 { "-" } else { "+" };
                format!(
                    "{sign}{} to {what}",
                    self.value.unsigned_abs() / unit as u32
                )
            }
            ModKind::Increased if self.value < 0 => format!("{} reduced {what}", pct(self.value)),
            ModKind::Increased => format!("{} increased {what}", pct(self.value)),
            ModKind::More if self.value < 0 => format!("{} less {what}", pct(self.value)),
            ModKind::More => format!("{} more {what}", pct(self.value)),
        }
    }

    /// Itself at `by` per mille (a property rolled within its tier's range).
    pub fn scaled(&self, by: u32) -> Modifier {
        let value = (i64::from(self.value) * i64::from(by) + 500).div_euclid(1000) as i32;
        Modifier { value, ..*self }
    }
}

/// `base` as `mods` to any of `stats` make it: the base and what's added, then all the increased
/// together, then each more in turn (Path of Exile's sum). Never below 0.
pub fn apply(base: i64, mods: &[Modifier], stats: &[Stat]) -> i64 {
    let ours = || mods.iter().filter(|m| stats.contains(&m.stat));
    let added: i64 = ours()
        .filter(|m| m.kind == ModKind::Added)
        .map(|m| i64::from(m.value))
        .sum();
    let increased: i64 = ours()
        .filter(|m| m.kind == ModKind::Increased)
        .map(|m| i64::from(m.value))
        .sum();
    let mut x = (base + added) * (1000 + increased).max(0) / 1000;
    for m in ours().filter(|m| m.kind == ModKind::More) {
        x = x * (1000 + i64::from(m.value)).max(0) / 1000;
    }
    x.max(0)
}

impl World {
    /// Every modifier `id` has, from every source, in a fixed order: what's in its hand, on its
    /// arm and worn (in the order put on), then its talents, then its statuses.
    pub fn modifiers(&self, id: ActorId) -> Vec<Modifier> {
        let Some(a) = self.actors.get(id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in a.hands.iter().chain(&a.shield).chain(&a.worn) {
            for p in self.defs.properties_of(item) {
                out.extend_from_slice(&p.mods);
            }
        }
        for t in self.talents_of(id) {
            out.extend_from_slice(&t.mods);
        }
        for s in &a.statuses {
            s.modifiers(&mut out);
        }
        out
    }

    /// `base`, as `id`'s modifiers to any of `stats` make it: "increased damage" and "increased
    /// attack damage" both count on a blow, so a blow asks for both.
    pub fn stat(&self, id: ActorId, stats: &[Stat], base: i64) -> i64 {
        let mods = self.modifiers(id);
        if mods.is_empty() {
            return base;
        }
        apply(base, &mods, stats)
    }

    /// `ticks` as speed stats make them (increased attack or cast speed): divided by the speed,
    /// at least a tick if there were any, and never slower than ten times.
    pub fn quicken(&self, id: ActorId, stats: &[Stat], ticks: u32) -> u32 {
        if ticks == 0 {
            return 0;
        }
        let speed = self.stat(id, stats, 1000).max(100);
        ((i64::from(ticks) * 1000 / speed) as u32).max(1)
    }
}
