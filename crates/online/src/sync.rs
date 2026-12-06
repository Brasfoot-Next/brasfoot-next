//! How one world follows another: the changes between a base and a world, entity by entity,
//! and inside the three big records (`game`, `job_market`, `mods`) value by value.
//!
//! The host's world is the truth. Every peer keeps a [`Snapshot`] of the last state the host
//! sent (hashes only, so a 60 MB world costs a few hundred kilobytes) and compares its world
//! with it to find what the player changed. The host [`check`]s a peer's changes against its
//! own snapshot: a change made on top of something another player changed in the meantime is
//! a conflict, and the whole change set is refused.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;

use brasfoot_model::world::World;
use ciborium::Value;
use serde::{Deserialize, Serialize};

/// The arenas of the world, in a fixed order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Arena {
    Players,
    Clubs,
    Coaches,
    Stadiums,
    Matches,
    Competitions,
    Stages,
    Countries,
    StateLeagues,
}

pub const ARENAS: [Arena; 9] = [Arena::Players, Arena::Clubs, Arena::Coaches, Arena::Stadiums, Arena::Matches, Arena::Competitions, Arena::Stages, Arena::Countries, Arena::StateLeagues];

/// The records of the world that are not arenas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Part {
    Game,
    JobMarket,
    Mods,
}

pub const PARTS: [Part; 3] = [Part::Game, Part::JobMarket, Part::Mods];

/// Runs `$body` with `$v` bound to the arena's `Vec` and `$ty` usable as its element type.
macro_rules! with_arena {
    ($world:expr, $arena:expr, |$v:ident| $body:expr) => {
        match $arena {
            Arena::Players => { let $v = &$world.players; $body }
            Arena::Clubs => { let $v = &$world.clubs; $body }
            Arena::Coaches => { let $v = &$world.coaches; $body }
            Arena::Stadiums => { let $v = &$world.stadiums; $body }
            Arena::Matches => { let $v = &$world.matches; $body }
            Arena::Competitions => { let $v = &$world.competitions; $body }
            Arena::Stages => { let $v = &$world.stages; $body }
            Arena::Countries => { let $v = &$world.countries; $body }
            Arena::StateLeagues => { let $v = &$world.state_leagues; $body }
        }
    };
}

macro_rules! with_arena_mut {
    ($world:expr, $arena:expr, |$v:ident| $body:expr) => {
        match $arena {
            Arena::Players => { let $v = &mut $world.players; $body }
            Arena::Clubs => { let $v = &mut $world.clubs; $body }
            Arena::Coaches => { let $v = &mut $world.coaches; $body }
            Arena::Stadiums => { let $v = &mut $world.stadiums; $body }
            Arena::Matches => { let $v = &mut $world.matches; $body }
            Arena::Competitions => { let $v = &mut $world.competitions; $body }
            Arena::Stages => { let $v = &mut $world.stages; $body }
            Arena::Countries => { let $v = &mut $world.countries; $body }
            Arena::StateLeagues => { let $v = &mut $world.state_leagues; $body }
        }
    };
}

/// One step into a value: a map's key or a list's index.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    Key(Value),
    Index(u32),
}

/// What changed at a path inside a part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Edit {
    /// The value at the path, which hashed to `base` before.
    Set { base: u64, value: Value },
    /// Items added at the end of the list at the path, which had `base_len` items before.
    /// Others' items added in the meantime stay before these.
    Extend { base_len: u32, items: Vec<Value> },
    /// A key added to the map at the path; another player adding the same key is a conflict.
    Insert { key: Value, value: Value },
    /// A key taken out of the map at the path; its value hashed to `base`.
    Remove { key: Value, base: u64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartChange {
    pub part: Part,
    pub path: Vec<Step>,
    pub edit: Edit,
}

/// An entity as it is now. `base` is the hash it had before; `None` for a new one, which goes at
/// the end of its arena.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntityChange {
    pub arena: Arena,
    pub index: u32,
    pub base: Option<u64>,
    pub bytes: Vec<u8>,
}

/// A set of changes, applied all or nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Changes {
    pub entities: Vec<EntityChange>,
    pub parts: Vec<PartChange>,
    /// Arenas cut back to a length (a refused change that had added entities).
    #[serde(default)]
    pub truncate: Vec<(Arena, u32)>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty() && self.parts.is_empty() && self.truncate.is_empty()
    }
}

/// Why a change set could not be applied or accepted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Conflict {
    /// Someone changed the entity first.
    Entity(Arena, u32),
    /// Someone added entities to the arena first.
    NewEntity(Arena, u32),
    /// Someone changed the value at the path first.
    Part(Part),
    /// The bytes do not make an entity or a part: a bug or another version of the game.
    Malformed(String),
}

impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

/// What a world was: each entity's hash and each part as a value.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    hashes: BTreeMap<Arena, Vec<u64>>,
    parts: BTreeMap<Part, Value>,
}

/// FNV-1a over the CBOR bytes of an entity.
struct Fnv(u64);

impl Write for Fnv {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let mut h = self.0;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        self.0 = h;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

fn hash_of<T: Serialize>(value: &T) -> u64 {
    let mut h = Fnv(FNV_START);
    // writing to the hasher cannot fail; a type that does not serialize hashes as what it wrote
    let _ = ciborium::into_writer(value, &mut h);
    h.0
}

fn bytes_of<T: Serialize>(value: &T) -> Vec<u8> {
    let mut bytes = Vec::new();
    ciborium::into_writer(value, &mut bytes).expect("the world serializes");
    bytes
}

fn mix(a: u64, b: u64) -> u64 {
    let mut h = Fnv(a);
    let _ = h.write(&b.to_le_bytes());
    h.0
}

/// A value's hash, the same whatever the order of a map's keys (a map rebuilt by the edits
/// keeps its keys in another order than the one the world serializes in).
pub fn value_hash(v: &Value) -> u64 {
    match v {
        Value::Integer(i) => mix(1, i128::from(*i) as u64 ^ ((i128::from(*i) >> 64) as u64).rotate_left(17)),
        Value::Bytes(b) => {
            let mut h = Fnv(2);
            let _ = h.write(b);
            h.0
        }
        Value::Float(f) => mix(3, f.to_bits()),
        Value::Text(s) => {
            let mut h = Fnv(4);
            let _ = h.write(s.as_bytes());
            h.0
        }
        Value::Bool(b) => mix(5, *b as u64),
        Value::Null => 6,
        Value::Tag(t, inner) => mix(mix(7, *t), value_hash(inner)),
        Value::Array(items) => items.iter().fold(mix(8, items.len() as u64), |h, item| mix(h, value_hash(item))),
        Value::Map(entries) => {
            let sum = entries.iter().fold(0u64, |s, (k, v)| s.wrapping_add(mix(value_hash(k), value_hash(v))));
            mix(mix(9, entries.len() as u64), sum)
        }
        _ => 10,
    }
}

/// Two values alike, floats by their bits.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Float(x), Value::Float(y)) => x.to_bits() == y.to_bits(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b)),
        (Value::Map(x), Value::Map(y)) => {
            x.len() == y.len() && (x.iter().zip(y).all(|((ka, va), (kb, vb))| same(ka, kb) && same(va, vb)) || {
                let index = key_index(y);
                x.iter().all(|(k, v)| index.get(&key_bytes(k)).is_some_and(|&i| same(v, &y[i].1)))
            })
        }
        (Value::Tag(t, x), Value::Tag(u, y)) => t == u && same(x, y),
        _ => a == b,
    }
}

fn key_bytes(k: &Value) -> Vec<u8> {
    bytes_of(k)
}

fn key_index(entries: &[(Value, Value)]) -> HashMap<Vec<u8>, usize> {
    entries.iter().enumerate().map(|(i, (k, _))| (key_bytes(k), i)).collect()
}

pub fn part_value(world: &World, part: Part) -> Value {
    let v = match part {
        Part::Game => Value::serialized(&world.game),
        Part::JobMarket => Value::serialized(&world.job_market),
        Part::Mods => Value::serialized(&world.mods),
    };
    v.expect("the world serializes")
}

fn set_part(world: &mut World, part: Part, value: &Value) -> Result<(), Conflict> {
    let bad = |e: ciborium::value::Error| Conflict::Malformed(format!("{part:?}: {e}"));
    match part {
        Part::Game => world.game = value.deserialized().map_err(bad)?,
        Part::JobMarket => world.job_market = value.deserialized().map_err(bad)?,
        Part::Mods => world.mods = value.deserialized().map_err(bad)?,
    }
    Ok(())
}

pub fn arena_len(world: &World, arena: Arena) -> usize {
    with_arena!(world, arena, |v| v.len())
}

fn arena_hashes(world: &World, arena: Arena) -> Vec<u64> {
    with_arena!(world, arena, |v| v.iter().map(hash_of).collect())
}

fn entity_hash(world: &World, arena: Arena, index: usize) -> Option<u64> {
    with_arena!(world, arena, |v| v.get(index).map(hash_of))
}

fn entity_bytes(world: &World, arena: Arena, index: usize) -> Option<Vec<u8>> {
    with_arena!(world, arena, |v| v.get(index).map(bytes_of))
}

/// Puts the entity at its place, or at the end of its arena when `index` is its length.
fn put_entity(world: &mut World, arena: Arena, index: usize, bytes: &[u8]) -> Result<(), Conflict> {
    with_arena_mut!(world, arena, |v| {
        let entity = ciborium::from_reader(bytes).map_err(|e| Conflict::Malformed(format!("{arena:?} {index}: {e}")))?;
        if index < v.len() {
            v[index] = entity;
        } else if index == v.len() {
            v.push(entity);
        } else {
            return Err(Conflict::NewEntity(arena, index as u32));
        }
        Ok(())
    })
}

fn truncate_arena(world: &mut World, arena: Arena, len: usize) {
    with_arena_mut!(world, arena, |v| v.truncate(len))
}

impl Snapshot {
    pub fn of(world: &World) -> Self {
        Snapshot {
            hashes: ARENAS.iter().map(|&a| (a, arena_hashes(world, a))).collect(),
            parts: PARTS.iter().map(|&p| (p, part_value(world, p))).collect(),
        }
    }

    pub fn arena_len(&self, arena: Arena) -> usize {
        self.hashes.get(&arena).map_or(0, Vec::len)
    }

    /// One number for the whole state, to compare two worlds.
    pub fn digest(&self) -> u64 {
        let mut h = FNV_START;
        for hashes in self.hashes.values() {
            h = mix(h, hashes.len() as u64);
            for &x in hashes {
                h = mix(h, x);
            }
        }
        for v in self.parts.values() {
            h = mix(h, value_hash(v));
        }
        h
    }

    /// What `world` changed from this snapshot. With `only`, just those entities are looked
    /// at (and every part), for a quick look at a known area.
    pub fn diff(&self, world: &World, only: Option<&[(Arena, u32)]>) -> Changes {
        self.diff_parts(world, only, &PARTS)
    }

    /// [`Self::diff`] looking only at the parts in `parts`.
    pub fn diff_parts(&self, world: &World, only: Option<&[(Arena, u32)]>, parts: &[Part]) -> Changes {
        let mut changes = Changes::default();
        for &arena in &ARENAS {
            let base = self.hashes.get(&arena).map(Vec::as_slice).unwrap_or_default();
            let len = arena_len(world, arena);
            let indexes: Box<dyn Iterator<Item = usize>> = match only {
                Some(only) => Box::new(only.iter().filter(|(a, _)| *a == arena).map(|&(_, i)| i as usize).chain(base.len()..len)),
                None => Box::new(0..len),
            };
            let mut seen = std::collections::BTreeSet::new();
            for i in indexes {
                if i >= len || !seen.insert(i) {
                    continue;
                }
                let Some(now) = entity_hash(world, arena, i) else { continue };
                let base = base.get(i).copied();
                if base == Some(now) {
                    continue;
                }
                let Some(bytes) = entity_bytes(world, arena, i) else { continue };
                changes.entities.push(EntityChange { arena, index: i as u32, base, bytes });
            }
            if len < base.len() {
                changes.truncate.push((arena, len as u32));
            }
        }
        for &part in parts {
            let now = part_value(world, part);
            if let Some(base) = self.parts.get(&part) {
                let mut path = Vec::new();
                diff_value(part, base, &now, &mut path, &mut changes.parts);
            }
        }
        changes
    }

    /// Whether `changes`, made on top of an older state, still fit this one.
    pub fn check(&self, changes: &Changes) -> Result<(), Conflict> {
        let mut added: BTreeMap<Arena, usize> = BTreeMap::new();
        for e in &changes.entities {
            let hashes = self.hashes.get(&e.arena).map(Vec::as_slice).unwrap_or_default();
            match e.base {
                Some(base) => {
                    if hashes.get(e.index as usize) != Some(&base) {
                        return Err(Conflict::Entity(e.arena, e.index));
                    }
                }
                None => {
                    let next = added.entry(e.arena).or_insert(hashes.len());
                    if e.index as usize != *next {
                        return Err(Conflict::NewEntity(e.arena, e.index));
                    }
                    *next += 1;
                }
            }
        }
        if !changes.truncate.is_empty() {
            // only the host cuts arenas back
            return Err(Conflict::Malformed("truncate".into()));
        }
        for c in &changes.parts {
            let root = self.parts.get(&c.part).ok_or(Conflict::Part(c.part))?;
            let at = value_at(root, &c.path).ok_or(Conflict::Part(c.part))?;
            let fits = match &c.edit {
                Edit::Set { base, .. } => value_hash(at) == *base,
                Edit::Extend { base_len, .. } => matches!(at, Value::Array(items) if items.len() >= *base_len as usize),
                Edit::Insert { key, .. } => matches!(at, Value::Map(entries) if !entries.iter().any(|(k, _)| same(k, key))),
                Edit::Remove { key, base } => matches!(at, Value::Map(entries) if entries.iter().any(|(k, v)| same(k, key) && value_hash(v) == *base)),
            };
            if !fits {
                return Err(Conflict::Part(c.part));
            }
        }
        Ok(())
    }

    /// The snapshot after `changes`, which the world got too.
    pub fn commit(&mut self, changes: &Changes) -> Result<(), Conflict> {
        for e in &changes.entities {
            let hashes = self.hashes.entry(e.arena).or_default();
            let mut h = Fnv(FNV_START);
            let _ = h.write(&e.bytes);
            let i = e.index as usize;
            if i < hashes.len() {
                hashes[i] = h.0;
            } else if i == hashes.len() {
                hashes.push(h.0);
            } else {
                return Err(Conflict::NewEntity(e.arena, e.index));
            }
        }
        for &(arena, len) in &changes.truncate {
            self.hashes.entry(arena).or_default().truncate(len as usize);
        }
        for c in &changes.parts {
            let root = self.parts.get_mut(&c.part).ok_or(Conflict::Part(c.part))?;
            apply_edit(root, &c.path, &c.edit).ok_or(Conflict::Part(c.part))?;
        }
        Ok(())
    }

    /// What the host has now for everything `changes` touched: sent back with a refused change
    /// set, so that the player's world forgets it.
    pub fn restore(&self, world: &World, changes: &Changes) -> Changes {
        let mut out = Changes::default();
        let mut entities = std::collections::BTreeSet::new();
        for e in &changes.entities {
            if e.base.is_some() {
                entities.insert((e.arena, e.index));
            }
        }
        for (arena, index) in entities {
            if let Some(bytes) = entity_bytes(world, arena, index as usize) {
                out.entities.push(EntityChange { arena, index, base: None, bytes });
            }
        }
        for &arena in &ARENAS {
            if changes.entities.iter().any(|e| e.arena == arena && e.base.is_none()) {
                out.truncate.push((arena, self.arena_len(arena) as u32));
            }
        }
        for c in &changes.parts {
            let Some(root) = self.parts.get(&c.part) else { continue };
            // the whole value at the path, as the host has it
            let mut path = c.path.clone();
            let value = loop {
                if let Some(v) = value_at(root, &path) {
                    break Some(v.clone());
                }
                if path.pop().is_none() {
                    break None;
                }
            };
            if let Some(value) = value {
                out.parts.push(PartChange { part: c.part, path, edit: Edit::Set { base: 0, value } });
            }
        }
        out
    }
}

fn diff_value(part: Part, base: &Value, now: &Value, path: &mut Vec<Step>, out: &mut Vec<PartChange>) {
    if same(base, now) {
        return;
    }
    match (base, now) {
        (Value::Map(b), Value::Map(n)) => {
            let index = key_index(b);
            let mut seen = vec![false; b.len()];
            for (k, v) in n {
                match index.get(&key_bytes(k)) {
                    Some(&i) => {
                        seen[i] = true;
                        path.push(Step::Key(k.clone()));
                        diff_value(part, &b[i].1, v, path, out);
                        path.pop();
                    }
                    None => out.push(PartChange { part, path: path.clone(), edit: Edit::Insert { key: k.clone(), value: v.clone() } }),
                }
            }
            for (i, (k, v)) in b.iter().enumerate() {
                if !seen[i] {
                    out.push(PartChange { part, path: path.clone(), edit: Edit::Remove { key: k.clone(), base: value_hash(v) } });
                }
            }
        }
        (Value::Array(b), Value::Array(n)) if n.len() >= b.len() => {
            for (i, (x, y)) in b.iter().zip(n).enumerate() {
                path.push(Step::Index(i as u32));
                diff_value(part, x, y, path, out);
                path.pop();
            }
            if n.len() > b.len() {
                out.push(PartChange { part, path: path.clone(), edit: Edit::Extend { base_len: b.len() as u32, items: n[b.len()..].to_vec() } });
            }
        }
        _ => out.push(PartChange { part, path: path.clone(), edit: Edit::Set { base: value_hash(base), value: now.clone() } }),
    }
}

fn value_at<'a>(root: &'a Value, path: &[Step]) -> Option<&'a Value> {
    let mut v = root;
    for step in path {
        v = match (v, step) {
            (Value::Map(entries), Step::Key(k)) => &entries.iter().find(|(key, _)| same(key, k))?.1,
            (Value::Array(items), Step::Index(i)) => items.get(*i as usize)?,
            _ => return None,
        };
    }
    Some(v)
}

fn value_at_mut<'a>(root: &'a mut Value, path: &[Step]) -> Option<&'a mut Value> {
    let mut v = root;
    for step in path {
        v = match (v, step) {
            (Value::Map(entries), Step::Key(k)) => &mut entries.iter_mut().find(|(key, _)| same(key, k))?.1,
            (Value::Array(items), Step::Index(i)) => items.get_mut(*i as usize)?,
            _ => return None,
        };
    }
    Some(v)
}

/// The edit applied on `root`; `None` when the path is not there.
fn apply_edit(root: &mut Value, path: &[Step], edit: &Edit) -> Option<()> {
    let at = value_at_mut(root, path)?;
    match edit {
        Edit::Set { value, .. } => *at = value.clone(),
        Edit::Extend { items, .. } => match at {
            Value::Array(list) => list.extend(items.iter().cloned()),
            _ => return None,
        },
        Edit::Insert { key, value } => match at {
            Value::Map(entries) => match entries.iter_mut().find(|(k, _)| same(k, key)) {
                Some(entry) => entry.1 = value.clone(),
                None => entries.push((key.clone(), value.clone())),
            },
            _ => return None,
        },
        Edit::Remove { key, .. } => match at {
            Value::Map(entries) => entries.retain(|(k, _)| !same(k, key)),
            _ => return None,
        },
    }
    Some(())
}

/// Applies `changes` to `world`: the entities replaced or added, the parts edited.
pub fn apply(world: &mut World, changes: &Changes) -> Result<(), Conflict> {
    for e in &changes.entities {
        put_entity(world, e.arena, e.index as usize, &e.bytes)?;
    }
    for &(arena, len) in &changes.truncate {
        truncate_arena(world, arena, len as usize);
    }
    let mut touched: BTreeMap<Part, Value> = BTreeMap::new();
    for c in &changes.parts {
        let root = touched.entry(c.part).or_insert_with(|| part_value(world, c.part));
        apply_edit(root, &c.path, &c.edit).ok_or(Conflict::Part(c.part))?;
    }
    for (part, value) in &touched {
        set_part(world, *part, value)?;
    }
    Ok(())
}

/// Applies the host's `changes` to a world that has edits of its own not sent yet (`pending`,
/// its diff from the snapshot before `changes`): the host's win where both touched the same
/// thing, and the player's other edits stay. Items the player added to a list go after the
/// ones the host added.
pub fn rebase(world: &mut World, changes: &Changes, pending: &Changes, in_flight: Option<&Changes>) -> Result<(), Conflict> {
    let touches = |c: &PartChange| changes.parts.iter().any(|h| h.part == c.part && (h.path.starts_with(&c.path) || c.path.starts_with(&h.path)));
    let extends: Vec<&PartChange> = pending.parts.iter().filter(|c| matches!(c.edit, Edit::Extend { .. }) && touches(c)).collect();
    // the lists both extended go back to their base length, so that the host's items come
    // first
    let mut roots: BTreeMap<Part, Value> = BTreeMap::new();
    for c in &extends {
        let Edit::Extend { base_len, .. } = c.edit else { continue };
        let root = roots.entry(c.part).or_insert_with(|| part_value(world, c.part));
        if let Some(Value::Array(list)) = value_at_mut(root, &c.path) {
            list.truncate(base_len as usize);
        }
    }
    for (part, value) in &roots {
        set_part(world, *part, value)?;
    }
    apply(world, changes)?;
    // and the player's items again, at the new end of each list. The ones of the change set
    // the host has not answered yet are left out: they come back with his answer.
    let sent = |c: &PartChange, item: &Value| {
        in_flight.is_some_and(|f| f.parts.iter().any(|x| x.part == c.part && x.path == c.path && matches!(&x.edit, Edit::Extend { items, .. } if items.iter().any(|i| same(i, item)))))
    };
    let mut roots: BTreeMap<Part, Value> = BTreeMap::new();
    for c in &extends {
        let Edit::Extend { items, .. } = &c.edit else { continue };
        let items: Vec<Value> = items.iter().filter(|i| !sent(c, i)).cloned().collect();
        if items.is_empty() {
            continue;
        }
        let root = roots.entry(c.part).or_insert_with(|| part_value(world, c.part));
        // dropped where the host replaced the list's parent
        let _ = apply_edit(root, &c.path, &Edit::Extend { base_len: 0, items });
    }
    for (part, value) in &roots {
        set_part(world, *part, value)?;
    }
    Ok(())
}

/// Plain CBOR.
pub fn to_cbor<T: Serialize>(value: &T) -> Vec<u8> {
    bytes_of(value)
}

pub fn from_cbor<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    ciborium::from_reader(bytes).map_err(|e| e.to_string())
}

/// Compressed CBOR, what goes over the wire.
pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    let bytes = bytes_of(value);
    zstd::encode_all(&bytes[..], 3).expect("compressing in memory")
}

pub fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let raw = zstd::decode_all(bytes).map_err(|e| e.to_string())?;
    ciborium::from_reader(&raw[..]).map_err(|e| e.to_string())
}

/// The world's hash for one entity (tests and checks).
pub fn hash_entity(world: &World, arena: Arena, index: usize) -> Option<u64> {
    entity_hash(world, arena, index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use brasfoot_model::saved::{Club, Player, Transfer};

    /// A made-up world: two clubs, four players.
    fn world() -> World {
        let mut w = World::default();
        for name in ["Vila Serena", "Porto Alto"] {
            w.clubs.push(Club { name: name.into(), cash: 1_000, ..Default::default() });
        }
        for name in ["Tico Amaral", "Juca Bento", "Lino Prado", "Duda Faria"] {
            w.players.push(Player { name: name.into(), ..Default::default() });
        }
        w
    }

    fn transfer(day: i32) -> Transfer {
        Transfer { day, ..Default::default() }
    }

    #[test]
    fn an_unchanged_world_has_no_changes() {
        let w = world();
        assert!(Snapshot::of(&w).diff(&w, None).is_empty());
    }

    #[test]
    fn a_changed_entity_and_a_new_list_item_reach_the_other_world() {
        let base = world();
        let snapshot = Snapshot::of(&base);
        let mut mine = base.clone();
        mine.clubs[1].cash = 500;
        mine.game.transfers.push(transfer(3));
        mine.players.push(Player { name: "Beto Sales".into(), ..Default::default() });
        let changes = snapshot.diff(&mine, None);
        assert_eq!(changes.entities.len(), 2);
        snapshot.check(&changes).unwrap();
        let mut theirs = base.clone();
        apply(&mut theirs, &changes).unwrap();
        assert_eq!(theirs, mine);
        let mut after = snapshot.clone();
        after.commit(&changes).unwrap();
        assert_eq!(after.digest(), Snapshot::of(&mine).digest());
        assert!(after.diff(&mine, None).is_empty());
    }

    #[test]
    fn changing_what_another_player_changed_first_is_a_conflict() {
        let base = world();
        let mut host = Snapshot::of(&base);
        let mut a = base.clone();
        a.clubs[0].cash = 10;
        let mut b = base.clone();
        b.clubs[0].cash = 20;
        let first = host.diff(&a, None);
        let second = host.diff(&b, None);
        host.check(&first).unwrap();
        host.commit(&first).unwrap();
        assert_eq!(host.check(&second), Err(Conflict::Entity(Arena::Clubs, 0)));
    }

    #[test]
    fn two_players_adding_to_the_same_list_both_stay() {
        let base = world();
        let mut host_world = base.clone();
        let mut host = Snapshot::of(&base);
        let mut a = base.clone();
        a.game.transfers.push(transfer(1));
        let mut b = base.clone();
        b.game.transfers.push(transfer(2));
        let from_a = host.diff(&a, None);
        let from_b = host.diff(&b, None);
        for changes in [&from_a, &from_b] {
            host.check(changes).unwrap();
            apply(&mut host_world, changes).unwrap();
            host.commit(changes).unwrap();
        }
        let days: Vec<i32> = host_world.game.transfers.iter().map(|t| t.day).collect();
        assert_eq!(days, [1, 2]);
    }

    #[test]
    fn two_players_adding_entities_at_once_is_a_conflict() {
        let base = world();
        let mut host = Snapshot::of(&base);
        let mut a = base.clone();
        a.players.push(Player { name: "Beto Sales".into(), ..Default::default() });
        let mut b = base.clone();
        b.players.push(Player { name: "Caio Rocha".into(), ..Default::default() });
        let from_a = host.diff(&a, None);
        let from_b = host.diff(&b, None);
        host.commit(&from_a).unwrap();
        assert_eq!(host.check(&from_b), Err(Conflict::NewEntity(Arena::Players, 4)));
    }

    #[test]
    fn the_hosts_changes_keep_the_players_own_edits() {
        let base = world();
        let snapshot = Snapshot::of(&base);
        // the host: a club's cash and a transfer
        let mut host = base.clone();
        host.clubs[0].cash = 7;
        host.game.transfers.push(transfer(1));
        let from_host = snapshot.diff(&host, None);
        // the player: another club's cash and a transfer of his own, not sent yet
        let mut mine = base.clone();
        mine.clubs[1].cash = 9;
        mine.game.transfers.push(transfer(2));
        let pending = snapshot.diff(&mine, None);
        rebase(&mut mine, &from_host, &pending, None).unwrap();
        assert_eq!(mine.clubs[0].cash, 7);
        assert_eq!(mine.clubs[1].cash, 9);
        assert_eq!(mine.game.transfers.iter().map(|t| t.day).collect::<Vec<_>>(), [1, 2]);
        // and what is left to send is just the player's part
        let mut after = snapshot.clone();
        after.commit(&from_host).unwrap();
        let left = after.diff(&mine, None);
        assert_eq!(left.entities.len(), 1);
        assert_eq!(left.parts.len(), 1);
        after.check(&left).unwrap();
    }

    #[test]
    fn a_refused_change_is_undone_with_what_the_host_sends_back() {
        let base = world();
        let mut snapshot = Snapshot::of(&base);
        let mut host = base.clone();
        host.clubs[0].cash = 7;
        let from_host = snapshot.diff(&host, None);
        snapshot.commit(&from_host).unwrap();
        // the player changed the same club and added a player before he heard of the host's
        let mut mine = base.clone();
        mine.clubs[0].cash = 9;
        mine.players.push(Player { name: "Beto Sales".into(), ..Default::default() });
        mine.game.transfers.push(transfer(2));
        let refused = Snapshot::of(&base).diff(&mine, None);
        assert!(snapshot.check(&refused).is_err());
        let back = snapshot.restore(&host, &refused);
        apply(&mut mine, &from_host).unwrap();
        apply(&mut mine, &back).unwrap();
        assert_eq!(mine, host);
    }

    #[test]
    fn a_map_keeps_its_hash_whatever_the_order_of_its_keys() {
        let a = Value::Map(vec![(Value::Text("x".into()), Value::Integer(1.into())), (Value::Text("y".into()), Value::Integer(2.into()))]);
        let b = Value::Map(vec![(Value::Text("y".into()), Value::Integer(2.into())), (Value::Text("x".into()), Value::Integer(1.into()))]);
        assert_eq!(value_hash(&a), value_hash(&b));
        assert!(same(&a, &b));
    }

    #[test]
    fn changes_survive_the_wire() {
        let base = world();
        let mut mine = base.clone();
        mine.clubs[0].name = "Vila Nova Serena".into();
        let changes = Snapshot::of(&base).diff(&mine, None);
        let back: Changes = decode(&encode(&changes)).unwrap();
        assert_eq!(back, changes);
    }
}
