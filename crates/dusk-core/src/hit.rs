//! One hit (`ARCHITECTURE.md`, the 2026-12-02 review: the blend's second foundation).
//!
//! - **A hit carries its harm by kind** (`Hit`): physical (as the striker's own rules already
//!   made it: bone's turning of a blade, armour's, the light's, a sneak's) and each `Element`'s
//!   (Path of Exile 2's fire, cold and lightning, and the Hushlands' holy).
//! - **`World::deal` is where any harm lands,** whatever brought it: a blow (`combat.rs`), an
//!   arrow (`archery.rs`), a spell (`spell.rs`), thorns (`magic.rs`), bleeding (`edge.rs` and a
//!   character's own, `combat.rs`). Each element's harm is what the one it lands on takes of it
//!   (its kind's `Creature::elements`: the dead's resistances by kind; holy harm is the dead's
//!   only), then what the stats make of all of it (`Stat::DamageTaken`), then iron skin (a
//!   potion's); the health goes, and the elements bring on their ailments (`status.rs`). Harm
//!   over time (bleeding, a burn) is worked out from harm that already got through: neither what
//!   it takes of an element nor iron skin lessens it again, and it brings on nothing. What it did
//!   comes back, for the events each caller tells.
//! - **`World::put_down` is how any of it kills:** the body dies (put down frozen, it shatters
//!   and never gets up: `status.rs`), and if a character brought it down it's that one's kill,
//!   laid to rest by its Last Rites or a Hallowed weapon (`faith.rs`) and filling its flasks
//!   (`potion.rs`), whatever did it: a blow, an arrow, a spell, thorns or a burn.

use crate::actor::ActorId;
use crate::stats::Stat;
use crate::world::World;

/// A kind of harm past the physical: Path of Exile 2's elements, and the Hushlands' holy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "save", derive(serde::Serialize, serde::Deserialize))]
pub enum Element {
    Fire,
    Cold,
    Lightning,
    Holy,
}

impl Element {
    pub const ALL: [Element; 4] = [
        Element::Fire,
        Element::Cold,
        Element::Lightning,
        Element::Holy,
    ];

    /// Its name in the data (a creature's `resist`, a spell's `element`).
    pub fn id(self) -> &'static str {
        match self {
            Element::Fire => "fire",
            Element::Cold => "cold",
            Element::Lightning => "lightning",
            Element::Holy => "holy",
        }
    }

    /// The element its data name names.
    pub fn from_id(id: &str) -> Option<Element> {
        Element::ALL.into_iter().find(|e| e.id() == id)
    }
}

/// One hit's harm by kind, in tenths of a point (out of `body::FULL`, as health is).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    /// Its physical harm.
    pub physical: i32,
    /// Each element's harm, by `Element::ALL`.
    pub elements: [i32; 4],
    /// Harm over time (bleeding, burning), not a hit: iron skin doesn't lessen it, and it brings
    /// on nothing more.
    pub over_time: bool,
}

impl Hit {
    /// Physical harm, and nothing else.
    pub fn physical(n: i32) -> Hit {
        Hit {
            physical: n,
            ..Hit::default()
        }
    }

    /// One element's harm, and nothing else.
    pub fn of(element: Element, n: i32) -> Hit {
        Hit::default().with(element, n)
    }

    /// With `n` more of `element`'s harm.
    pub fn with(mut self, element: Element, n: i32) -> Hit {
        self.elements[element as usize] += n;
        self
    }

    /// As harm over time.
    pub fn over_time(self) -> Hit {
        Hit {
            over_time: true,
            ..self
        }
    }

    /// One element's harm.
    pub fn element(&self, element: Element) -> i32 {
        self.elements[element as usize]
    }

    /// All of it.
    pub fn total(&self) -> i32 {
        self.physical + self.elements.iter().sum::<i32>()
    }
}

impl World {
    /// What `target` takes of `element`'s harm, per mille: its kind's (`Creature::elements`),
    /// all of it for the living. Holy harm is the dead's only: the wild take none.
    pub fn takes(&self, target: ActorId, element: Element) -> u32 {
        if element == Element::Holy && self.is_wild(target) {
            return 0;
        }
        self.stats(target)
            .map_or(1000, |c| c.elements[element as usize])
    }

    /// `hit` from `by` lands on `target`: each element as much as it takes of it, then all of it
    /// as the stats make what it takes (`Stat::DamageTaken`: a shock's more), then less of a hit
    /// for iron skin; its health goes, and if it's still standing, the elements bring on their
    /// ailments (`World::afflict`). Harm over time is only `DamageTaken`'s. What got through, by
    /// kind; nothing on the dead. (The rules' own way in, and tools' and tests': it tells nothing
    /// and kills nobody, as each caller does that.)
    pub fn deal(&mut self, by: Option<ActorId>, target: ActorId, hit: Hit) -> Hit {
        if self.actors.get(target).is_none_or(|t| t.dead) {
            return Hit::default();
        }
        let mut dealt = hit;
        if !hit.over_time {
            for e in Element::ALL {
                let n = &mut dealt.elements[e as usize];
                if *n != 0 {
                    *n = (i64::from(*n) * i64::from(self.takes(target, e)) / 1000) as i32;
                }
            }
        }
        let taken = self.stat(target, &[Stat::DamageTaken], 1000);
        let kept = if hit.over_time {
            1000
        } else {
            i64::from(self.iron_kept(target))
        };
        if taken != 1000 || kept != 1000 {
            let scale = |n: &mut i32| *n = (i64::from(*n) * taken / 1000 * kept / 1000) as i32;
            scale(&mut dealt.physical);
            dealt.elements.iter_mut().for_each(scale);
        }
        let total = dealt.total();
        let standing = match self.actors.get_mut(target) {
            Some(t) => {
                t.body.health -= total;
                t.body.health > 0
            }
            None => false,
        };
        if standing {
            self.afflict(by, target, dealt);
        }
        dealt
    }

    /// `target`'s health is gone: it dies, and if a character (`by`) brought it down, it's that
    /// one's kill: laid to rest by its Last Rites or a Hallowed weapon (`faith.rs`), and filling
    /// its flasks (`potion.rs`).
    pub(crate) fn put_down(&mut self, by: Option<ActorId>, target: ActorId) {
        let frozen = self.is_frozen(target);
        self.kill(target);
        if frozen {
            self.shatter(target);
        }
        let Some(by) = by.filter(|&b| self.actors.get(b).is_some_and(|a| a.kind.is_character()))
        else {
            return;
        };
        self.put_to_rest(by, target);
        self.charge_flasks(by, target);
    }
}
