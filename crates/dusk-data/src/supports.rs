//! `data/supports.toml`: the support shards' supports (the core's `support.rs`): what each does
//! to the spell it's set in, and the spells it supports, by their tags.

use std::path::Path;

use dusk_core::{SupportDef, Tag};
use serde::Deserialize;

use crate::{DataError, check_unique, fail, read};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SupportsFile {
    #[serde(default)]
    support: Vec<SupportFile>,
}

/// A support, in a designer's units: shares for harm, cost, words, noise and light (0.2 a fifth
/// more, -0.2 a fifth less), tiles for reach, a count of leaps.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SupportFile {
    id: String,
    name: String,
    line: String,
    /// The spells it supports: spell, projectile, area, zone, harm, fire, cold or lightning.
    tags: Vec<String>,
    #[serde(default)]
    harm: f64,
    #[serde(default)]
    area: i32,
    #[serde(default)]
    leaps: u8,
    #[serde(default)]
    cost: f64,
    #[serde(default)]
    cast: f64,
    #[serde(default)]
    noise: f64,
    #[serde(default)]
    light: f64,
}

/// The supports in `supports.toml` (left out: none).
pub(crate) fn load(dir: &Path) -> Result<Vec<SupportDef>, DataError> {
    let file = dir.join("supports.toml");
    if !file.exists() {
        return Ok(Vec::new());
    }
    let parsed: SupportsFile = read(&file)?;
    check_unique(&file, "support", parsed.support.iter().map(|s| &s.id))?;
    let mut out = Vec::new();
    for s in &parsed.support {
        let bad = |m: &str| fail(&file, format!("support {:?}: {m}", s.id));
        let mut tags = Vec::new();
        for t in &s.tags {
            tags.push(Tag::from_id(t).ok_or_else(|| {
                bad("tags are spell, projectile, area, zone, harm, fire, cold or lightning")
            })?);
        }
        let shares = [s.harm, s.cost, s.cast, s.noise, s.light];
        if tags.is_empty()
            || shares.iter().any(|x| !(-1.0..=2.0).contains(x))
            || !(-3..=3).contains(&s.area)
            || s.leaps > 3
        {
            return Err(bad(
                "it supports some tags; its shares are -1 to 2, its reach -3 to 3 tiles, its \
                 leaps up to 3",
            ));
        }
        let does = shares.iter().any(|&x| x != 0.0) || s.area != 0 || s.leaps > 0;
        if !does {
            return Err(bad("it does nothing to the spell it's in"));
        }
        let per = |x: f64| (x * 1000.0).round() as i32;
        out.push(SupportDef {
            id: s.id.clone(),
            name: s.name.clone(),
            line: s.line.clone(),
            tags,
            harm: per(s.harm),
            area: s.area,
            leaps: s.leaps,
            cost: per(s.cost),
            cast: per(s.cast),
            noise: per(s.noise),
            light: per(s.light),
        });
    }
    Ok(out)
}
