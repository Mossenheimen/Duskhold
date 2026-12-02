//! Duskhold's simulation core: the world and every rule of the game, with no graphics, no files
//! and no threads. The game client, the tools and, later, the bot all drive it the same way:
//! [`World::intent`] in, [`World::step`] to advance, the world's state and [`Event`]s out.
//!
//! Coordinates: x grows east, y grows south (down the screen, so north is -y), z is the floor
//! (0 is the ground, below it cellars). A tile owns its north and west edges, which hold walls,
//! doors and windows, as in Project Zomboid.

pub mod actor;
pub mod archery;
pub mod arena;
pub mod armour;
pub mod bag;
pub mod barricade;
pub mod body;
pub mod build;
pub mod card;
pub mod class;
pub mod climb;
pub mod cold;
pub mod combat;
pub mod cooking;
pub mod craft;
pub mod creature;
pub mod decoy;
pub mod demo;
pub mod dodge;
pub mod dread;
pub mod edge;
pub mod faith;
pub mod fever;
pub mod fire;
pub mod fitness;
pub mod flow;
pub mod forage;
pub mod geom;
mod grab;
pub mod grid;
pub mod guard;
pub mod hash;
pub mod hit;
pub mod holdout;
pub mod home;
pub mod hunting;
pub mod injury;
pub mod items;
pub mod legacy;
pub mod light;
pub mod magic;
pub mod needs;
pub mod pack;
pub mod path;
pub mod potion;
pub mod pressure;
pub mod quality;
pub mod rare;
pub mod remains;
#[cfg(feature = "save")]
pub mod save;
pub mod senses;
pub mod shield;
pub mod skills;
pub mod spell;
pub mod stats;
pub mod stealth;
pub mod text;
pub mod tolling;
pub mod view;
pub mod weather;
pub mod world;

pub use actor::{Action, ActionKind, Actor, ActorId, ActorKind, Alert, Intent, Mind, Remains};
pub use armour::{Armour, ArmourRules};
pub use bag::{Bag, NoTake};
pub use barricade::{NoBoard, Repair};
pub use body::{Body, Group, Part, Wound, WoundKind};
pub use build::{Building, NoPutUp, Piece};
pub use card::{CardLine, CardStyle};
pub use class::{Class, Kit, Power, Talent};
pub use cold::Cold;
pub use combat::NoDoor;
pub use craft::{NoBreak, NoCraft, Recipe};
pub use creature::{Creature, CreatureDef, GetUp};
pub use decoy::Decoy;
pub use edge::{Edges, WeaponEdge};
pub use faith::{Faith, Hallow, NoFaith};
pub use fire::{Hearth, NoFire, Tend};
pub use forage::{Foraging, Plant};
pub use geom::{ChunkPos, Dir8, TilePos};
pub use grid::{Edge, Grid, Ground, Tile};
pub use hit::{Element, Hit};
pub use holdout::{Area, Bounty, HANDS, Holdout, NoDeal, Sale};
pub use home::NoStash;
pub use items::{Defs, Item, ItemDef, ItemKind, LootEntry, LootTable};
pub use magic::{Boosts, Card, Fits, Magic, MagicRules, Property, Raises, ThingNames, Unique};
pub use needs::{Moodle, NoSleep, Woke};
pub use pack::{Cell, Cells};
pub use potion::{Belt, Dose, Draught, Effect};
pub use pressure::{Pressure, Region};
pub use quality::QualityRules;
pub use rare::Affix;
pub use remains::NoBurn;
pub use skills::{Rise, Skill, Skills, Standing};
pub use spell::{NoCast, SpellDef, SpellKind, Zone};
pub use stats::{ModKind, Modifier, Stat};
pub use tolling::Tolling;
pub use view::View;
pub use weather::Weather;
pub use world::{Event, Rules, World};
