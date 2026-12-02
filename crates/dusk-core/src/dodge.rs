//! The dodge roll (Path of Exile 2's, the blend's first verb: `CONCEPT.md`, "The blend").
//!
//! - **A roll** (`Intent::Dodge`) carries a character two tiles along its way in a third of a
//!   second (rules.toml's `[dodge]`), a timed action of its own: facing its way, paying its
//!   stamina at its start (`Stat::DodgeCost`, then what stamina costs you), a footstep each tile
//!   as running's are.
//! - **No invulnerability:** a blow lands on the tile it was aimed at, so a roll out of a tell's
//!   reach is the dodge (`CONCEPT.md`: a tell must leave time for each answer, and this is the
//!   quickest), and a roll along a wall into a corner isn't.
//! - **It cuts a recovery short:** asked for while a swing, a shove or a spell is recovering, the
//!   recovery is dropped and the roll begins; a wind-up, the tell, it never cuts.
//! - **Not out of breath, weighed down or held:** a roll needs the legs a run does.
//! - It goes as a walk does, axis by axis: into the next tile past an edge's middle if the way's
//!   open and nobody's there, else up to a quarter of a tile short of it, where it stops.

use crate::actor::{Action, ActorId};
use crate::geom::Dir8;
use crate::stats::Stat;
use crate::world::{Event, World};

/// The roll's numbers, in the core's units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dodge {
    /// How far it carries you, in thousandths of a tile.
    pub distance: u32,
    /// Ticks it takes.
    pub ticks: u32,
    /// Stamina it costs (out of `body::FULL`), before what stamina costs you.
    pub endurance: i32,
}

impl Default for Dodge {
    fn default() -> Dodge {
        Dodge {
            distance: 2000,
            ticks: 4,
            endurance: 100,
        }
    }
}

/// A quarter of a tile: how near a roll comes to what it can't pass (the walk's).
const BODY_ROOM: i64 = 250;

impl World {
    /// Whether `id` can roll now, and if so its ticks and its stamina: a character, not out of
    /// breath, weighed down or held.
    pub fn can_roll(&self, id: ActorId) -> Option<(u32, i32)> {
        let a = self.actors.get(id).filter(|a| !a.dead)?;
        if !a.kind.is_character() || a.body.exhausted || self.is_held(id) || self.weighed_down(id) {
            return None;
        }
        let d = self.rules.dodge;
        let cost = self.stat(id, &[Stat::DodgeCost], i64::from(d.endurance)) as i32;
        Some((d.ticks.max(1), cost))
    }

    /// A tick of a roll under way (`action`'s): its share of the way, the last share whatever
    /// the rounding left.
    pub(crate) fn roll_on(&mut self, id: ActorId, dir: Dir8, action: Action) {
        let total = i64::from(self.rules.dodge.distance);
        let (done, all) = (i64::from(action.elapsed), i64::from(action.length.max(1)));
        let share = total * done / all - total * (done - 1) / all;
        let (dx, dy) = dir.delta();
        // A diagonal's share along each axis: 1 / sqrt(2) of it.
        let along = if dir.is_diagonal() {
            share * 707 / 1000
        } else {
            share
        };
        self.roll_shift(id, i64::from(dx) * along, i64::from(dy) * along);
    }

    /// Moves `id` by (mx, my) thousandths of a tile as a roll does, axis by axis, with a
    /// footstep for each tile gone, as running's.
    fn roll_shift(&mut self, id: ActorId, mx: i64, my: i64) {
        let Some(a) = self.actors.get(id) else { return };
        let (from, start) = (a.pos, a.offset);
        for (east_west, m) in [(true, mx), (false, my)] {
            if m == 0 {
                continue;
            }
            let dir = match (east_west, m > 0) {
                (true, true) => Dir8::E,
                (true, false) => Dir8::W,
                (false, true) => Dir8::S,
                (false, false) => Dir8::N,
            };
            let Some(a) = self.actors.get(id) else { return };
            let pos = a.pos;
            let now = i64::from(if east_west { a.offset.0 } else { a.offset.1 });
            let mut next = now + m;
            let toward = if m > 0 {
                next > BODY_ROOM
            } else {
                next < -BODY_ROOM
            };
            if toward && !self.passable(id, pos, dir, None) {
                next = if m > 0 {
                    next.min(BODY_ROOM.max(now))
                } else {
                    next.max((-BODY_ROOM).min(now))
                };
            }
            if !(-500..500).contains(&next) {
                let to = pos.step(dir);
                if self.occupied.get(&pos) == Some(&id) {
                    self.occupied.remove(&pos);
                }
                self.occupied.insert(to, id);
                next -= if m > 0 { 1000 } else { -1000 };
                if let Some(a) = self.actors.get_mut(id) {
                    a.pos = to;
                }
            }
            if let Some(a) = self.actors.get_mut(id) {
                if east_west {
                    a.offset.0 = next as i32;
                } else {
                    a.offset.1 = next as i32;
                }
            }
        }
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let dx = i64::from(a.pos.x - from.x) * 1000 + i64::from(a.offset.0 - start.0);
        let dy = i64::from(a.pos.y - from.y) * 1000 + i64::from(a.offset.1 - start.1);
        a.carry += (dx * dx + dy * dy).isqrt() as u32;
        let mut steps = 0;
        while a.carry >= 1000 {
            a.carry -= 1000;
            steps += 1;
        }
        let at = a.pos;
        let wading = self.grid.tile(at).ground == crate::grid::Ground::Shallows;
        for _ in 0..steps {
            self.footstep(id, at, true, wading);
        }
    }

    /// The roll begun: told, for the client's dust and pose.
    pub(crate) fn rolled(&mut self, id: ActorId, dir: Dir8) {
        self.events.push(Event::Rolled { who: id, dir });
    }
}
