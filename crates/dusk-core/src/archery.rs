//! Bows and arrows: the first weapon that strikes from afar.
//!
//! - **A bow** is taken in hand as a weapon is, and shooting wants the other arm free too: no
//!   light held up, no shield.
//! - **A shot** (`Intent::Shoot`) draws (its wind-up, the tell), then looses an arrow from the
//!   pack along the straight line toward a tile within the bow's range. The first one on the
//!   line takes it: it lands by the bow's chance, less the farther it flies (half at the bow's
//!   range), more with Archery, and always on one unawares. Whatever stops sight stops it: a
//!   wall, a shut door, a boarded window.
//! - **A hit** does the bow's harm, taken as a spear's thrust is (bone turns it), three times on
//!   one unawares (`stealth.rs`). The arrow may break; if not, it lies where it fell, to be picked
//!   up again. A loose is quiet: the bow's noise, at the shooter.
//! - **Archery,** the tenth skill, learns from shots that land, and makes a bow's shots surer and
//!   harder as a weapon skill does a blow's.
//! - **Made well or badly, and magic** (`magic.rs`, `Defs::made_bow`): a bow's quality changes its
//!   shots' harm; its properties make them harder, quicker, surer and farther, break fewer arrows,
//!   and add fire's harm to an arrow (`World::elemental`, as to a blow). Shots that land teach you
//!   what an unknown bow is, as blows do a weapon.
//! - **A unique bow** (`data/uniques.toml`) gives its arrows what a unique weapon gives its blows
//!   (`Gifts`): what they put down burns, they knock down, they drink. One that pierces sends an
//!   arrow that puts one down on along its line, as far as the bow reaches, into the next.

use crate::actor::{ActionKind, ActorId};
use crate::barricade::spend;
use crate::geom::{Dir8, TilePos};
use crate::hash::{Purpose, below, roll};
use crate::hit::{Element, Hit};
use crate::items::{Item, ItemKind};
use crate::magic::Gifts;
use crate::senses::walk_line;
use crate::skills::{On, Skill};
use crate::world::{Event, Sound, Swing, World};

/// A bow: its draw and loose (a swing: wind-up, recovery, breath, chance, harm, noise), how far
/// it shoots (tiles), the item it shoots, and the chance an arrow breaks on a hit (out of 10,000).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ranged {
    pub swing: Swing,
    pub range: i32,
    pub ammo: u16,
    pub breaks: u32,
}

/// Why you can't shoot there now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoShot {
    /// No bow in hand.
    NoBow,
    /// None of its arrows in your pack.
    NoArrows,
    /// A light held up, or a shield on your arm: it takes both hands.
    HandsFull,
    /// Past the bow's range, or your own tile.
    TooFar,
}

impl World {
    /// The bow in `id`'s hand, as it was made, as its magic changes it, and as Archery makes it.
    fn bow(&self, id: ActorId) -> Option<Ranged> {
        let held = self.actors.get(id)?.hands?;
        let ItemKind::Bow(r) = self.defs.item(held.def)?.kind else {
            return None;
        };
        let mut r = self.defs.made_bow(&held, r, false);
        let level = self.skill_level(id, Skill::Archery);
        r.swing = self.rules.skills.swing(r.swing, level);
        Some(r)
    }

    /// Whether `id` can shoot at `at` now.
    pub fn can_shoot(&self, id: ActorId, at: TilePos) -> Result<(), NoShot> {
        let a = self
            .actors
            .get(id)
            .filter(|a| !a.dead)
            .ok_or(NoShot::NoBow)?;
        let r = self.bow(id).ok_or(NoShot::NoBow)?;
        if a.light.is_some() || a.shield.is_some() {
            return Err(NoShot::HandsFull);
        }
        if !a.items.iter().any(|i| i.def == r.ammo) {
            return Err(NoShot::NoArrows);
        }
        if at.z != a.pos.z || at == a.pos || a.pos.steps_to(at) > r.range {
            return Err(NoShot::TooFar);
        }
        Ok(())
    }

    /// The shot's start: the draw, its way, its breath.
    pub(crate) fn shoot_action(
        &self,
        id: ActorId,
        at: TilePos,
    ) -> Option<(ActionKind, Dir8, u32, u32, i32)> {
        self.can_shoot(id, at).ok()?;
        let r = self.bow(id)?;
        let pos = self.actors.get(id)?.pos;
        let dir = Dir8::nearest(at.x - pos.x, at.y - pos.y)?;
        let s = r.swing;
        Some((
            ActionKind::Shoot { at },
            dir,
            s.wind_up,
            s.recovery,
            s.endurance,
        ))
    }

    /// The loose: an arrow from the pack flies the line toward `at`, and the first one on it
    /// takes the shot.
    pub(crate) fn loose(&mut self, id: ActorId, at: TilePos) {
        if self.can_shoot(id, at).is_err() {
            return;
        }
        let (Some(r), Some(from)) = (self.bow(id), self.actors.get(id).map(|a| a.pos)) else {
            return;
        };
        // What the bow gives an arrow past its shot (`magic.rs`): fire's harm, holy harm.
        let gifts = self.gifts(id);
        if let Some(a) = self.actors.get_mut(id) {
            spend(&mut a.items, r.ammo, 1);
        }
        self.emit(Sound {
            at: from,
            loudness: r.swing.noise,
            by: Some(id),
        });
        self.fly_arrow(id, from, from, at, r, gifts);
    }

    /// An arrow shot from `from`, flying from `start` toward `at`: tile to tile until something
    /// stops it or it gets there, and the first one on the line takes it. One it puts down, a bow
    /// that pierces (a unique's, `Gifts::cleave`) sends it on along its line, as far as the bow
    /// reaches, once a shot.
    fn fly_arrow(
        &mut self,
        id: ActorId,
        from: TilePos,
        start: TilePos,
        at: TilePos,
        r: Ranged,
        gifts: Gifts,
    ) {
        let (mut last, mut struck) = (start, None);
        walk_line(start, at, |p, dir| {
            let next = p.step(dir);
            let clear = match dir.split() {
                None => !self.grid.edge(p, dir).blocks_sight(),
                Some((a, b)) => {
                    let side = |x: Dir8, y: Dir8| {
                        !self.grid.edge(p, x).blocks_sight()
                            && !self.grid.tile(p.step(x)).blocks_sight()
                            && !self.grid.edge(p.step(x), y).blocks_sight()
                    };
                    side(a, b) || side(b, a)
                }
            };
            if !clear || self.grid.tile(next).blocks_sight() {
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
        self.events.push(Event::Shot {
            who: id,
            from: start,
            to: last,
        });
        let (tick, who) = (self.tick, id.index() as u64);
        let arrow = Item::new(r.ammo, 1);
        let Some(target) = struck else {
            self.events.push(Event::Missed { who: id, at: last });
            self.put(last, arrow);
            return;
        };
        // Surer near: half its chance at the bow's range.
        let far = i64::from(from.steps_to(last));
        let reach = i64::from(r.range.max(1)) * 2;
        let chance = (i64::from(r.swing.hit) * (reach - far) / reach) as u32;
        // Shivering, the bow shakes too (`cold.rs`).
        let chance = self.numbed(id, chance);
        let unaware = self.unawares(id, target);
        // One unaware, or frozen still (`status.rs`), is always hit.
        let sure = unaware || self.is_frozen(target);
        if !sure && below(roll(self.seed, tick, who, Purpose::Hit), 10_000) >= chance {
            self.events.push(Event::Missed { who: id, at: last });
            self.put(last, arrow);
            return;
        }
        let (lo, hi) = r.swing.damage;
        let span = (hi - lo).max(0) as u32 + 1;
        let rolled = lo + below(roll(self.seed, tick, who, Purpose::Damage), span) as i32;
        // An arrow pierces as a spear's thrust does: bone turns it.
        let resist = self.resistance(target, Some(Skill::Spear));
        let sneak = if unaware { self.sneak_harm(id) } else { 1000 };
        // And mail turns it, now and then, as it would a spear's point (`armour.rs`).
        let turned = if unaware {
            None
        } else {
            self.turns_weapon(target, id, Some(Skill::Spear))
        };
        let rolled = if turned.is_some() {
            self.bruise(rolled)
        } else {
            rolled
        };
        let physical =
            (i64::from(rolled) * i64::from(resist) / 1000 * i64::from(sneak) / 1000) as i32;
        // And the bow's fire and holy harm on top, whatever bone or mail made of the arrow: the
        // hit lands (`hit.rs`).
        let (fire, holy) = self.elemental(id, target, gifts);
        let hit = Hit::physical(physical)
            .with(Element::Fire, fire)
            .with(Element::Holy, holy);
        let dealt = self.deal(Some(id), target, hit);
        let (damage, fire, holy) = (
            dealt.total(),
            dealt.element(Element::Fire),
            dealt.element(Element::Holy),
        );
        if let Some((piece, part)) = turned {
            self.turned(target, id, piece, part);
        }
        self.interrupt(target);
        self.startle_by(target, id);
        self.unturn(target, id);
        self.events.push(Event::Struck {
            who: id,
            target,
            damage,
            wound: None,
        });
        if fire + holy > 0 {
            self.events.push(Event::Seared {
                who: id,
                target,
                fire,
                holy,
            });
        }
        if unaware {
            self.events.push(Event::SneakAttack { who: id, target });
        }
        self.gifted_blow(id, target, damage, gifts);
        self.train(id, Skill::Archery, self.rules.skills.hit, On::Foe(target));
        // A shot that lands teaches you an unknown bow, as a blow does a weapon.
        self.learn_by_use(id);
        // A bow made to knocks down what its arrows hit, now and then (`magic.rs`).
        if gifts.fell > 0 {
            self.fell(id, target, gifts.fell);
        }
        let whole = below(roll(self.seed, tick, who, Purpose::Arrow), 10_000) >= r.breaks;
        let put_down = self.actors.get(target).is_some_and(|t| t.body.health <= 0);
        if put_down {
            // With Last Rites, what an arrow puts down stays down too (`hit.rs`, `faith.rs`).
            self.put_down(Some(id), target);
            self.gifted_kill(id, target, gifts);
        }
        // A bow that pierces: the arrow goes on past the one it put down, and lands (or breaks)
        // where that flight ends.
        if put_down
            && gifts.cleave
            && !self.cleaving
            && let Some(on) = beyond(from, at, last, r.range)
        {
            self.cleaving = true;
            self.fly_arrow(id, from, last, on, r, gifts);
            self.cleaving = false;
            return;
        }
        if whole {
            self.put(last, arrow);
        }
    }
}

/// Where an arrow shot from `from` toward `at`, stopped at `last`, flies on to: along the same
/// line, as far as `range` reaches from `from`. None once it's flown that far.
fn beyond(from: TilePos, at: TilePos, last: TilePos, range: i32) -> Option<TilePos> {
    let (dx, dy) = (at.x - from.x, at.y - from.y);
    let d = dx.abs().max(dy.abs());
    let left = range - from.steps_to(last);
    if d == 0 || left <= 0 {
        return None;
    }
    Some(TilePos::new(
        last.x + dx * left / d,
        last.y + dy * left / d,
        last.z,
    ))
}
