//! Not in the game: a lookup by id over a list kept in its original order (the mod's
//! `LinkedHashMap`s are lists here, to keep their order in the save). The lists have one entry
//! per club, and a linear search on every call made the transfer windows take seconds a day.
//!
//! The index is rebuilt when the list changed under it: a different length, a different last
//! entry, or an entry that no longer has the id it was found under. Entries are added, removed
//! or reordered, never given another id in place. It is never saved and never makes two states
//! differ.

use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct IdIndex(Mutex<Built>);

#[derive(Default)]
struct Built {
    /// The list's length and last id when the map was built.
    len: usize,
    last: Option<i32>,
    positions: HashMap<i32, usize>,
}

impl IdIndex {
    /// The position of the first entry with this id, as `iter().position(..)` gives it.
    pub fn find(&self, len: usize, id: i32, id_at: impl Fn(usize) -> i32) -> Option<usize> {
        let mut built = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let last = len.checked_sub(1).map(&id_at);
        if built.len == len && built.last == last {
            match built.positions.get(&id) {
                Some(&i) if i < len && id_at(i) == id => return Some(i),
                None => return None,
                Some(_) => {}
            }
        }
        built.positions.clear();
        for i in 0..len {
            built.positions.entry(id_at(i)).or_insert(i);
        }
        built.len = len;
        built.last = last;
        built.positions.get(&id).copied()
    }
}

impl Clone for IdIndex {
    fn clone(&self) -> Self {
        IdIndex::default()
    }
}

impl PartialEq for IdIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for IdIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IdIndex")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_like_a_linear_search_as_the_list_changes() {
        let index = IdIndex::default();
        let mut list = vec![7, 3, 9, 3];
        let linear = |list: &[i32], id: i32| list.iter().position(|&x| x == id);
        for id in [7, 3, 9, 4] {
            assert_eq!(index.find(list.len(), id, |i| list[i]), linear(&list, id));
        }
        list.push(4);
        assert_eq!(index.find(list.len(), 4, |i| list[i]), Some(4));
        list.remove(0);
        for id in [7, 3, 9, 4] {
            assert_eq!(index.find(list.len(), id, |i| list[i]), linear(&list, id));
        }
    }
}
