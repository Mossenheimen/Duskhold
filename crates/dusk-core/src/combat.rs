//! Timed actions, and the fight: one rule for all of them (`ARCHITECTURE.md`).
//!
//! An action starts only between steps, faces its way, pays its endurance, then winds up (the
//! tell everyone can see), takes effect on its strike tick, and recovers. Nobody moves while
//! acting, and a blow taken during the wind-up breaks it off. Exhausted, every wind-up and
//! recovery is half as long again, and the character's blows do half the harm.
//!
//! The verbs: a swing, a heavy swing (`Heavy`: your weight behind it, a long tell, and it may
//! knock down), a shove, a blow on one that's down (it always lands, double), a struggle.

use crate::actor::{Action, ActionKind, ActorId, ActorKind, Intent};
use crate::body::{Part, Wound, WoundKind};
use crate::geom::{Dir8, TilePos};
use crate::grid::{Edge, edge_owner};
use crate::hash::{Purpose, below, roll};
use crate::hit::{Element, Hit};
use crate::skills::Skill;
use crate::world::{Event, Sound, World};

/// Ticks to catch your second wind.
const SECOND_WIND_TICKS: u32 = 15;

/// A heavy swing (rules.toml's [heavy]), by a swing's own numbers, per mille: its wind-up (the
/// tell, and a blow breaks it off) and recovery, the breath it costs, and its harm; out of
/// 10,000, its chance to knock down what it hits; and how many blows' wear it puts on the weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heavy {
    pub wind_up: u32,
    pub recovery: u32,
    pub endurance: u32,
    pub harm: u32,
    pub knock_down: u32,
    pub wear: u8,
}

impl Default for Heavy {
    fn default() -> Heavy {
        Heavy {
            wind_up: 2000,
            recovery: 1500,
            endurance: 2000,
            harm: 1750,
            knock_down: 5000,
            wear: 2,
        }
    }
}

/// Why the door or window beside you won't open or shut (`World::can_use_door`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoDoor {
    /// No door or window on a side of your tile.
    Nothing,
    /// Boards across it: it stays as it is until they're pried off.
    Boarded,
    /// A broken window: open for good.
    Broken,
}

impl World {
    /// An actor's turn at its timed action, this tick: start one if its intent asks and it's
    /// between steps, carry on with the one under way, or lie there if it's down. True while
    /// it's busy, so it takes no step this tick.
    pub(crate) fn act(&mut self, id: ActorId) -> bool {
        let tick = self.tick;
        let Some(a) = self.actors.get_mut(id) else {
            return true;
        };
        if a.prone_until > 0 {
            if tick < a.prone_until {
                return true;
            }
            a.prone_until = 0;
        }
        // Frozen still (`status.rs`): nothing it was doing goes on, and it takes no step.
        if a.statuses
            .iter()
            .any(|s| s.kind == crate::status::Ailment::Frozen)
        {
            a.action = None;
            return true;
        }
        // Asleep, nothing happens until something wakes you: any intent does.
        if a.body.asleep {
            if a.intent != Intent::Idle {
                a.intent = Intent::Idle;
                self.wake(id, crate::needs::Woke::Chose);
            }
            return true;
        }
        // A roll asked for cuts a recovery short (`dodge.rs`), never a wind-up: the tell holds.
        if matches!(a.intent, Intent::Dodge { .. })
            && a.action.is_some_and(|act| {
                !act.winding_up() && !matches!(act.kind, ActionKind::Dodge { .. })
            })
        {
            a.action = None;
        }
        if a.action.is_none() {
            if a.step.is_some() || !a.intent.is_action() {
                return false;
            }
            let (intent, character, me) = (a.intent, a.kind.is_character(), a.pos);
            // A spell cast on a spot too far or out of sight: kept, and walked toward until it can
            // be cast (`world.rs`'s `walk_toward`), as Diablo's. A character's only.
            if let (Intent::Cast { spell, at }, true) = (intent, character)
                && matches!(
                    self.can_cast(id, spell, at),
                    Err(crate::spell::NoCast::TooFar | crate::spell::NoCast::NoSight)
                )
            {
                return false;
            }
            // A take from a tile out of reach (a thing's name clicked on the ground, Diablo's):
            // kept, and walked toward (`world.rs`'s `walk_toward`) until it's within reach. A
            // character's only.
            if let (Intent::Take { at, .. }, true) = (intent, character)
                && !crate::items::within_reach(&self.grid, me, at)
            {
                return false;
            }
            // Going after one of the dead (`Intent::Pursue`, Diablo's): walked after (`world.rs`'s
            // `walk_toward`, to the tile it's on now) until it's in reach, then a swing at it; let
            // go once it's dead or gone. A character's only.
            if let (
                Intent::Pursue {
                    target, heavy, run, ..
                },
                true,
            ) = (intent, character)
            {
                let there = self.actors.get(target).filter(|t| !t.dead).map(|t| t.pos);
                let reach = self.reach(id);
                let Some(a) = self.actors.get_mut(id) else {
                    return true;
                };
                match there {
                    None => {
                        a.intent = Intent::Idle;
                        a.path.clear();
                        a.path_goal = None;
                        return false;
                    }
                    Some(at) if !crate::world::reaches_within(&self.grid, me, at, reach) => {
                        a.intent = Intent::Pursue {
                            target,
                            at,
                            heavy,
                            run,
                        };
                        return false;
                    }
                    Some(at) => {
                        let dir = Dir8::toward(at.x - me.x, at.y - me.y);
                        a.intent = if heavy {
                            Intent::HeavyAttack { dir }
                        } else {
                            Intent::Attack { dir }
                        };
                    }
                }
            }
            let Some(a) = self.actors.get_mut(id) else {
                return true;
            };
            let intent = std::mem::take(&mut a.intent);
            let Some(action) = self.begin(id, intent) else {
                return false;
            };
            if let Some(a) = self.actors.get_mut(id) {
                a.action = Some(action);
            }
        }
        let Some(a) = self.actors.get_mut(id) else {
            return true;
        };
        let Some(mut action) = a.action else {
            return false;
        };
        action.elapsed += 1;
        a.action = (action.elapsed < action.length).then_some(action);
        // A roll carries you a share of its way each tick of it (`dodge.rs`).
        if let ActionKind::Dodge { dir } = action.kind {
            self.roll_on(id, dir, action);
        }
        if action.elapsed == action.strike {
            match action.kind {
                ActionKind::Attack => self.strike(id, action.dir),
                ActionKind::Heavy => {
                    self.heavy = true;
                    self.strike(id, action.dir);
                    self.heavy = false;
                }
                ActionKind::Shove => self.shove(id, action.dir),
                ActionKind::Door => self.toggle_door(id, action.dir),
                ActionKind::Struggle => self.struggle(id),
                ActionKind::Dodge { .. } => {}
                ActionKind::Take { at, slot, def, to } => self.take(id, at, slot, def, to),
                ActionKind::Drop { slot, def } => self.drop_item(id, slot, def),
                ActionKind::Use { slot, def } => self.use_item(id, slot, def),
                ActionKind::Wield { slot, def } => self.wield(id, slot, def),
                ActionKind::Unwield => self.unwield(id),
                ActionKind::Unshield => self.unshield(id),
                ActionKind::Shoot { at } => self.loose(id, at),
                ActionKind::Sleep => self.fall_asleep(id),
                ActionKind::DrinkWater => self.drink_water(id),
                ActionKind::Light { slot, def } => self.hold_light(id, slot, def),
                ActionKind::Douse => self.douse(id),
                ActionKind::Board => self.nail_board(id, action.dir),
                ActionKind::Unboard => self.pry_board(id, action.dir),
                ActionKind::Repair => self.repair(id, action.dir),
                ActionKind::Stash { at } => self.mark_stash(id, at),
                ActionKind::Put { at, slot, def, to } => self.put_away(id, at, slot, def, to),
                ActionKind::Burn { body } => self.kindle(id, body),
                ActionKind::Butcher { body } => self.butcher(id, body),
                ActionKind::Tend { at, tend } => self.tend(id, at, tend),
                ActionKind::Smother { at } => self.smother(id, at),
                ActionKind::Craft { recipe } => self.craft(id, recipe),
                ActionKind::BreakDown { at } => self.break_down(id, at),
                ActionKind::Buy { at, line } => self.buy(id, at, line),
                ActionKind::Sell { at, slot, def } => self.sell(id, at, slot, def),
                ActionKind::Mend { at } => self.mend(id, at),
                ActionKind::Claim { at, rare } => self.claim(id, at, rare),
                ActionKind::Identify { at, slot } => self.read_item(id, at, slot),
                ActionKind::Uncurse { at } => self.lift_curse(id, at),
                ActionKind::SecondWind => self.second_wind(id),
                ActionKind::Turn => self.turn_the_dead(id),
                ActionKind::Pray { at } => self.pray(id, at),
                ActionKind::Consecrate { body } => self.consecrate(id, body),
                ActionKind::Heal => self.heal(id),
                ActionKind::Ward => self.ward(id, action.dir),
                ActionKind::Pick { at } => self.pick(id, at),
                ActionKind::Wear { slot, def } => self.put_on(id, slot, def),
                ActionKind::TakeOff { piece, def } => self.take_off(id, piece, def),
                ActionKind::Unshard { socket, def } => self.unshard(id, socket, def),
                ActionKind::Support { socket, slot, def } => {
                    self.set_support(id, socket, slot, def)
                }
                ActionKind::Unsupport { socket, at } => self.unsupport(id, socket, at),
                ActionKind::Shift { slot, def, to } => self.shift(id, slot, def, to),
                ActionKind::DropBag => self.drop_bag(id),
                ActionKind::Cast { spell, at } => self.cast(id, spell, at),
                ActionKind::Belt { slot, def } => self.belt_item(id, slot, def),
            }
        }
        true
    }

    /// Starts the action an intent asks for, if it can start here and now. Held, you can only
    /// struggle, shove, or (a cleric) turn the dead; struggling is only for the held. Item actions
    /// take all their time before they take effect, so a blow breaks them off.
    fn begin(&mut self, id: ActorId, intent: Intent) -> Option<Action> {
        let held = self.is_held(id);
        let a = self.actors.get(id)?;
        let (kind, dir, wind_up, recovery, endurance) = match intent {
            Intent::Struggle if !held => return None,
            Intent::Struggle | Intent::Shove { .. } | Intent::Dodge { .. } => {
                // the two things the held can do, and the roll (it says no to the held): below
                return self.begin_free(id, intent, held);
            }
            // And a cleric's third (`faith.rs`): the dead let go of whoever they turn from. Its
            // wind-up is a tell, and its word is heard as it lands.
            Intent::Turn => {
                self.can_turn(id).ok()?;
                let f = self.rules.faith;
                (
                    ActionKind::Turn,
                    a.facing,
                    f.turn_wind_up,
                    f.turn_recovery,
                    0,
                )
            }
            _ if held => return None,
            Intent::Take { at, slot, def } => {
                let ticks = self.take_ticks(id, at, slot, def)?;
                if !crate::items::within_reach(&self.grid, a.pos, at) {
                    return None;
                }
                let kind = ActionKind::Take {
                    at,
                    slot,
                    def,
                    to: None,
                };
                (kind, a.facing, ticks, 0, 0)
            }
            // Path of Exile's: put down onto a cell of one of the pack's grids (`pack.rs`).
            Intent::TakeTo {
                at,
                slot,
                def,
                bagged,
                cell,
            } => {
                if self.can_take_to(id, at, slot, def, bagged, cell) == 0 {
                    return None;
                }
                let ticks = self.take_ticks(id, at, slot, def)?;
                let kind = ActionKind::Take {
                    at,
                    slot,
                    def,
                    to: Some((bagged, cell)),
                };
                (kind, a.facing, ticks, 0, 0)
            }
            Intent::Drop { slot, def } => {
                a.items.get(usize::from(slot)).filter(|i| i.def == def)?;
                let kind = ActionKind::Drop { slot, def };
                (kind, a.facing, self.defs.drop.max(1), 0, 0)
            }
            Intent::Use { slot, def } => {
                let ticks = self.item_ticks(id, slot, def, true)?;
                (ActionKind::Use { slot, def }, a.facing, ticks, 0, 0)
            }
            Intent::Sleep => {
                self.can_sleep(id).ok()?;
                let ticks = self.rules.needs.lie_down;
                (ActionKind::Sleep, a.facing, ticks, 0, 0)
            }
            Intent::DrinkWater => {
                self.water_beside(a.pos)?;
                let ticks = self.rules.needs.drink_water;
                (ActionKind::DrinkWater, a.facing, ticks, 0, 0)
            }
            // A cursed weapon clings: nothing else goes in that hand, and it won't be put away.
            Intent::Wield { .. } | Intent::Unwield if self.hand_clings(id) => return None,
            Intent::Wield { slot, def } => {
                let ticks = self.item_ticks(id, slot, def, false)?;
                (ActionKind::Wield { slot, def }, a.facing, ticks, 0, 0)
            }
            Intent::Unwield => {
                a.hands?;
                let ticks = self.equip_ticks(id, self.defs.unwield_time);
                (ActionKind::Unwield, a.facing, ticks, 0, 0)
            }
            Intent::Shoot { at } => self.shoot_action(id, at)?,
            Intent::Unshield => {
                a.shield?;
                let ticks = self.equip_ticks(id, self.defs.unwield_time);
                (ActionKind::Unshield, a.facing, ticks, 0, 0)
            }
            Intent::Wear { slot, def } => {
                let ticks = self.wear_ticks(id, slot, def)?;
                (ActionKind::Wear { slot, def }, a.facing, ticks, 0, 0)
            }
            // A support into a shard, or out of it (`support.rs`), in a moment.
            Intent::Support { socket, slot, def } => {
                self.can_support(id, socket, slot, def).ok()?;
                let ticks = self.rules.shards.time.max(1);
                (
                    ActionKind::Support { socket, slot, def },
                    a.facing,
                    ticks,
                    0,
                    0,
                )
            }
            Intent::Unsupport { socket, at } => {
                if !self.can_unsupport(id, socket, at) {
                    return None;
                }
                let ticks = self.rules.shards.time.max(1);
                (ActionKind::Unsupport { socket, at }, a.facing, ticks, 0, 0)
            }
            // A shard out of its socket (`shard.rs`), in a moment.
            Intent::Unshard { socket, def } => {
                if !self.can_unshard(id, socket, def) {
                    return None;
                }
                let ticks = self.rules.shards.time.max(1);
                (ActionKind::Unshard { socket, def }, a.facing, ticks, 0, 0)
            }
            Intent::TakeOff { piece, def } => {
                let ticks = self.take_off_ticks(id, piece, def)?;
                (ActionKind::TakeOff { piece, def }, a.facing, ticks, 0, 0)
            }
            // Bags (`bag.rs`): a stack between the pockets and the bag, and the bag dropped.
            Intent::Shift { slot, def } => {
                if self.can_shift(id, slot, def, None) == 0 {
                    return None;
                }
                let kind = ActionKind::Shift {
                    slot,
                    def,
                    to: None,
                };
                (kind, a.facing, self.defs.shift.max(1), 0, 0)
            }
            Intent::ShiftTo { slot, def, cell } => {
                if self.can_shift(id, slot, def, Some(cell)) == 0 {
                    return None;
                }
                let kind = ActionKind::Shift {
                    slot,
                    def,
                    to: Some(cell),
                };
                (kind, a.facing, self.defs.shift.max(1), 0, 0)
            }
            Intent::DropBag => {
                a.bag?;
                (ActionKind::DropBag, a.facing, self.defs.drop.max(1), 0, 0)
            }
            // The belt (`potion.rs`): potions put on it, or taken off, in a moment.
            Intent::Belt { slot, def } => {
                if self.can_belt(id, slot, def) == 0 {
                    return None;
                }
                let kind = ActionKind::Belt { slot, def };
                (kind, a.facing, self.defs.shift.max(1), 0, 0)
            }
            // A spell's words are its wind-up (`spell.rs`): a blow breaks them.
            Intent::Cast { spell, at } => {
                let (kind, dir, ticks) = self.cast_action(id, spell, at)?;
                (kind, dir, ticks, 0, 0)
            }
            Intent::Light { slot, def } => {
                let ticks = self.light_ticks(id, slot, def)?;
                (ActionKind::Light { slot, def }, a.facing, ticks, 0, 0)
            }
            Intent::Douse => {
                a.light?;
                (
                    ActionKind::Douse,
                    a.facing,
                    self.defs.douse_time.max(1),
                    0,
                    0,
                )
            }
            Intent::Board => {
                let side = self.can_board(id).ok()?;
                let level = self.skill_level(id, Skill::Carpentry);
                let ticks = self
                    .rules
                    .skills
                    .board_ticks(self.rules.barricade.time, level);
                // The hammering starts, and everything in earshot hears it.
                self.start_hammering(id);
                (ActionKind::Board, side, ticks, 0, 0)
            }
            Intent::Stash { at } => {
                self.can_stash(id, at).ok()?;
                let ticks = self.rules.deeds.stash_time.max(1);
                (ActionKind::Stash { at }, a.facing, ticks, 0, 0)
            }
            Intent::Put { at, slot, def } => {
                let ticks = self.put_ticks(id, at, slot, def, None)?.max(1);
                let kind = ActionKind::Put {
                    at,
                    slot,
                    def,
                    to: None,
                };
                (kind, a.facing, ticks, 0, 0)
            }
            Intent::PutTo {
                at,
                slot,
                def,
                cell,
            } => {
                let ticks = self.put_ticks(id, at, slot, def, Some(cell))?.max(1);
                let kind = ActionKind::Put {
                    at,
                    slot,
                    def,
                    to: Some(cell),
                };
                (kind, a.facing, ticks, 0, 0)
            }
            Intent::Buy { at, line } => {
                self.can_buy(id, at, line).ok()?;
                let kind = ActionKind::Buy { at, line };
                (kind, self.toward(id, at), self.deal_ticks(at), 0, 0)
            }
            Intent::Sell { at, slot, def } => {
                self.can_sell(id, at, slot, def).ok()?;
                let kind = ActionKind::Sell { at, slot, def };
                (kind, self.toward(id, at), self.deal_ticks(at), 0, 0)
            }
            Intent::Mend { at } => {
                self.repair_cost(id, at).ok()?;
                let kind = ActionKind::Mend { at };
                (kind, self.toward(id, at), self.deal_ticks(at), 0, 0)
            }
            Intent::SecondWind => {
                if !self.can_second_wind(id) {
                    return None;
                }
                (ActionKind::SecondWind, a.facing, SECOND_WIND_TICKS, 0, 0)
            }
            Intent::Identify { at, slot } => {
                self.can_identify(id, at, slot).ok()?;
                let kind = ActionKind::Identify { at, slot };
                (kind, self.toward(id, at), self.deal_ticks(at), 0, 0)
            }
            Intent::Uncurse { at } => {
                self.can_uncurse(id, at).ok()?;
                let kind = ActionKind::Uncurse { at };
                (kind, self.toward(id, at), self.deal_ticks(at), 0, 0)
            }
            // A bounty is claimed at once (the second playtest: "Claiming a bounty shouldnt take
            // any time").
            Intent::Claim { at, rare } => {
                self.can_claim(id, at, rare).ok()?;
                let kind = ActionKind::Claim { at, rare };
                (kind, self.toward(id, at), 1, 0, 0)
            }
            Intent::Burn => {
                let (kind, dir, ticks) = self.burn_action(id)?;
                (kind, dir, ticks, 0, 0)
            }
            Intent::Butcher => {
                let (kind, dir, ticks) = self.butcher_action(id)?;
                (kind, dir, ticks, 0, 0)
            }
            Intent::Tend => {
                let (kind, dir, ticks) = self.tend_action(id)?;
                (kind, dir, ticks, 0, 0)
            }
            Intent::Craft { recipe } => {
                let (kind, ticks) = self.craft_action(id, recipe)?;
                (kind, a.facing, ticks, 0, 0)
            }
            Intent::BreakDown => {
                let (kind, dir, ticks) = self.break_action(id)?;
                (kind, dir, ticks, 0, 0)
            }
            Intent::Smother => {
                let (kind, dir, ticks) = self.smother_action(id)?;
                (kind, dir, ticks, 0, 0)
            }
            Intent::Unboard => {
                let side = self.can_unboard(id).ok()?;
                let ticks = self.rules.barricade.remove_time.max(1);
                (ActionKind::Unboard, side, ticks, 0, 0)
            }
            // Mending takes as long as nailing a board on, and is heard as far.
            Intent::Repair => {
                let (side, _) = self.can_repair(id).ok()?;
                let level = self.skill_level(id, Skill::Carpentry);
                let ticks = (self.rules.skills).board_ticks(self.rules.barricade.time, level);
                self.start_hammering(id);
                (ActionKind::Repair, side, ticks, 0, 0)
            }
            // Acts of faith (`faith.rs`): they take all their time before they take effect.
            Intent::Pray => {
                let (kind, dir, ticks) = self.pray_action(id)?;
                (kind, dir, ticks, 0, 0)
            }
            Intent::Consecrate => {
                let (kind, dir, ticks) = self.consecrate_action(id)?;
                (kind, dir, ticks, 0, 0)
            }
            Intent::Heal => {
                self.can_heal(id).ok()?;
                (ActionKind::Heal, a.facing, self.rules.faith.mend_time, 0, 0)
            }
            Intent::Ward => {
                let side = self.can_ward(id).ok()?;
                (ActionKind::Ward, side, self.rules.faith.ward_time, 0, 0)
            }
            Intent::Pick => {
                let (kind, dir, ticks) = self.pick_action(id)?;
                (kind, dir, ticks, 0, 0)
            }
            _ => return self.begin_free(id, intent, held),
        };
        self.start(id, kind, dir, wind_up, recovery, endurance)
    }

    /// The fight's actions: a swing, a shove, a door, a struggle.
    fn begin_free(&mut self, id: ActorId, intent: Intent, held: bool) -> Option<Action> {
        let c = self.rules.combat;
        let a = self.actors.get(id)?;
        let (kind, dir, wind_up, recovery, endurance) = match intent {
            Intent::Attack { .. } | Intent::HeavyAttack { .. } | Intent::Door if held => {
                return None;
            }
            Intent::Struggle => {
                let s = c.struggle;
                (
                    ActionKind::Struggle,
                    a.facing,
                    s.wind_up,
                    s.recovery,
                    s.endurance,
                )
            }
            Intent::Attack { dir } => {
                let s = self.swing_of(id);
                let dir = self.aim(id, dir);
                (ActionKind::Attack, dir, s.wind_up, s.recovery, s.endurance)
            }
            Intent::HeavyAttack { dir } => {
                let (s, h) = (self.swing_of(id), self.rules.heavy);
                let dir = self.aim(id, dir);
                (
                    ActionKind::Heavy,
                    dir,
                    s.wind_up * h.wind_up / 1000,
                    s.recovery * h.recovery / 1000,
                    (i64::from(s.endurance) * i64::from(h.endurance) / 1000) as i32,
                )
            }
            // Held, a shove needs a hand free: a weapon in one and a light in the other leave
            // only the struggle.
            Intent::Shove { .. } if held && !self.can_shove(id) => return None,
            Intent::Shove { dir } => {
                let s = c.shove;
                let dir = self.aim(id, dir);
                (ActionKind::Shove, dir, s.wind_up, s.recovery, s.endurance)
            }
            Intent::Door => {
                let dir = self.can_use_door(id).ok()?;
                (ActionKind::Door, dir, c.door_ticks, 0, 0)
            }
            // A roll (`dodge.rs`): its whole time its wind-up, as it goes.
            Intent::Dodge { dir } => {
                let (ticks, endurance) = self.can_roll(id)?;
                let action = self.start(id, ActionKind::Dodge { dir }, dir, ticks, 0, endurance);
                self.rolled(id, dir);
                return action;
            }
            _ => return None,
        };
        self.start(id, kind, dir, wind_up, recovery, endurance)
    }

    /// Whether `id` could shove now. Free, anyone can. Held, it takes a free hand: with a weapon
    /// in one hand and a light held up in the other, there's only the struggle.
    pub fn can_shove(&self, id: ActorId) -> bool {
        let Some(a) = self.actors.get(id).filter(|a| !a.dead) else {
            return false;
        };
        !(self.is_held(id) && a.hands.is_some() && a.light.is_some())
    }

    /// An action begins: it faces its way and pays its endurance. Out of breath, it takes half
    /// as long again; tired, longer still (`needs.rs`).
    fn start(
        &mut self,
        id: ActorId,
        kind: ActionKind,
        dir: Dir8,
        wind_up: u32,
        recovery: u32,
        endurance: i32,
    ) -> Option<Action> {
        let tired = self.tired_slow(id);
        // A Fighter's endurance goes further (`class.rs`).
        let endurance = endurance * self.endurance_rate(id) / 1000;
        let a = self.actors.get_mut(id)?;
        let slow = |t: u32| {
            let t = t * tired / 1000;
            if a.body.exhausted { t * 3 / 2 } else { t }
        };
        let (wind_up, recovery) = (slow(wind_up).max(1), slow(recovery));
        let was = a.body.exhausted;
        a.facing = dir;
        a.body.spend(endurance);
        if a.body.exhausted && !was {
            self.events.push(Event::Exhausted { who: id });
        }
        Some(Action {
            kind,
            dir,
            elapsed: 0,
            strike: wind_up,
            length: wind_up + recovery,
        })
    }

    /// Where a swing or shove goes: the way asked for, else at the nearest enemy that can be
    /// reached (the one ahead first, then clockwise from north), else straight ahead.
    fn aim(&self, id: ActorId, asked: Option<Dir8>) -> Dir8 {
        let Some(a) = self.actors.get(id) else {
            return Dir8::S;
        };
        if let Some(dir) = asked {
            return dir;
        }
        // On guard, a swing goes where it faces (`guard.rs`).
        if a.guarding {
            return a.facing;
        }
        std::iter::once(a.facing)
            .chain(Dir8::ALL)
            .find(|&d| self.foe_along(id, d).is_some())
            .unwrap_or(a.facing)
    }

    /// Another foe beside `id` to cleave into: the way to the first one alive, clockwise from
    /// north.
    fn next_foe(&self, id: ActorId) -> Option<Dir8> {
        Dir8::ALL
            .into_iter()
            .find(|&d| self.foe_along(id, d).is_some())
    }

    /// The enemy a blow from `id` would hit on `at`: alive, and reachable from where `id` stands
    /// (no wall or corner in the way).
    fn target_at(&self, id: ActorId, at: TilePos) -> Option<ActorId> {
        let a = self.actors.get(id)?;
        let &other = self.occupied.get(&at)?;
        let o = self.actors.get(other)?;
        let reach = self.reach(id);
        (other != id
            && !o.dead
            && a.kind.hostile_to(o.kind)
            && crate::world::reaches_within(&self.grid, a.pos, at, reach))
        .then_some(other)
    }

    /// How many tiles `id`'s blow reaches: its weapon's (`Defs::reach`: a spear's two), one for
    /// bare hands, for anything else in hand, and for the dead.
    pub fn reach(&self, id: ActorId) -> i32 {
        let Some(a) = self.actors.get(id).filter(|a| a.kind.is_character()) else {
            return 1;
        };
        let weapon = a.hands.filter(|h| {
            matches!(
                self.defs.item(h.def).map(|d| &d.kind),
                Some(crate::items::ItemKind::Weapon { .. })
            )
        });
        weapon.map_or(1, |h| self.defs.reach(h.def))
    }

    /// The first foe along `dir` from `id`, within its reach: where, and who.
    fn foe_along(&self, id: ActorId, dir: Dir8) -> Option<(TilePos, ActorId)> {
        let mut p = self.actors.get(id)?.pos;
        for _ in 0..self.reach(id) {
            p = p.step(dir);
            if let Some(t) = self.target_at(id, p) {
                return Some((p, t));
            }
        }
        None
    }

    /// The side of a tile with a door or a window, in the order boarding looks too
    /// (`World::sides_from`): the one faced (or, facing a diagonal, either of its sides), else
    /// the first of north, east, south and west.
    fn door_beside(&self, pos: TilePos, facing: Dir8) -> Option<Dir8> {
        World::sides_from(facing).find(|&d| {
            matches!(
                self.grid.edge(pos, d),
                Edge::Door { .. } | Edge::Window { .. }
            )
        })
    }

    /// The side of `id`'s tile with the door or window it would open or shut (`door_beside`):
    /// the one it faces, else the first of north, east, south and west.
    pub fn door_side(&self, id: ActorId) -> Option<Dir8> {
        let a = self.actors.get(id)?;
        self.door_beside(a.pos, a.facing)
    }

    /// Whether `id` can open or shut the door or window beside it now (`Intent::Door`): the
    /// side it's on, or why not.
    pub fn can_use_door(&self, id: ActorId) -> Result<Dir8, NoDoor> {
        let a = self.actors.get(id).ok_or(NoDoor::Nothing)?;
        let dir = self.door_beside(a.pos, a.facing).ok_or(NoDoor::Nothing)?;
        // A boarded door (or window) stays as it is until its boards are off, and a broken
        // window can't be shut.
        match self.grid.edge(a.pos, dir) {
            edge if edge.boards() > 0 => Err(NoDoor::Boarded),
            Edge::Window { broken: true, .. } => Err(NoDoor::Broken),
            _ => Ok(dir),
        }
    }

    /// A blow during the wind-up breaks it off; a spell's words, it sets back.
    pub(crate) fn interrupt(&mut self, id: ActorId) {
        if let Some(a) = self.actors.get_mut(id)
            && let Some(act) = a.action.filter(|act| act.winding_up())
        {
            // A spell's words are set back a little, not broken (`spell.rs`; the second
            // playtest: "hits set a cast back not break it").
            if let ActionKind::Cast { spell, .. } = act.kind {
                let back = self.rules.spell_setback;
                a.action = Some(Action {
                    elapsed: act.elapsed.saturating_sub(back),
                    ..act
                });
                self.events.push(Event::SpellSetBack { who: id, spell });
                return;
            }
            a.action = None;
        }
    }

    /// A swing lands (or doesn't) on its strike tick.
    fn strike(&mut self, id: ActorId, dir: Dir8) {
        self.strike_on(id, dir, None);
    }

    /// A swing along `dir`, on the first foe within reach, or on `only` that tile (a weapon's
    /// skill's: `spell.rs`'s `deliver`, while `World::blow` says what the blow is).
    pub(crate) fn strike_on(&mut self, id: ActorId, dir: Dir8, only: Option<TilePos>) {
        let (c, tick, seed) = (self.rules.combat, self.tick, self.seed);
        let Some(a) = self.actors.get(id) else { return };
        let (pos, kind, tired) = (a.pos, a.kind, a.body.exhausted);
        let creature = self.stats(id);
        let swing = self.swing_of(id);
        // Read now: the blow may break the weapon.
        let skill = self.weapon_skill(id);
        let gifts = self.gifts(id);
        let mut edge = self.edge(id);
        if let Some(b) = self.blow {
            edge.bleed = (u64::from(edge.bleed) * u64::from(b.bleed.max(1000)) / 1000) as u32;
            edge.fell = (edge.fell + b.fell).min(10_000);
            edge.push = (edge.push + b.push).min(10_000);
        }
        self.emit(Sound {
            at: pos,
            loudness: swing.noise,
            by: Some(id),
        });
        // The first foe along its way within its reach (a spear's two tiles), or the one asked.
        let (at, found) = match (only, self.foe_along(id, dir)) {
            (Some(p), _) => (p, self.target_at(id, p)),
            (None, Some((at, target))) => (at, Some(target)),
            (None, None) => (pos.step(dir), None),
        };
        if only.is_some() && found.is_none() {
            return;
        }
        let Some(target) = found else {
            if dir.split().is_none() && self.grid.edge(pos, dir).beatable() {
                self.thump(id, dir);
            } else {
                self.events.push(Event::Missed { who: id, at });
            }
            return;
        };
        // A weapon skill's blows land in one tick: each its own rolls.
        let who = match self.blow {
            Some(_) => id.index() as u64 ^ ((target.index() as u64) << 24),
            None => id.index() as u64,
        };
        let down = self.actors.get(target).is_some_and(|t| t.prone_until > 0);
        let holds = self
            .actors
            .get(id)
            .is_some_and(|a| a.holding == Some(target));
        // Struck unawares, from behind, a blow lands and does many times the harm (`stealth.rs`).
        let unaware = self.unawares(id, target);
        // On one that's down, one it holds, one struck unawares or one frozen still, a blow
        // always lands.
        let frozen = self.is_frozen(target);
        if !down
            && !holds
            && !unaware
            && !frozen
            && below(roll(seed, tick, who, Purpose::Hit), 10_000) >= swing.hit
        {
            self.events.push(Event::Missed { who: id, at });
            return;
        }
        // Braced behind a shield, the living may block a blow from ahead (`shield.rs`).
        if matches!(kind, ActorKind::Creature(_)) && self.blocks(target, id) {
            self.block(target, id);
            return;
        }
        let (damage, wound) = match kind {
            ActorKind::Character => {
                let (lo, hi) = swing.damage;
                let span = (hi - lo).max(0) as u32 + 1;
                let mut damage = lo + below(roll(seed, tick, who, Purpose::Damage), span) as i32;
                if tired {
                    damage /= 2;
                }
                // On one that's down, twice the harm; a blade's edge, more (`edge.rs`).
                if down {
                    damage = edge.on_the_ground(damage);
                }
                if self.heavy {
                    damage = damage * self.rules.heavy.harm as i32 / 1000;
                }
                // And as Strength makes it (`fitness.rs`), then the stats (`stats.rs`).
                let damage = self.strong_harm(id, damage);
                let stats = [crate::stats::Stat::Damage, crate::stats::Stat::AttackDamage];
                let damage = self.stat(id, &stats, i64::from(damage));
                // A weapon's skill: its share of the blow (`spell.rs`).
                let share = self.blow.map_or(1000, |b| i64::from(b.harm));
                ((damage * share / 1000) as i32, None)
            }
            ActorKind::Creature(_) => {
                let odds = creature.map_or([10_000, 0, 0], |c| c.wounds);
                let mut left = below(roll(seed, tick, who, Purpose::Wound), 10_000);
                let mut kind = WoundKind::Scratch;
                // Held, the mouth gets close: of a kind that bites at all (bone has no bite).
                let bites = odds[WoundKind::Bite as usize] > 0;
                if holds && bites && left < c.held_bite {
                    kind = WoundKind::Bite;
                } else {
                    for (k, &odds) in WoundKind::ALL.iter().zip(&odds) {
                        if left < odds {
                            kind = *k;
                            break;
                        }
                        left -= odds;
                    }
                }
                let part = Part::from_roll(below(roll(seed, tick, who, Purpose::Part), 100));
                let rule = c.wounds[kind as usize];
                (rule.damage, Some((kind, part, rule.bleed)))
            }
        };
        // Armour over where it lands may turn it (`armour.rs`): no wound, only a bruise. Not a
        // blow on one that's down, or one struck unawares: those find the gaps.
        let turned = if down || unaware {
            None
        } else {
            match wound {
                Some((k, part, _)) => self.turns_wound(target, id, k, part).map(|p| (p, part)),
                None => self.turns_weapon(target, id, skill),
            }
        };
        let (damage, wound) = match turned {
            Some(_) => (self.bruise(damage), None),
            None => (damage, wound),
        };
        // Bone turns a blade and a mace shatters it: what the foe's kind takes of the blow
        // (`creature.rs`).
        let resist = match kind {
            ActorKind::Character => self.resistance(target, skill),
            ActorKind::Creature(_) => 1000,
        };
        // And a kind that shuns the light takes more of it standing in the light.
        let lit = match kind {
            ActorKind::Character => self.stats(target).map_or(1000, |c| c.lit_harm),
            ActorKind::Creature(_) => 1000,
        };
        let in_light = self
            .actors
            .get(target)
            .is_some_and(|t| self.light_at(t.pos) * 2 >= crate::light::FULL_LIGHT);
        let lit = if in_light { lit } else { 1000 };
        let sneak = if unaware { self.sneak_harm(id) } else { 1000 };
        let physical = (i64::from(damage) * i64::from(resist) / 1000 * i64::from(lit) / 1000
            * i64::from(sneak)
            / 1000) as i32;
        // And its weapon's fire and holy harm on top (`magic.rs`), whatever bone or armour made of
        // the blow: as much as the one it lands on takes of each (`hit.rs`).
        let (fire, holy) = match kind {
            ActorKind::Character => self.elemental(id, target, gifts),
            ActorKind::Creature(_) => (0, 0),
        };
        // Iron skin (a potion: `potion.rs`): the wound bleeds less (and less harm gets through:
        // `deal`'s).
        let kept = self.iron_kept(target);
        let wound = if kept < 1000 {
            let less = |n: u32| (i64::from(n) * i64::from(kept) / 1000) as u32;
            wound.map(|(k, p, bleed)| (k, p, less(bleed)))
        } else {
            wound
        };
        if unaware {
            self.events.push(Event::SneakAttack { who: id, target });
            self.train(
                id,
                Skill::Stealth,
                self.rules.skills.sneak_attack,
                crate::skills::On::Foe(target),
            );
        }
        if resist != 1000 {
            let weak = resist > 1000;
            self.events.push(Event::Resisted {
                who: id,
                target,
                weak,
            });
        }
        // A wound from a kind that carries ghoul fever may bring it (`fever.rs`).
        let fevered = wound.is_some_and(|(k, _, _)| {
            let odds = creature.map_or(0, |c| c.fever[k as usize]);
            below(roll(seed, tick, who, Purpose::Fever), 10_000) < odds
        });
        // The hit lands (`hit.rs`).
        let hit = Hit::physical(physical)
            .with(Element::Fire, fire)
            .with(Element::Holy, holy);
        let dealt = self.deal(Some(id), target, hit);
        let (damage, fire, holy) = (
            dealt.total(),
            dealt.element(Element::Fire),
            dealt.element(Element::Holy),
        );
        if let Some(t) = self.actors.get_mut(target)
            && let Some((kind, part, bleeding)) = wound
        {
            t.body.wounds.push(Wound {
                part,
                kind,
                bleeding,
                bandaged: false,
                heal_left: self.rules.needs.wound_heal[kind as usize],
            });
        }
        match turned {
            Some((piece, part)) => self.turned(target, id, piece, part),
            // An axe's blow that isn't turned leaves it bleeding (`edge.rs`).
            None => self.bleed(target, edge.bleed),
        }
        self.interrupt(target);
        // One of the dead's blows slows a character a moment (`grab.rs`, the stagger).
        if matches!(kind, ActorKind::Creature(_)) {
            self.stagger(target);
        }
        self.startle_by(target, id);
        // A blow ends a turning: it rounds on whoever struck (`faith.rs`).
        self.unturn(target, id);
        self.wake(target, crate::needs::Woke::Hurt);
        self.events.push(Event::Struck {
            who: id,
            target,
            damage,
            wound: wound.map(|(k, p, _)| (k, p)),
        });
        if fire + holy > 0 {
            self.events.push(Event::Seared {
                who: id,
                target,
                fire,
                holy,
            });
        }
        // What its weapon gives a blow past its swing (`magic.rs`): harm drunk back, the dead put
        // to flight.
        self.gifted_blow(id, target, damage, gifts);
        // And what you wear gives a blow that lands on you, turned or not: harm back, the thorns'.
        if matches!(kind, ActorKind::Creature(_)) {
            let worn = self.worn_gifts(target);
            self.thorns(target, id, worn.thorns);
        }
        if fevered {
            self.catch_fever(target);
        }
        // A blow on a foe teaches the weapon's skill, and wears the weapon: but not a blow on one
        // that's down. Finishing it there spares the weapon (Zomboid's stomp), which is what a
        // shove buys you.
        self.train_blow(id, skill, target, down);
        self.learn_by_use(id);
        // A character's blow that lands works toward its Strength, a heavy one twice.
        let work = self.rules.strength.blow * if self.heavy { 2 } else { 1 };
        self.strain(id, work);
        // A heavy blow may knock down what it hits, and so may a weapon made to (`magic.rs`) and a
        // blunt one's edge (`edge.rs`). A heavy blow is harder on the weapon.
        let fells = gifts.fell
            + edge.fell
            + if self.heavy {
                self.rules.heavy.knock_down
            } else {
                0
            };
        if !down && fells > 0 {
            self.fell(id, target, fells.min(10_000));
        }
        if self.heavy && !down {
            for _ in 1..self.rules.heavy.wear {
                self.wear(id);
            }
        }
        if !down {
            self.wear(id);
        }
        if self.actors.get(target).is_some_and(|t| t.body.health <= 0) {
            // Put down (`hit.rs`): with a Hallowed weapon (`magic.rs`), or by one with Last Rites
            // (`faith.rs`), it stays down.
            self.put_down(Some(id), target);
            // And what its weapon gives a kill (`magic.rs`): a pyre, dread eased.
            self.gifted_kill(id, target, gifts);
            // Cleave: a blow that puts one down carries on into another beside you, once a swing,
            // by a talent or the weapon in hand.
            if !self.cleaving
                && (gifts.cleave || self.cleaves(id))
                && let Some(next) = self.next_foe(id)
            {
                self.cleaving = true;
                self.strike(id, next);
                self.cleaving = false;
            }
            return;
        }
        // A spear's blow may drive it back a tile, if it's still on its feet (`edge.rs`).
        self.drive_back(id, target, at, dir, edge.push);
        // A creature's hit may take hold, the likelier the more of them are on you: if your
        // thorns left it standing.
        if kind != ActorKind::Character
            && !holds
            && self
                .actors
                .get(id)
                .is_some_and(|a| !a.dead && a.holding.is_none())
            && below(roll(seed, tick, who, Purpose::Grab), 10_000) < self.grab_chance(target)
        {
            self.grab(id, target);
        }
    }

    /// A blow on a shut door, or a window. Boards across it take it first (`barricade.rs`);
    /// beaten past its strength, the door gives way for good, and a window's glass breaks, with a
    /// crash heard far off (`climb.rs`). A warded door holds against the dead: their blows do
    /// nothing to it (`faith.rs`).
    fn thump(&mut self, id: ActorId, dir: Dir8) {
        let (c, tick, seed) = (self.rules.combat, self.tick, self.seed);
        let Some(a) = self.actors.get(id) else { return };
        let (pos, kind, tired) = (a.pos, a.kind, a.body.exhausted);
        if !kind.is_character() && self.is_warded(pos, dir) {
            return;
        }
        let (lo, hi) = match kind {
            ActorKind::Character if self.heavy => {
                let (lo, hi) = self.swing_of(id).damage;
                let h = self.rules.heavy.harm as i32;
                (lo * h / 1000, hi * h / 1000)
            }
            ActorKind::Character => self.swing_of(id).damage,
            ActorKind::Creature(_) => self.stats(id).map_or((0, 0), |c| c.thump),
        };
        let span = (hi - lo).max(0) as u32 + 1;
        let mut harm = lo + below(roll(seed, tick, id.index() as u64, Purpose::Thump), span) as i32;
        if tired {
            harm /= 2;
        }
        if kind.is_character() {
            harm = self.strong_harm(id, harm);
        }
        let (at, side) = edge_owner(pos, dir);
        self.emit(Sound {
            at: pos,
            loudness: c.thump_noise,
            by: Some(id),
        });
        self.events.push(Event::Thumped { who: id, at, side });
        self.wear(id);
        if self.beat_boards(pos, dir, harm) {
            return;
        }
        if let Edge::Window { .. } = self.grid.edge(pos, dir) {
            self.beat_glass(id, pos, dir, harm);
            return;
        }
        // A door, or a wall of planks (`build.rs`), each with its own strength.
        let wall = self.grid.edge(pos, dir) == Edge::PlankWall;
        let strength = if wall {
            self.rules.building.wall
        } else {
            c.door_strength
        };
        let taken = self.door_damage.entry((at, side)).or_insert(0);
        *taken += harm;
        if *taken >= strength {
            self.door_damage.remove(&(at, side));
            self.grid.set_edge(pos, dir, Edge::Open);
            self.events.push(if wall {
                Event::WallBroke { at, side }
            } else {
                Event::DoorBroke { at, side }
            });
        }
    }

    /// A blow that landed on `target` may knock it down, by `chance` out of 10,000 (a heavy
    /// blow's `[heavy] knock_down`, and a weapon's, a bow's or a shield's that fells), for its
    /// kind's `down` time: if it's still standing to be knocked down.
    pub(crate) fn fell(&mut self, id: ActorId, target: ActorId, chance: u32) {
        let (tick, seed) = (self.tick, self.seed);
        if below(
            roll(seed, tick, id.index() as u64, Purpose::KnockDown),
            10_000,
        ) >= chance
        {
            return;
        }
        let stays_down = self.stats(target).map_or(0, |c| c.down);
        let Some(t) = self.actors.get_mut(target) else {
            return;
        };
        if t.dead || t.body.health <= 0 || t.prone_until > 0 || stays_down == 0 {
            return;
        }
        t.prone_until = tick + u64::from(stays_down);
        t.action = None;
        self.release(target);
        self.events.push(Event::Felled { who: id, target });
    }

    /// A shove pushes whoever is there back a tile (if there's room), breaks off what it was
    /// doing, and sometimes knocks it down.
    fn shove(&mut self, id: ActorId, dir: Dir8) {
        let (c, tick, seed) = (self.rules.combat, self.tick, self.seed);
        let Some(pos) = self.actors.get(id).map(|a| a.pos) else {
            return;
        };
        self.emit(Sound {
            at: pos,
            loudness: c.shove.noise,
            by: Some(id),
        });
        let at = pos.step(dir);
        let Some(target) = self.target_at(id, at) else {
            self.events.push(Event::Missed { who: id, at });
            return;
        };
        let down = below(
            roll(seed, tick, id.index() as u64, Purpose::KnockDown),
            10_000,
        ) < (c.knock_down as i32
            + self.knock_down_bonus(id)
            + self.bash_bonus(id)
            + self.strength_knock_down(id))
        .max(0) as u32;
        // A shove that finds someone works toward Strength (`fitness.rs`).
        self.strain(id, self.rules.strength.shove);
        // With a shield on the arm it's a bash, and it teaches Shield (`shield.rs`).
        if self.guard(id).is_some() {
            self.train(
                id,
                Skill::Shield,
                self.rules.skills.shield,
                crate::skills::On::Foe(target),
            );
        }
        // A shove breaks a hold.
        self.release(target);
        // How long one of its kind stays down.
        let stays_down = self.stats(target).map_or(0, |c| c.down);
        let Some(t) = self.actors.get_mut(target) else {
            return;
        };
        t.action = None;
        if down {
            t.prone_until = tick + u64::from(stays_down);
        }
        self.knock_back(target, at, dir);
        self.events.push(Event::Shoved {
            who: id,
            target,
            down,
        });
    }

    /// Pushes `target`, struck on `at`, a tile on along `dir` if there's room, off any step it
    /// was taking: a shove's, and a spear's edge (`edge.rs`). True if it moved.
    pub(crate) fn knock_back(&mut self, target: ActorId, at: TilePos, dir: Dir8) -> bool {
        let back = at.step(dir);
        if !self.grid.can_step(at, dir) || self.occupied.contains_key(&back) {
            return false;
        }
        let Some(t) = self.actors.get_mut(target) else {
            return false;
        };
        let mut freed = vec![t.pos];
        freed.extend(t.step.map(|s| s.to));
        t.step = None;
        t.carry = 0;
        t.pos = back;
        t.offset = (0, 0);
        for tile in freed {
            if self.occupied.get(&tile) == Some(&target) {
                self.occupied.remove(&tile);
            }
        }
        self.occupied.insert(back, target);
        true
    }

    /// Opens or shuts the door (or the window) on that side. It won't shut on someone stepping
    /// or climbing through, and a boarded one stays as it is.
    fn toggle_door(&mut self, id: ActorId, dir: Dir8) {
        let c = self.rules.combat;
        let Some(pos) = self.actors.get(id).map(|a| a.pos) else {
            return;
        };
        let (open, turned) = match self.grid.edge(pos, dir) {
            Edge::Door { open, boards: 0 } => (open, Edge::door(!open)),
            Edge::Window {
                open,
                boards: 0,
                broken: false,
            } => (open, Edge::window(!open)),
            _ => return,
        };
        let other = pos.step(dir);
        let crossing = self.actors.iter().any(|(_, a)| {
            a.step.is_some_and(|s| {
                (s.from == pos && s.to == other) || (s.from == other && s.to == pos)
            })
        });
        if open && crossing {
            return;
        }
        self.grid.set_edge(pos, dir, turned);
        self.emit(Sound {
            at: pos,
            loudness: c.door_noise,
            by: Some(id),
        });
        let (at, side) = edge_owner(pos, dir);
        self.events.push(Event::Door {
            who: id,
            at,
            side,
            open: !open,
        });
    }

    /// Wounds an actor as a creature's blow would, by the rules for that kind of wound: for
    /// tests, tools and, later, traps.
    pub fn wound(&mut self, id: ActorId, kind: WoundKind, part: Part) {
        let rule = self.rules.combat.wounds[kind as usize];
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        a.body.health -= rule.damage;
        a.body.wounds.push(Wound {
            part,
            kind,
            bleeding: rule.bleed,
            bandaged: false,
            heal_left: self.rules.needs.wound_heal[kind as usize],
        });
        if a.body.health <= 0 {
            self.kill(id);
        }
    }

    /// Death: the body stays where it fell, as a corpse that nobody has to walk round.
    pub(crate) fn kill(&mut self, id: ActorId) {
        let now = self.clock_minutes();
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        if a.dead {
            return;
        }
        a.dead = true;
        a.died = Some(now);
        // What worked on it ends with it (`status.rs`).
        a.statuses.clear();
        a.remains = crate::actor::Remains::Lying;
        a.action = None;
        a.prone_until = 0;
        a.intent = Intent::Idle;
        let held = a.holding.is_some();
        if held {
            self.release(id);
        }
        let Some(a) = self.actors.get_mut(id) else {
            return;
        };
        let mut freed = vec![a.pos];
        freed.extend(a.step.take().map(|s| s.to));
        for tile in freed {
            if self.occupied.get(&tile) == Some(&id) {
                self.occupied.remove(&tile);
            }
        }
        self.events.push(Event::Died { who: id });
        // A creature's gear falls where it's put down (a revenant's: yours); a character's stays
        // on its body, which may rise.
        let character = self.actors.get(id).is_some_and(|a| a.kind.is_character());
        if character {
            self.settle_body(id);
        } else {
            self.shed_gear(id);
            self.settle_remains(id);
        }
    }

    /// The characters' bodies, each tick: endurance spent running and got back walking or
    /// standing still, bleeding, and death.
    pub(crate) fn bodies(&mut self, strides: &[(ActorId, Option<bool>)]) {
        let (e, c, tick) = (self.rules.endurance, self.rules.combat, self.tick);
        let s = self.rules.skills;
        for i in 0..self.characters.len() {
            let id = self.characters[i];
            // Held, you strain: no breath comes back. Hungry or thirsty, it comes back slower.
            let held = self.is_held(id);
            let recovery = self.recovery(id) as i32;
            let rate = self.endurance_rate(id);
            // Hurt legs make running cost more (`injury.rs`).
            let legs = self.leg_run(id) as i32;
            let athletics = self.skill_level(id, Skill::Athletics);
            let Some(a) = self.actors.get_mut(id) else {
                continue;
            };
            if a.dead {
                continue;
            }
            let was = a.body.exhausted;
            let stride = strides
                .iter()
                .find(|(who, _)| *who == id)
                .and_then(|&(_, s)| s);
            match (stride, a.action) {
                (Some(true), _) => {
                    a.body
                        .spend(s.run_cost(e.run, athletics) * rate / 1000 * legs / 1000);
                }
                _ if held => {}
                (Some(false), _) => a.body.endurance += e.walk * recovery / 1000,
                (None, None) => a.body.endurance += e.rest * recovery / 1000,
                (None, Some(_)) => {}
            }
            a.body.endurance = a.body.endurance.min(crate::body::FULL);
            if a.body.exhausted && a.body.endurance >= e.recover_at {
                a.body.exhausted = false;
            }
            let bleeding = a.body.wounds.iter().filter(|w| w.bleeding > 0).count() as i32;
            for w in &mut a.body.wounds {
                w.bleeding = w.bleeding.saturating_sub(1);
            }
            let now = a.body.exhausted;
            // Each bleeding wound's harm on the beat: harm over time (`hit.rs`).
            if bleeding > 0 && tick.is_multiple_of(u64::from(c.bleed_every.max(1))) {
                self.deal(
                    None,
                    id,
                    Hit::physical(bleeding * c.bleed_damage).over_time(),
                );
            }
            if now && !was {
                self.events.push(Event::Exhausted { who: id });
            }
            if self.actors.get(id).is_some_and(|a| a.body.health <= 0) {
                self.kill(id);
            }
        }
    }
}
