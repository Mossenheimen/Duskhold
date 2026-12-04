//! Spells (`data/spells.toml`), in a designer's units: seconds, tiles, points of health, the
//! component by item id.

use std::path::Path;

use dusk_core::{Defs, SpellDef, SpellKind};
use serde::Deserialize;

use crate::{DataError, check_unique, fail, points, read, ticks};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpellsFile {
    spell: Vec<SpellFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpellFile {
    id: String,
    name: String,
    line: String,
    /// What it does: light, silence, fog or fireball.
    kind: String,
    /// Mana it costs, in points (0, or left out: none).
    #[serde(default)]
    mana: f64,
    /// Seconds of words.
    cast: f64,
    /// Tiles to the spot.
    range: i32,
    /// Tiles it reaches round the spot, and tiles it lights.
    #[serde(default)]
    radius: i32,
    #[serde(default)]
    light: i32,
    /// Seconds it lasts on the spot (its light too).
    #[serde(default)]
    lasts: f64,
    /// Tiles its words carry, and its burst.
    #[serde(default)]
    noise: i32,
    #[serde(default)]
    boom: i32,
    /// The harm its burst does, least and most, in points.
    #[serde(default)]
    damage: (f64, f64),
    /// The item it uses up, by id (left out: none).
    #[serde(default)]
    component: Option<String>,
    /// What its harm is: fire, cold or lightning (the core's `hit.rs`; left out: fire).
    #[serde(default)]
    element: Option<String>,
    /// A bolt's leaps on to the next within `radius` (a Spark's; left out: none).
    #[serde(default)]
    chains: u8,
    /// What its shard needs of whoever sets it (the core's `shard.rs`): levels, by a skill's id, or
    /// strength or fitness (left out: nothing).
    #[serde(default)]
    requires: std::collections::BTreeMap<String, u8>,
    /// A weapon's skill (a slam, a sweep, a thrust, a rend): what it needs in hand and does.
    #[serde(default)]
    attack: Option<AttackFile>,
}

/// A weapon's skill, in a designer's units: the class of weapon (blade, blunt, axe or spear), the
/// stamina it costs (points), each blow's share of the weapon's harm, more chance to knock down
/// and to drive back (0 to 1), and how many times as long an axe's bleeding lasts.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttackFile {
    weapon: String,
    stamina: f64,
    blow: f64,
    #[serde(default)]
    fell: f64,
    #[serde(default)]
    push: f64,
    #[serde(default = "once")]
    bleed: f64,
}

fn once() -> f64 {
    1.0
}

/// The spells in `spells.toml` (left out: none). The items are `defs`', for the components.
pub(crate) fn load(dir: &Path, defs: &Defs) -> Result<Vec<SpellDef>, DataError> {
    let file = dir.join("spells.toml");
    if !file.exists() {
        return Ok(Vec::new());
    }
    let parsed: SpellsFile = read(&file)?;
    check_unique(&file, "spell", parsed.spell.iter().map(|s| &s.id))?;
    parsed
        .spell
        .iter()
        .map(|s| to_spell(&file, s, defs))
        .collect()
}

fn to_spell(file: &Path, s: &SpellFile, defs: &Defs) -> Result<SpellDef, DataError> {
    let bad = |m: &str| fail(file, format!("spell {:?}: {m}", s.id));
    let kind = match s.kind.as_str() {
        "light" => SpellKind::Light,
        "silence" => SpellKind::Silence,
        "fog" => SpellKind::Fog,
        "fireball" => SpellKind::Fireball,
        "bolt" => SpellKind::Bolt,
        "nova" => SpellKind::Nova,
        "slam" => SpellKind::Slam,
        "sweep" => SpellKind::Sweep,
        "thrust" => SpellKind::Thrust,
        "rend" => SpellKind::Rend,
        _ => {
            return Err(bad(
                "kind is light, silence, fog, fireball, bolt, nova, slam, sweep, thrust or rend",
            ));
        }
    };
    let weapon_kind = matches!(
        kind,
        SpellKind::Slam | SpellKind::Sweep | SpellKind::Thrust | SpellKind::Rend
    );
    let attack = match &s.attack {
        None if weapon_kind => return Err(bad("a weapon's skill has an attack table")),
        None => None,
        Some(_) if !weapon_kind => {
            return Err(bad(
                "an attack table is a weapon's skill's: slam, sweep, thrust or rend",
            ));
        }
        Some(a) => {
            let weapon = match a.weapon.as_str() {
                "blade" => dusk_core::Skill::Blade,
                "blunt" => dusk_core::Skill::Blunt,
                "axe" => dusk_core::Skill::Axe,
                "spear" => dusk_core::Skill::Spear,
                _ => return Err(bad("attack.weapon is blade, blunt, axe or spear")),
            };
            let shares = [a.fell, a.push];
            if !(0.0..=100.0).contains(&a.stamina)
                || !(0.1..=5.0).contains(&a.blow)
                || shares.iter().any(|x| !(0.0..=1.0).contains(x))
                || !(1.0..=10.0).contains(&a.bleed)
            {
                return Err(bad(
                    "attack: stamina 0 to 100 points, blow 0.1 to 5, fell and push 0 to 1, bleed \
                     1 to 10 times",
                ));
            }
            Some(dusk_core::Attack {
                weapon,
                stamina: (a.stamina * 10.0).round() as i32,
                blow: (a.blow * 1000.0).round() as u32,
                fell: (a.fell * 10_000.0).round() as u32,
                push: (a.push * 10_000.0).round() as u32,
                bleed: (a.bleed * 1000.0).round() as u32,
            })
        }
    };
    let tiles = [s.range, s.radius, s.light];
    if tiles.iter().any(|t| !(0..=20).contains(t)) || s.range < 1 {
        return Err(bad("range is 1 to 20 tiles, and radius and light 0 to 20"));
    }
    if !(0..=60).contains(&s.noise)
        || !(0..=60).contains(&s.boom)
        || !(0.0..=200.0).contains(&s.mana)
    {
        return Err(bad(
            "noise and boom are 0 to 60 tiles, mana 0 to 200 points",
        ));
    }
    if s.damage.0 < 0.0 || s.damage.0 > s.damage.1 || s.damage.1 > 200.0 {
        return Err(bad("damage is [least, most] points, from 0 to 200"));
    }
    // What each kind needs to do anything.
    let empty = match kind {
        SpellKind::Light => s.light == 0 || s.lasts <= 0.0,
        SpellKind::Silence | SpellKind::Fog => s.radius == 0 || s.lasts <= 0.0,
        SpellKind::Fireball | SpellKind::Nova => s.radius == 0 || s.damage.1 <= 0.0,
        SpellKind::Bolt => s.damage.1 <= 0.0,
        SpellKind::Slam | SpellKind::Sweep | SpellKind::Thrust | SpellKind::Rend => false,
    };
    if empty {
        return Err(bad(
            "it does nothing: a light lights and lasts, a silence or fog reaches and lasts, a \
             fireball or a nova reaches and harms, a bolt harms",
        ));
    }
    let element = match s.element.as_deref() {
        None => dusk_core::Element::Fire,
        Some(e) => dusk_core::Element::from_id(e)
            .ok_or_else(|| bad("element is fire, cold, lightning or holy"))?,
    };
    if s.chains > 0 && (kind != SpellKind::Bolt || s.radius < 1 || s.chains > 5) {
        return Err(bad(
            "chains are a bolt's leaps, up to 5, as far as its radius (1 or more)",
        ));
    }
    let mut requires = Vec::new();
    for (what, &level) in &s.requires {
        let need = match what.as_str() {
            "strength" => dusk_core::Need::Strength,
            "fitness" => dusk_core::Need::Fitness,
            id => match dusk_core::Skill::ALL.into_iter().find(|k| k.id() == id) {
                Some(skill) => dusk_core::Need::Skill(skill),
                None => return Err(bad("requires: a skill's id, strength or fitness")),
            },
        };
        if !(1..=10).contains(&level) {
            return Err(bad("requires: a level from 1 to 10"));
        }
        requires.push((need, level));
    }
    let component = match &s.component {
        None => None,
        Some(name) => Some(
            defs.items
                .iter()
                .position(|i| &i.id == name)
                .map(|n| n as u16)
                .ok_or_else(|| bad(&format!("component: no item called {name:?} in items/")))?,
        ),
    };
    Ok(SpellDef {
        id: s.id.clone(),
        name: s.name.clone(),
        line: s.line.clone(),
        kind,
        mana: (s.mana * 1000.0).round() as i32,
        cast: (ticks(file, &format!("spell {:?}: cast", s.id), s.cast)? as u32).max(1),
        range: s.range,
        radius: s.radius,
        light: s.light,
        lasts: ticks(file, &format!("spell {:?}: lasts", s.id), s.lasts)? as u32,
        noise: s.noise,
        boom: s.boom,
        damage: (points(s.damage.0), points(s.damage.1)),
        element,
        chains: s.chains,
        component,
        requires,
        attack,
    })
}
