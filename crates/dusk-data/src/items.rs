//! Items and loot tables (`data/items/*.toml`, `data/loot/*.toml`), the containers that use them
//! (`fixtures.toml`), and the start kit (`rules.toml`), turned into the core's `Defs`.

use std::path::Path;

use dusk_core::items::NEW;
use dusk_core::world::Swing;
use dusk_core::{Defs, Item, ItemDef, ItemKind, LootEntry, LootTable, Skill};
use serde::Deserialize;

use crate::{DataError, Fixture, chance, check_unique, fail, points, read, ticks};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemsFile {
    item: Vec<ItemFile>,
}

fn one() -> u16 {
    1
}

fn one_each() -> (u16, u16) {
    (1, 1)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemFile {
    id: String,
    name: String,
    /// Kilograms, for one.
    weight: f64,
    #[serde(default = "one")]
    stack: u16,
    #[serde(default)]
    weapon: Option<WeaponFile>,
    #[serde(default)]
    bandage: Option<BandageFile>,
    #[serde(default)]
    food: Option<FoodFile>,
    #[serde(default)]
    drink: Option<DrinkFile>,
    #[serde(default)]
    light: Option<LightFile>,
    #[serde(default)]
    cure: Option<CureFile>,
    /// A bow, shooting the item `ammo` names (`archery.rs` in the core).
    #[serde(default)]
    bow: Option<BowFile>,
    /// A shield, carried on the off arm (`shield.rs` in the core).
    #[serde(default)]
    shield: Option<ShieldFile>,
    /// Armour, worn (`armour.rs` in the core).
    #[serde(default)]
    armour: Option<crate::armour::ArmourFile>,
    /// A bag, worn on the back (`bag.rs` in the core).
    #[serde(default)]
    bag: Option<BagFile>,
    /// A decoy, wound and set down to rattle (`decoy.rs` in the core).
    #[serde(default)]
    decoy: Option<DecoyFile>,
    /// Something to put up (`build.rs` in the core): "door" or "wall".
    #[serde(default)]
    piece: Option<String>,
    /// A potion, drunk to work on you a while (`potion.rs` in the core).
    #[serde(default)]
    potion: Option<PotionFile>,
    /// A weapon's reach in tiles (left out: one; `combat.rs` in the core).
    #[serde(default)]
    reach: u8,
    /// A wardstone shard: the spell it holds, by id (`shard.rs` in the core; linked once the
    /// spells are read: `link_shards`).
    #[serde(default)]
    shard: Option<String>,
    /// A support shard: the support it is, by id (`support.rs` in the core; linked as a shard is).
    #[serde(default)]
    support: Option<String>,
    /// Oil: poured on a body and set alight, it burns it (`oil = true`).
    #[serde(default)]
    oil: bool,
    /// Holy water: poured on a body, it consecrates it, and it never gets up (`holy = true`).
    #[serde(default)]
    holy: bool,
    /// Fuel: put on a fire, it burns this many game hours (`fire.rs` in the core). Any kind
    /// of item can burn: a plank is still a plank.
    #[serde(default)]
    fuel: Option<f64>,
    /// XP one brings home the first time (`rules.toml`, [deeds]); 0 if left out.
    #[serde(default)]
    worth: f64,
    /// The cells it takes up in a grid, across and down (`pack.rs` in the core): a sword
    /// [1, 3], a jerkin [2, 3]. Left out: one cell.
    #[serde(default = "one_cell")]
    size: (u8, u8),
}

fn one_cell() -> (u8, u8) {
    (1, 1)
}

/// The most cells an item takes up, across or down: a bow is two across and four down.
pub(crate) const MOST_CELLS: u8 = 4;

/// A weapon's swing (as rules.toml's [attack]), the condition, out of 100, a blow costs it, and
/// the skill it trains and uses.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WeaponFile {
    wind_up: f64,
    recovery: f64,
    endurance: f64,
    hit: f64,
    damage: (f64, f64),
    noise: i32,
    wear: f64,
    skill: String,
}

/// A bow: its draw (seconds, the wind-up), its recovery, the breath a shot costs, its chance to
/// land up close, its harm (points), its noise and range (tiles), the item it shoots, and the
/// chance an arrow breaks on a hit.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BowFile {
    draw: f64,
    recovery: f64,
    endurance: f64,
    hit: f64,
    damage: (f64, f64),
    noise: i32,
    range: i32,
    ammo: String,
    breaks: f64,
}

fn bow(file: &Path, id: &str, b: &BowFile) -> Result<ItemKind, DataError> {
    let what = |part: &str| format!("item {id:?}: bow.{part}");
    let wind_up = ticks(file, &what("draw"), b.draw)? as u32;
    if wind_up == 0
        || b.damage.0 < 0.0
        || b.damage.0 > b.damage.1
        || b.noise < 0
        || !(1..=40).contains(&b.range)
    {
        return Err(fail(
            file,
            format!(
                "item {id:?}: a bow's draw is at least a tick, its damage [least, most], its noise 0 \
                 or more and its range 1 to 40 tiles"
            ),
        ));
    }
    Ok(ItemKind::Bow(dusk_core::archery::Ranged {
        swing: Swing {
            wind_up,
            recovery: ticks(file, &what("recovery"), b.recovery)? as u32,
            endurance: points(b.endurance),
            hit: chance(file, &what("hit"), b.hit)?,
            damage: (points(b.damage.0), points(b.damage.1)),
            noise: b.noise,
        },
        range: b.range,
        // Filled in once every item is read: its arrows may come later.
        ammo: u16::MAX,
        breaks: chance(file, &what("breaks"), b.breaks)?,
    }))
}

/// A shield: the chance it blocks a blow from ahead while you brace, the breath a block costs
/// (points), the condition a block takes off it (out of 100), and what it adds to a shove's
/// chance to knock down.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShieldFile {
    block: f64,
    endurance: f64,
    wear: f64,
    bash: f64,
}

fn shield(file: &Path, id: &str, s: &ShieldFile) -> Result<ItemKind, DataError> {
    if s.endurance < 0.0 || !(0.0..=100.0).contains(&s.wear) {
        return Err(fail(
            file,
            format!("item {id:?}: a shield's endurance is 0 or more, and its wear out of 100"),
        ));
    }
    Ok(ItemKind::Shield(dusk_core::shield::Guard {
        block: chance(file, &format!("item {id:?}: shield.block"), s.block)?,
        endurance: points(s.endurance),
        wear: (s.wear * 10.0).round() as u16,
        bash: chance(file, &format!("item {id:?}: shield.bash"), s.bash)?,
    }))
}

/// A bandage: seconds to put it on, and with a salve (a poultice), the share of the wound's
/// healing it leaves (left out: 1, a plain bandage).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BandageFile {
    time: f64,
    #[serde(default = "plain")]
    salve: f64,
}

fn plain() -> f64 {
    1.0
}

/// The cure for ghoul fever: seconds to take it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CureFile {
    time: f64,
}

/// Food: the hunger it takes away (points, out of 100) and seconds to eat it; the dread it
/// takes away (points; less than none adds to it); and the game days it keeps (left out: it
/// keeps).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FoodFile {
    nutrition: f64,
    time: f64,
    #[serde(default)]
    comfort: f64,
    #[serde(default)]
    keeps: f64,
}

/// Drink: the thirst it takes away and seconds to drink it; and the dread it takes away
/// (points: a tea's; left out: none).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DrinkFile {
    water: f64,
    time: f64,
    #[serde(default)]
    comfort: f64,
}

/// A bag: its grid, cells across and down, and the share of what's in it's weight it takes off
/// on your back.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BagFile {
    grid: (u8, u8),
    lighter: f64,
}

/// The most cells a grid has, across or down: Path of Exile's inventory is twelve by five.
pub(crate) const MOST_GRID: u8 = 16;

fn bag(file: &Path, id: &str, b: &BagFile) -> Result<ItemKind, DataError> {
    let (w, h) = b.grid;
    if !(1..=MOST_GRID).contains(&w) || !(1..=MOST_GRID).contains(&h) {
        return Err(fail(
            file,
            format!("item {id:?}: a bag's grid is 1 to {MOST_GRID} cells across and down"),
        ));
    }
    if !(0.0..=0.9).contains(&b.lighter) {
        return Err(fail(
            file,
            format!("item {id:?}: a bag is lighter by a share from 0 to 0.9"),
        ));
    }
    Ok(ItemKind::Bag(dusk_core::Bag {
        grid: b.grid,
        reduce: (b.lighter * 1000.0).round() as u32,
    }))
}

/// A potion: what it does, one of these (health or mana points back over its time; per cent
/// faster, less harm from blows, or less breath spent; or courage), the seconds it works for, and
/// the seconds to drink it from the belt.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PotionFile {
    #[serde(default)]
    life: Option<f64>,
    #[serde(default)]
    mana: Option<f64>,
    #[serde(default)]
    haste: Option<f64>,
    #[serde(default)]
    iron_skin: Option<f64>,
    #[serde(default)]
    vigour: Option<f64>,
    #[serde(default)]
    courage: bool,
    lasts: f64,
    time: f64,
    /// A flask (Path of Exile 2's): its charges full, and what a drink spends (left out: a
    /// potion, drunk once).
    #[serde(default)]
    charges: u16,
    #[serde(default)]
    per_use: u16,
}

fn potion(file: &Path, id: &str, p: &PotionFile) -> Result<ItemKind, DataError> {
    use dusk_core::Effect;
    let what = |part: &str| format!("item {id:?}: potion.{part}");
    // Points (out of 100 for health), and per cent: at most a share of all there is.
    let share = |x: f64| x > 0.0 && x <= 100.0;
    let effects = [
        p.life
            .map(|x| (Effect::Life, share(x), (x * 10.0).round() as i32)),
        p.mana.map(|x| {
            (
                Effect::Mana,
                x > 0.0 && x <= 1000.0,
                (x * 1000.0).round() as i32,
            )
        }),
        p.haste
            .map(|x| (Effect::Haste, share(x), (x * 10.0).round() as i32)),
        p.iron_skin
            .map(|x| (Effect::IronSkin, share(x), (x * 10.0).round() as i32)),
        p.vigour
            .map(|x| (Effect::Vigour, share(x), (x * 10.0).round() as i32)),
        p.courage.then_some((Effect::Courage, true, 1000)),
    ];
    let mut given = effects.into_iter().flatten();
    let (Some((effect, sane, amount)), None) = (given.next(), given.next()) else {
        return Err(fail(
            file,
            format!(
                "item {id:?}: a potion does one of life, mana, haste, iron_skin, vigour and courage"
            ),
        ));
    };
    if !sane || p.lasts <= 0.0 || p.time <= 0.0 {
        return Err(fail(
            file,
            format!(
                "item {id:?}: a potion's life is points out of 100, its mana points up to 1000, its                  haste, iron skin and vigour per cent up to 100; it lasts and takes time to drink"
            ),
        ));
    }
    if p.charges > 0 && (p.per_use == 0 || p.per_use > p.charges || p.charges > 500) {
        return Err(fail(
            file,
            format!(
                "item {id:?}: a flask's charges are up to 500, a drink's at least 1 and no more than all"
            ),
        ));
    }
    if p.charges == 0 && p.per_use > 0 {
        return Err(fail(
            file,
            format!("item {id:?}: per_use is a flask's: it has charges"),
        ));
    }
    Ok(ItemKind::Potion(dusk_core::Draught {
        charges: p.charges,
        per_use: p.per_use,
        effect,
        amount,
        lasts: (ticks(file, &what("lasts"), p.lasts)? as u32).max(1),
        time: (ticks(file, &what("time"), p.time)? as u32).max(1),
    }))
}

/// A decoy: seconds to wind it and set it down, before it starts, between rattles and in all;
/// and the tiles each rattle is heard.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecoyFile {
    wind: f64,
    delay: f64,
    every: f64,
    lasts: f64,
    noise: i32,
}

fn decoy(file: &Path, id: &str, d: &DecoyFile) -> Result<ItemKind, DataError> {
    let sane = d.wind > 0.0 && d.every >= 0.5 && d.lasts >= d.every && (1..=40).contains(&d.noise);
    if !sane {
        return Err(fail(
            file,
            format!(
                "item {id:?}: a decoy takes some time to wind, rattles every half second or less \
                 often, at least once, and is heard 1 to 40 tiles off"
            ),
        ));
    }
    let time = |what: &str, s: f64| -> Result<u32, DataError> {
        Ok(ticks(file, &format!("item {id:?}: decoy.{what}"), s)? as u32)
    };
    Ok(ItemKind::Decoy(dusk_core::Decoy {
        wind: time("wind", d.wind)?,
        delay: time("delay", d.delay)?,
        every: time("every", d.every)?,
        lasts: time("lasts", d.lasts)?,
        noise: d.noise,
    }))
}

/// A light: the tiles it lights round it, and the game hours it burns.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LightFile {
    radius: i32,
    burn: f64,
}

/// A light's burn time as the condition it loses a game minute (out of `NEW`): at least one, so
/// a light burns 1000 game minutes at most.
fn light(file: &Path, id: &str, l: &LightFile) -> Result<ItemKind, DataError> {
    if !(1..=20).contains(&l.radius) || !(l.burn > 0.0 && l.burn <= 16.0) {
        return Err(fail(
            file,
            format!(
                "item {id:?}: a light's radius is 1 to 20 tiles, and it burns above 0 and at \
                 most 16 game hours"
            ),
        ));
    }
    let wane = (f64::from(NEW) / (l.burn * 60.0)).round().max(1.0) as u16;
    Ok(ItemKind::Light {
        radius: l.radius,
        wane,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LootsFile {
    loot: Vec<LootFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LootFile {
    id: String,
    rolls: (u32, u32),
    /// Tiers its magic reaches past where it lies (0 to 2; left out, none): a rare's pack, a tomb.
    #[serde(default)]
    level: u8,
    items: Vec<LootLine>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LootLine {
    item: String,
    weight: u32,
    #[serde(default = "one_each")]
    count: (u16, u16),
    /// The chance what it gives is magic (`properties.toml`); left out, never.
    #[serde(default)]
    magic: f64,
    /// The chance it's one of the uniques made on it instead (`uniques.toml`); left out, never.
    #[serde(default)]
    unique: f64,
}

/// rules.toml's [items]: seconds each item action takes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ItemTimesFile {
    take: f64,
    per_kg: f64,
    drop: f64,
    wield: f64,
    unwield: f64,
    light: f64,
    douse: f64,
    /// Bags (`bag.rs` in the core): more to reach into one, to put one on, and to move a stack
    /// between the pockets and the bag. Left out: no time.
    #[serde(default)]
    from_bag: f64,
    #[serde(default)]
    bag_on: f64,
    #[serde(default)]
    shift: f64,
}

/// rules.toml's [belt]: its loops, how many of a potion each holds, and the seconds more a
/// potion takes to dig out of the pockets than to take off the belt (`potion.rs` in the core).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BeltFile {
    loops: u8,
    holds: u16,
    rummage: f64,
}

pub(crate) fn to_belt(file: &Path, b: &BeltFile) -> Result<dusk_core::Belt, DataError> {
    if !(1..=8).contains(&b.loops) || !(1..=20).contains(&b.holds) || b.rummage < 0.0 {
        return Err(fail(
            file,
            "belt: 1 to 8 loops, each holding 1 to 20, and rummage seconds of 0 or more",
        ));
    }
    Ok(dusk_core::Belt {
        loops: b.loops,
        holds: b.holds,
        rummage: ticks(file, "belt.rummage", b.rummage)? as u32,
    })
}

/// What a character starts with and can carry: rules.toml's [character].
pub(crate) struct Kit<'a> {
    pub carry: f64,
    /// Its pockets' grid, cells across and down (left out: room enough for anything).
    pub pockets: Option<(u8, u8)>,
    pub wield: Option<&'a str>,
    pub kit: &'a [String],
}

/// The `.toml` files in a folder that may not be there (a data set with no items).
fn files_maybe(dir: &Path) -> Result<Vec<std::path::PathBuf>, DataError> {
    if dir.is_dir() {
        crate::files_in(dir)
    } else {
        Ok(Vec::new())
    }
}

fn weapon(file: &Path, id: &str, w: &WeaponFile) -> Result<ItemKind, DataError> {
    let what = |part: &str| format!("item {id:?}: weapon.{part}");
    let wind_up = ticks(file, &what("wind_up"), w.wind_up)? as u32;
    if wind_up == 0 || w.damage.0 < 0.0 || w.damage.0 > w.damage.1 || w.noise < 0 {
        return Err(fail(
            file,
            format!(
                "item {id:?}: a weapon's wind-up must be at least a tick (0.1 s), its damage \
                 [least, most], its noise 0 or more"
            ),
        ));
    }
    if !(0.0..=100.0).contains(&w.wear) || w.endurance < 0.0 {
        return Err(fail(
            file,
            format!("item {id:?}: wear is out of 100, and endurance can't be negative"),
        ));
    }
    let Some(skill) = Skill::from_id(&w.skill).filter(|s| s.is_weapon()) else {
        let skills: Vec<&str> = Skill::ALL
            .iter()
            .filter(|s| s.is_weapon())
            .map(|s| s.id())
            .collect();
        return Err(fail(
            file,
            format!(
                "item {id:?}: weapon.skill {:?} isn't a weapon skill ({})",
                w.skill,
                skills.join(", ")
            ),
        ));
    };
    Ok(ItemKind::Weapon {
        swing: Swing {
            wind_up,
            recovery: ticks(file, &what("recovery"), w.recovery)? as u32,
            endurance: points(w.endurance),
            hit: chance(file, &what("hit"), w.hit)?,
            damage: (points(w.damage.0), points(w.damage.1)),
            noise: w.noise,
        },
        wear: (w.wear * 10.0).round() as u16,
        skill: Some(skill),
    })
}

/// Food or drink: what it takes off its need (points out of 100, as thousandths) and the ticks
/// it takes.
fn eaten(file: &Path, id: &str, what: &str, off: f64, time: f64) -> Result<(i32, u32), DataError> {
    if !(off > 0.0 && off <= 100.0) {
        return Err(fail(
            file,
            format!("item {id:?}: what {what} takes away is above 0 and at most 100"),
        ));
    }
    let t = ticks(file, &format!("item {id:?}: {what}.time"), time)?;
    Ok(((off * 1000.0).round() as i32, (t as u32).max(1)))
}

/// The shards' spells (`shard = "spell id"`) and the support shards' supports (`support = "id"`),
/// linked once the spells and the supports are read: each item file read again for them alone.
pub(crate) fn link_shards(dir: &Path, defs: &mut Defs) -> Result<(), DataError> {
    #[derive(Deserialize)]
    struct Shards {
        #[serde(default)]
        item: Vec<Shard>,
    }
    #[derive(Deserialize)]
    struct Shard {
        id: String,
        #[serde(default)]
        shard: Option<String>,
        #[serde(default)]
        support: Option<String>,
    }
    for file in files_maybe(&dir.join("items"))? {
        for i in read::<Shards>(&file)?.item {
            if let Some(support) = &i.support {
                let Some(n) = defs.supports.iter().position(|s| &s.id == support) else {
                    return Err(fail(
                        &file,
                        format!(
                            "item {:?}: support: no support called {support:?} in supports.toml",
                            i.id
                        ),
                    ));
                };
                if let Some(d) = defs.items.iter_mut().find(|d| d.id == i.id) {
                    d.kind = ItemKind::Support { support: n as u16 };
                }
            }
            let Some(spell) = i.shard else {
                continue;
            };
            let Some(n) = defs.spells.iter().position(|s| s.id == spell) else {
                return Err(fail(
                    &file,
                    format!(
                        "item {:?}: shard: no spell called {spell:?} in spells.toml",
                        i.id
                    ),
                ));
            };
            if let Some(d) = defs.items.iter_mut().find(|d| d.id == i.id) {
                d.kind = ItemKind::Shard { spell: n as u16 };
            }
        }
    }
    Ok(())
}

/// Loads the items and loot tables and puts the `Defs` together.
pub(crate) fn load_defs(
    dir: &Path,
    rules_file: &Path,
    kit: Kit,
    times: &ItemTimesFile,
    fixtures: &[Fixture],
) -> Result<Defs, DataError> {
    let mut items: Vec<ItemDef> = Vec::new();
    // The bows, to give their arrows' numbers once every item is read.
    let mut bows: Vec<(usize, String, std::path::PathBuf)> = Vec::new();
    // What burns, by item number, and its game minutes.
    let mut fuel: Vec<(u16, u32)> = Vec::new();
    // The cells each takes up, by item number (`pack.rs` in the core).
    let mut sizes: Vec<(u8, u8)> = Vec::new();
    // The tiles each weapon's blow reaches, by item number (`combat.rs` in the core).
    let mut reaches: Vec<u8> = Vec::new();
    for file in files_maybe(&dir.join("items"))? {
        for i in read::<ItemsFile>(&file)?.item {
            let (w, h) = i.size;
            if !(1..=MOST_CELLS).contains(&w) || !(1..=MOST_CELLS).contains(&h) {
                return Err(fail(
                    &file,
                    format!(
                        "item {:?}: size is 1 to {MOST_CELLS} cells across and down",
                        i.id
                    ),
                ));
            }
            let kinds = [
                i.weapon.is_some(),
                i.bandage.is_some(),
                i.food.is_some(),
                i.drink.is_some(),
                i.light.is_some(),
                i.cure.is_some(),
                i.oil,
                i.holy,
                i.shield.is_some(),
                i.bow.is_some(),
                i.armour.is_some(),
                i.bag.is_some(),
                i.decoy.is_some(),
                i.piece.is_some(),
                i.potion.is_some(),
                i.shard.is_some(),
                i.support.is_some(),
            ];
            if kinds.iter().filter(|&&k| k).count() > 1 {
                return Err(fail(
                    &file,
                    format!(
                        "item {:?} is more than one of weapon, bandage, food, drink, light, cure, oil, holy, shield, bow, armour, bag, decoy, piece, potion, shard and support",
                        i.id
                    ),
                ));
            }
            if !(i.weight > 0.0 && i.weight < 1000.0)
                || i.stack == 0
                || !(0.0..1e6).contains(&i.worth)
            {
                return Err(fail(
                    &file,
                    format!(
                        "item {:?}: its weight must be above 0 kg, its stack at least 1, its \
                         worth 0 or more",
                        i.id
                    ),
                ));
            }
            let kind = if let Some(w) = &i.weapon {
                weapon(&file, &i.id, w)?
            } else if let Some(b) = &i.bandage {
                let time = ticks(&file, &format!("item {:?}: bandage.time", i.id), b.time)?;
                if !(b.salve > 0.0 && b.salve <= 1.0) {
                    return Err(fail(
                        &file,
                        format!(
                            "item {:?}: bandage.salve is the share of the healing left, above 0 and at most 1",
                            i.id
                        ),
                    ));
                }
                ItemKind::Bandage {
                    time: (time as u32).max(1),
                    salve: (b.salve * 1000.0).round() as u16,
                }
            } else if let Some(f) = &i.food {
                let (nutrition, time) = eaten(&file, &i.id, "food", f.nutrition, f.time)?;
                if !(-100.0..=100.0).contains(&f.comfort) || !(0.0..=1000.0).contains(&f.keeps) {
                    return Err(fail(
                        &file,
                        format!(
                            "item {:?}: food.comfort is points from -100 to 100, food.keeps game days from 0 (left out: it keeps)",
                            i.id
                        ),
                    ));
                }
                // Its condition a game hour, from the days it keeps.
                let spoils = if f.keeps > 0.0 {
                    (1000.0 / (f.keeps * 24.0)).round().clamp(1.0, 1000.0) as u16
                } else {
                    0
                };
                ItemKind::Food {
                    nutrition,
                    time,
                    comfort: (f.comfort * 1000.0).round() as i32,
                    spoils,
                }
            } else if let Some(d) = &i.drink {
                let (water, time) = eaten(&file, &i.id, "drink", d.water, d.time)?;
                if !(-100.0..=100.0).contains(&d.comfort) {
                    return Err(fail(
                        &file,
                        format!("item {:?}: drink.comfort is points from -100 to 100", i.id),
                    ));
                }
                ItemKind::Drink {
                    water,
                    time,
                    comfort: (d.comfort * 1000.0).round() as i32,
                }
            } else if let Some(l) = &i.light {
                light(&file, &i.id, l)?
            } else if let Some(c) = &i.cure {
                let time = ticks(&file, &format!("item {:?}: cure.time", i.id), c.time)?;
                ItemKind::Cure {
                    time: (time as u32).max(1),
                }
            } else if let Some(b) = &i.bow {
                bows.push((items.len(), b.ammo.clone(), file.clone()));
                bow(&file, &i.id, b)?
            } else if let Some(s) = &i.shield {
                shield(&file, &i.id, s)?
            } else if let Some(a) = &i.armour {
                crate::armour::armour(&file, &i.id, a)?
            } else if let Some(b) = &i.bag {
                bag(&file, &i.id, b)?
            } else if let Some(d) = &i.decoy {
                decoy(&file, &i.id, d)?
            } else if let Some(p) = &i.potion {
                potion(&file, &i.id, p)?
            } else if i.shard.is_some() {
                // Its spell's number once the spells are read (`link_shards`).
                if i.stack != 1 {
                    return Err(fail(
                        &file,
                        format!("item {:?}: a shard grows on its own: stack 1", i.id),
                    ));
                }
                ItemKind::Shard { spell: u16::MAX }
            } else if i.support.is_some() {
                // Its support's number once the supports are read (`link_shards`).
                ItemKind::Support { support: u16::MAX }
            } else if let Some(p) = &i.piece {
                ItemKind::Piece(match p.as_str() {
                    "door" => dusk_core::Piece::Door,
                    "wall" => dusk_core::Piece::Wall,
                    _ => {
                        return Err(fail(
                            &file,
                            format!("item {:?}: piece is \"door\" or \"wall\"", i.id),
                        ));
                    }
                })
            } else if i.oil {
                ItemKind::Oil
            } else if i.holy {
                ItemKind::Holy
            } else {
                ItemKind::Other
            };
            if let Some(hours) = i.fuel {
                if !(hours > 0.0 && hours <= 24.0) {
                    return Err(fail(
                        &file,
                        format!(
                            "item {:?}: fuel burns above 0 and at most 24 game hours",
                            i.id
                        ),
                    ));
                }
                fuel.push((items.len() as u16, (hours * 60.0).round().max(1.0) as u32));
            }
            if i.reach > 0 && (i.weapon.is_none() || i.reach > 3) {
                return Err(fail(
                    &file,
                    format!("item {:?}: reach is a weapon's, 1 to 3 tiles", i.id),
                ));
            }
            items.push(ItemDef {
                weight: (i.weight * 1000.0).round() as u32,
                id: i.id,
                name: i.name,
                stack: i.stack,
                worth: (i.worth * 1000.0).round() as u32,
                kind,
            });
            reaches.push(i.reach);
            sizes.push(i.size);
        }
    }
    check_unique(&dir.join("items"), "item", items.iter().map(|i| &i.id))?;
    for (n, ammo, file) in bows {
        let Some(a) = items.iter().position(|i| i.id == ammo) else {
            return Err(fail(
                &file,
                format!("item {:?}: bow.ammo: no item called {ammo:?}", items[n].id),
            ));
        };
        if let ItemKind::Bow(r) = &mut items[n].kind {
            r.ammo = a as u16;
        }
    }
    let item = |file: &Path, name: &str| -> Result<u16, DataError> {
        items
            .iter()
            .position(|i| i.id == name)
            .map(|n| n as u16)
            .ok_or_else(|| fail(file, format!("no item called {name:?} in items/")))
    };

    let mut loot: Vec<LootTable> = Vec::new();
    for file in files_maybe(&dir.join("loot"))? {
        for t in read::<LootsFile>(&file)?.loot {
            if t.rolls.0 > t.rolls.1 || t.items.iter().all(|l| l.weight == 0) || t.level > 2 {
                return Err(fail(
                    &file,
                    format!(
                        "loot {:?}: rolls are [fewest, most], some line needs a weight, and level is 0 to 2",
                        t.id
                    ),
                ));
            }
            let mut entries = Vec::new();
            for line in &t.items {
                let chance = |x: f64| (0.0..=1.0).contains(&x);
                if line.count.0 > line.count.1 || !chance(line.magic) || !chance(line.unique) {
                    return Err(fail(
                        &file,
                        format!(
                            "loot {:?}: count is [fewest, most], magic and unique chances from 0 to 1",
                            t.id
                        ),
                    ));
                }
                entries.push(LootEntry {
                    item: item(&file, &line.item)?,
                    weight: line.weight,
                    count: line.count,
                    magic: (line.magic * 10_000.0).round() as u32,
                    unique: (line.unique * 10_000.0).round() as u32,
                });
            }
            loot.push(LootTable {
                id: t.id,
                rolls: t.rolls,
                level: t.level,
                entries,
            });
        }
    }
    check_unique(&dir.join("loot"), "loot table", loot.iter().map(|t| &t.id))?;

    let fixtures_file = dir.join("fixtures.toml");
    let mut containers = vec![None];
    let mut grids = vec![(0, 0)];
    for f in fixtures {
        if f.grid.is_some() && f.loot.is_none() {
            return Err(fail(
                &fixtures_file,
                format!("fixture {:?}: only a container (loot) has a grid", f.id),
            ));
        }
        let grid = f.grid.unwrap_or((0, 0));
        if f.grid.is_some()
            && (!(1..=MOST_GRID).contains(&grid.0) || !(1..=MOST_GRID).contains(&grid.1))
        {
            return Err(fail(
                &fixtures_file,
                format!(
                    "fixture {:?}: a grid is 1 to {MOST_GRID} cells across and down",
                    f.id
                ),
            ));
        }
        grids.push(grid);
        containers.push(match &f.loot {
            None => None,
            Some(name) => Some(
                loot.iter()
                    .position(|t| &t.id == name)
                    .map(|n| n as u16)
                    .ok_or_else(|| {
                        fail(
                            &fixtures_file,
                            format!("fixture {:?}: no loot table called {name:?}", f.id),
                        )
                    })?,
            ),
        });
    }

    let wield = match kit.wield {
        None => None,
        Some(name) => {
            let n = item(rules_file, name)?;
            if !matches!(items[usize::from(n)].kind, ItemKind::Weapon { .. }) {
                return Err(fail(
                    rules_file,
                    format!("character.wield: {name:?} isn't a weapon"),
                ));
            }
            Some(n)
        }
    };
    let mut defs = Defs {
        // Filled in by the loader, from creatures/.
        creatures: Vec::new(),
        items: Vec::new(),
        loot,
        fixtures: std::iter::once(String::new())
            .chain(fixtures.iter().map(|f| f.id.clone()))
            .collect(),
        containers,
        grids,
        beds: std::iter::once(false)
            .chain(fixtures.iter().map(|f| f.bed))
            .collect(),
        wells: std::iter::once(false)
            .chain(fixtures.iter().map(|f| f.water))
            .collect(),
        shrines: std::iter::once(false)
            .chain(fixtures.iter().map(|f| f.shrine))
            .collect(),
        // Filled in by the loader, from the fixtures' forage and rules.toml's [foraging].
        plants: Vec::new(),
        bare: 0,
        hearths: std::iter::once(0)
            .chain(fixtures.iter().map(|f| f.fire))
            .collect(),
        // The longest-burning first: what goes on a fire before the rest.
        fuel: {
            fuel.sort_by_key(|&(item, minutes)| (std::cmp::Reverse(minutes), item));
            fuel
        },
        wield,
        kit: Vec::new(),
        carry: (kit.carry * 1000.0).round().max(0.0) as u32,
        pockets: match kit.pockets {
            None => (MOST_GRID, MOST_GRID),
            Some((w, h)) if (1..=MOST_GRID).contains(&w) && (1..=MOST_GRID).contains(&h) => (w, h),
            Some(_) => {
                return Err(fail(
                    rules_file,
                    format!(
                        "character.pockets: a grid 1 to {MOST_GRID} cells across and down (left \
                         out: room enough)"
                    ),
                ));
            }
        },
        sizes,
        take: ticks(rules_file, "items.take", times.take)? as u32,
        take_per_kg: ticks(rules_file, "items.per_kg", times.per_kg)? as u32,
        drop: ticks(rules_file, "items.drop", times.drop)? as u32,
        wield_time: (ticks(rules_file, "items.wield", times.wield)? as u32).max(1),
        unwield_time: (ticks(rules_file, "items.unwield", times.unwield)? as u32).max(1),
        light_time: (ticks(rules_file, "items.light", times.light)? as u32).max(1),
        douse_time: (ticks(rules_file, "items.douse", times.douse)? as u32).max(1),
        from_bag: ticks(rules_file, "items.from_bag", times.from_bag)? as u32,
        bag_on: ticks(rules_file, "items.bag_on", times.bag_on)? as u32,
        shift: ticks(rules_file, "items.shift", times.shift)? as u32,
        // Filled in by the loader, from rules.toml's [barricade] and holdouts.toml.
        boarding: None,
        // Filled in by the loader, from recipes.toml, rules.toml's [crafting] and the fixtures.
        recipes: Vec::new(),
        breaking: None,
        planks: Vec::new(),
        holdouts: Vec::new(),
        counters: Vec::new(),
        coin: None,
        // Filled in by the loader, from names.toml and rules.toml's [revenant].
        given: Vec::new(),
        family: Vec::new(),
        revenant: None,
        // Filled in by the loader, from affixes.toml and names.toml.
        affixes: Vec::new(),
        rare_names: Vec::new(),
        thing_names: dusk_core::ThingNames::default(),
        // Filled in by the loader, from properties.toml and rules.toml's [magic].
        properties: Vec::new(),
        magic: dusk_core::MagicRules::default(),
        // Filled in by the loader, from rules.toml's [quality], and uniques.toml.
        quality: dusk_core::QualityRules::default(),
        uniques: Vec::new(),
        // Filled in by the loader, from classes.toml and talents.toml, and spells.toml.
        classes: Vec::new(),
        talents: Vec::new(),
        spells: Vec::new(),
        // Filled in by the loader, from supports.toml.
        supports: Vec::new(),
        reaches,
    };
    let mut start = Vec::new();
    for name in kit.kit {
        start.push(Item::new(item(rules_file, name)?, 1));
    }
    defs.items = items;
    for i in start {
        let mut kit = std::mem::take(&mut defs.kit);
        defs.stow(&mut kit, i);
        defs.kit = kit;
    }
    Ok(defs)
}

/// What every character starts with fits in its pockets (`pack.rs` in the core: its potions go
/// on its belt, and what's worn or in hand takes no room), and nothing a container's loot gives is
/// too big for its grid, nor more than its grid holds at the most it gives.
pub(crate) fn check_room(dir: &Path, rules_file: &Path, defs: &Defs) -> Result<(), DataError> {
    let classes_file = dir.join("classes.toml");
    let kits = std::iter::once(("the kit".to_string(), rules_file, defs.kit.as_slice())).chain(
        defs.classes.iter().filter_map(|c| {
            c.kit.as_ref().map(|k| {
                (
                    format!("class {:?}'s kit", c.id),
                    classes_file.as_path(),
                    k.pack.as_slice(),
                )
            })
        }),
    );
    for (what, file, pack) in kits {
        let carried: Vec<(u16, u32)> = pack
            .iter()
            .filter(|i| defs.potion(i.def).is_none())
            .map(|i| (i.def, u32::from(i.count)))
            .collect();
        if !lays_out(defs, defs.pockets, &carried) {
            let (w, h) = defs.pockets;
            return Err(fail(
                file,
                format!(
                    "{what} doesn't fit in the pockets, {w} by {h} cells (rules.toml's [character] \
                     pockets; an item's size)"
                ),
            ));
        }
    }
    let fixtures_file = dir.join("fixtures.toml");
    for (fixture, table) in defs.containers.iter().enumerate() {
        let Some(t) = table.and_then(|t| defs.loot.get(usize::from(t))) else {
            continue;
        };
        let grid = defs.container_grid(fixture as u16);
        let name = &defs.fixtures[fixture];
        if let Some(e) = t.entries.iter().find(|e| {
            let (w, h) = defs.size(e.item);
            w > grid.0 || h > grid.1
        }) {
            let item = &defs.items[usize::from(e.item)].id;
            return Err(fail(
                &fixtures_file,
                format!(
                    "fixture {name:?}: its grid, {} by {} cells, is too small for {item:?} (loot \
                     {:?})",
                    grid.0, grid.1, t.id
                ),
            ));
        }
        // The most it gives: its last roll, each the biggest of its entries, as many as it gives.
        let most = t
            .entries
            .iter()
            .max_by_key(|e| {
                let (w, h) = defs.size(e.item);
                let stack = defs.item(e.item).map_or(1, |d| u32::from(d.stack.max(1)));
                u32::from(w) * u32::from(h) * u32::from(e.count.1).div_ceil(stack)
            })
            .map(|e| (e.item, u32::from(e.count.1)));
        let rolled: Vec<(u16, u32)> = most
            .into_iter()
            .flat_map(|m| std::iter::repeat_n(m, t.rolls.1 as usize))
            .collect();
        if !lays_out(defs, grid, &rolled) {
            return Err(fail(
                &fixtures_file,
                format!(
                    "fixture {name:?}: its grid, {} by {} cells, can't hold the most its loot \
                     ({:?}) gives",
                    grid.0, grid.1, t.id
                ),
            ));
        }
    }
    Ok(())
}

/// Whether so many of each item (by number) lay out in a grid, a stack at a time, each where it
/// first fits (`pack.rs` in the core).
fn lays_out(defs: &Defs, grid: (u8, u8), what: &[(u16, u32)]) -> bool {
    let mut cells = dusk_core::Cells::new(grid);
    what.iter().all(|&(def, n)| {
        let size = defs.size(def);
        let stack = defs.item(def).map_or(1, |d| u32::from(d.stack.max(1)));
        (0..n.div_ceil(stack)).all(|_| match cells.first(size) {
            Some(at) => {
                cells.take(at, size);
                true
            }
            None => false,
        })
    })
}
