//! Statuses (`ARCHITECTURE.md`, the 2026-12-02 review: the blend's third foundation): what works
//! on one a while, Path of Exile 2's elemental ailments first (`BACKLOG.md`'s twelfth).
//!
//! - **A status** (`Actor::statuses`, saved) is a kind (`Ailment`), how strong it is, the ticks it
//!   has left, and who brought it on.
//! - **The elements bring them on as they land** (`World::afflict`, after `deal`), each by how
//!   much of the health of the one it lands on (its most) the element's harm that got through was:
//!   Path of Exile 2's ailment threshold, here its life. rules.toml's `[ailments]`:
//!   - **fire ignites,** by chance: burning, it takes `burn` per mille of that fire again over the
//!     burn's time, a share a tick. Only the strongest burn burns. A death by it is the kill of
//!     whoever lit it, and the body burns on as a pyre does, so it won't get up;
//!   - **cold chills,** every cold hit: its pace, its swings and its words slower, the more the
//!     more of its health the cold was, up to `chill_most`, for a moment. **And freezes:** the
//!     cold builds up as frost, and frost that reaches its health freezes it still a while (no
//!     step, no blow, and nothing it was doing goes on; a blow on it always lands). Put down
//!     frozen, it shatters, and never gets up. Frost with no more cold fades, and none builds
//!     while it's frozen;
//!   - **lightning shocks,** by chance: every hit on it does more (`Stat::DamageTaken`).
//! - **What a status does to numbers is modifiers** (`stats.rs`): a chill is less movement,
//!   attack and cast speed; a shock is increased damage taken. So whatever asks the stats feels
//!   them, the dead's pace and swings too (`rare.rs`'s `pace`, `items.rs`'s `swing_of`).
//! - Harm over time (a burn, bleeding) brings on nothing.
//! - Potions' doses (`potion.rs`) and the stagger (`grab.rs`) aren't statuses yet: they work as
//!   they did, and move here when something needs them here.

use crate::actor::ActorId;
use crate::hash::{Purpose, below, roll};
use crate::hit::{Element, Hit};
use crate::stats::{ModKind, Modifier, Stat};
use crate::world::{Event, World};

/// What works on one a while: the elements' ailments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "save", derive(serde::Serialize, serde::Deserialize))]
pub enum Ailment {
    /// Fire's: harm a share a tick.
    Burning,
    /// Cold's: slower.
    Chilled,
    /// Cold built up toward a freeze.
    Frost,
    /// Frozen still.
    Frozen,
    /// Lightning's: more harm taken.
    Shocked,
}

impl Ailment {
    pub const ALL: [Ailment; 5] = [
        Ailment::Burning,
        Ailment::Chilled,
        Ailment::Frost,
        Ailment::Frozen,
        Ailment::Shocked,
    ];

    /// Its bit in a mask of them (the client's, `DuskWorld.actor_ailments`).
    pub fn bit(self) -> i32 {
        1 << (self as i32)
    }
}

/// A status on one (`Actor::statuses`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "save", derive(serde::Serialize, serde::Deserialize))]
pub struct Status {
    pub kind: Ailment,
    /// How strong: burning, the harm it does in all (out of `body::FULL`); chilled, per mille
    /// slower; frost, how much has built up (as health is); shocked, per mille more harm taken;
    /// frozen, nothing.
    pub magnitude: i32,
    /// Ticks it has left, and had in all.
    pub left: u32,
    pub lasts: u32,
    /// Who brought it on: a death by a burn is that one's kill.
    pub by: Option<ActorId>,
}

impl Status {
    /// A burn's harm on its next tick: its share of all of it, so that all of it is done by its
    /// last tick, whatever the rounding (as a potion's dose gives back).
    fn share(&self) -> i32 {
        let (lasts, amount) = (i64::from(self.lasts.max(1)), i64::from(self.magnitude));
        let gone = i64::from(self.lasts.saturating_sub(self.left));
        (amount * (gone + 1) / lasts - amount * gone / lasts) as i32
    }

    /// A burn's harm still to do.
    fn harm_left(&self) -> i32 {
        let (lasts, amount) = (i64::from(self.lasts.max(1)), i64::from(self.magnitude));
        let gone = i64::from(self.lasts.saturating_sub(self.left));
        (amount - amount * gone / lasts) as i32
    }

    /// What it does to numbers (`stats.rs`), onto `out`.
    pub fn modifiers(&self, out: &mut Vec<Modifier>) {
        match self.kind {
            Ailment::Chilled => {
                for stat in [Stat::MoveSpeed, Stat::AttackSpeed, Stat::CastSpeed] {
                    out.push(Modifier {
                        stat,
                        kind: ModKind::More,
                        value: -self.magnitude,
                    });
                }
            }
            Ailment::Shocked => out.push(Modifier {
                stat: Stat::DamageTaken,
                kind: ModKind::Increased,
                value: self.magnitude,
            }),
            Ailment::Burning | Ailment::Frost | Ailment::Frozen => {}
        }
    }
}

/// The ailments' rules (rules.toml's `[ailments]`), each by a hit's harm of its element against
/// the health (most) of the one it lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AilmentRules {
    /// Out of 10,000: the chance a hit whose fire was all its health ignites it (less, the less).
    pub ignite: u32,
    /// Per mille of the hit's fire a burn does in all, over its ticks.
    pub burn: u32,
    pub burn_ticks: u32,
    /// Per mille slower for a hit whose cold was all its health (less, the less), at most
    /// `chill_most`, for its ticks.
    pub chill: u32,
    pub chill_most: u32,
    pub chill_ticks: u32,
    /// Per mille of the cold that builds up as frost; ticks frost lasts with no more cold; ticks
    /// it's frozen once the frost reaches its health.
    pub frost: u32,
    pub frost_ticks: u32,
    pub freeze_ticks: u32,
    /// Out of 10,000: the chance a hit whose lightning was all its health shocks it (less, the
    /// less); per mille more harm a shock makes it take, for its ticks.
    pub shock: u32,
    pub shocked: u32,
    pub shock_ticks: u32,
}

impl Default for AilmentRules {
    /// Path of Exile 2's, near enough: a burn is four fifths of the fire again over four seconds;
    /// a chill up to half slower for two; a freeze two seconds; a shock a fifth more harm for four.
    fn default() -> AilmentRules {
        AilmentRules {
            ignite: 10_000,
            burn: 800,
            burn_ticks: 40,
            chill: 1000,
            chill_most: 500,
            chill_ticks: 20,
            frost: 2000,
            frost_ticks: 30,
            freeze_ticks: 20,
            shock: 10_000,
            shocked: 200,
            shock_ticks: 40,
        }
    }
}

impl World {
    /// The statuses on `id` now.
    pub fn statuses(&self, id: ActorId) -> &[Status] {
        self.actors.get(id).map_or(&[], |a| &a.statuses)
    }

    /// Whether `id` has `ailment` now.
    pub fn ailing(&self, id: ActorId, ailment: Ailment) -> bool {
        self.statuses(id).iter().any(|s| s.kind == ailment)
    }

    /// Whether `id` is frozen still.
    pub fn is_frozen(&self, id: ActorId) -> bool {
        self.ailing(id, Ailment::Frozen)
    }

    /// The ailments on `id`, as a mask of their bits (`Ailment::bit`).
    pub fn ailments(&self, id: ActorId) -> i32 {
        self.statuses(id).iter().fold(0, |m, s| m | s.kind.bit())
    }

    /// What `dealt` (a hit, as it got through) brings on `target`, from `by`: a burn, a chill, a
    /// freeze, a shock.
    pub(crate) fn afflict(&mut self, by: Option<ActorId>, target: ActorId, dealt: Hit) {
        if dealt.over_time || self.actors.get(target).is_none_or(|t| t.dead) {
            return;
        }
        let r = self.rules.ailments;
        let most = i64::from(self.max_health(target).max(1));
        let of = |n: i32, per: u32| i64::from(n) * i64::from(per) / most;
        let (seed, tick, who) = (self.seed, self.tick, target.index() as u64);
        let chance = |why: Purpose| below(roll(seed, tick, who, why), 10_000);
        let fire = dealt.element(Element::Fire);
        if fire > 0 && i64::from(chance(Purpose::Ignite)) < of(fire, r.ignite) {
            let burn = (i64::from(fire) * i64::from(r.burn) / 1000) as i32;
            self.inflict(target, Ailment::Burning, burn, r.burn_ticks, by);
        }
        let cold = dealt.element(Element::Cold);
        if cold > 0 {
            let slow = of(cold, r.chill).min(i64::from(r.chill_most)) as i32;
            if slow >= 10 {
                self.inflict(target, Ailment::Chilled, slow, r.chill_ticks, by);
            }
            if !self.is_frozen(target) {
                let frost = (i64::from(cold) * i64::from(r.frost) / 1000) as i32;
                let built = self
                    .statuses(target)
                    .iter()
                    .find(|s| s.kind == Ailment::Frost)
                    .map_or(0, |s| s.magnitude);
                if i64::from(built + frost) >= most {
                    self.freeze(target, by);
                } else if let Some(a) = self.actors.get_mut(target) {
                    a.statuses.retain(|s| s.kind != Ailment::Frost);
                    a.statuses.push(Status {
                        kind: Ailment::Frost,
                        magnitude: built + frost,
                        left: r.frost_ticks,
                        lasts: r.frost_ticks,
                        by,
                    });
                }
            }
        }
        let lightning = dealt.element(Element::Lightning);
        if lightning > 0 && i64::from(chance(Purpose::Shock)) < of(lightning, r.shock) {
            self.inflict(
                target,
                Ailment::Shocked,
                r.shocked as i32,
                r.shock_ticks,
                by,
            );
        }
    }

    /// `ailment` on `target`, as strong as `magnitude`, for `ticks`: the stronger of it and one
    /// already on it (a burn, the more harm still to do), the longer. Begun, a burn and a shock
    /// are news.
    fn inflict(
        &mut self,
        target: ActorId,
        kind: Ailment,
        magnitude: i32,
        ticks: u32,
        by: Option<ActorId>,
    ) {
        let Some(a) = self.actors.get_mut(target).filter(|a| !a.dead) else {
            return;
        };
        let new = Status {
            kind,
            magnitude,
            left: ticks,
            lasts: ticks,
            by,
        };
        match a.statuses.iter_mut().find(|s| s.kind == kind) {
            Some(s) if kind == Ailment::Burning => {
                if magnitude >= s.harm_left() {
                    *s = new;
                }
            }
            Some(s) => {
                s.magnitude = s.magnitude.max(magnitude);
                s.left = s.left.max(ticks);
                s.lasts = s.lasts.max(s.left);
                s.by = by.or(s.by);
            }
            None => {
                a.statuses.push(new);
                if matches!(kind, Ailment::Burning | Ailment::Shocked) {
                    self.events.push(Event::Afflicted {
                        who: target,
                        by,
                        ailment: kind,
                    });
                }
            }
        }
    }

    /// The frost on `target` reached its health: it's frozen still, and whatever it was doing
    /// stops.
    fn freeze(&mut self, target: ActorId, by: Option<ActorId>) {
        let ticks = self.rules.ailments.freeze_ticks;
        let Some(a) = self.actors.get_mut(target).filter(|a| !a.dead) else {
            return;
        };
        a.statuses.retain(|s| s.kind != Ailment::Frost);
        a.statuses.push(Status {
            kind: Ailment::Frozen,
            magnitude: 0,
            left: ticks,
            lasts: ticks,
            by,
        });
        a.action = None;
        self.events.push(Event::Afflicted {
            who: target,
            by,
            ailment: Ailment::Frozen,
        });
    }

    /// One put down frozen shatters (`hit.rs`'s `put_down`): its body never gets up.
    pub(crate) fn shatter(&mut self, body: ActorId) {
        if let Some(b) = self.actors.get_mut(body) {
            if matches!(b.remains, crate::actor::Remains::GetsUp { .. }) {
                b.remains = crate::actor::Remains::Lying;
            }
            self.events.push(Event::Shattered { who: body });
        }
    }

    /// Each tick: the statuses on the living where the world is awake (`ids`) work and run
    /// out. A burn does its share, and one it puts down is its lighter's kill, the body burning
    /// on.
    pub(crate) fn work_statuses(&mut self, ids: &[ActorId]) {
        for &id in ids {
            let Some(a) = self.actors.get_mut(id) else {
                continue;
            };
            if a.dead || a.statuses.is_empty() {
                continue;
            }
            let (mut burn, mut by) = (0, None);
            for s in &mut a.statuses {
                if s.kind == Ailment::Burning {
                    burn += s.share();
                    by = s.by;
                }
                s.left = s.left.saturating_sub(1);
            }
            a.statuses.retain(|s| s.left > 0);
            if burn > 0 {
                self.deal(by, id, Hit::of(Element::Fire, burn).over_time());
                if self.actors.get(id).is_some_and(|a| a.body.health <= 0) {
                    self.put_down(by, id);
                    if self.burnable(id) {
                        self.set_alight(id);
                    }
                }
            }
        }
    }
}
