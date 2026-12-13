//! [`Shared`]: a `Vec` that a copy of the engine shares with the engine
//! until one of them changes it.
//!
//! A snapshot of the engine copies every state. The big tables a map loads
//! (the collision map's nodes, the bot library's AAS lumps, the renderer's
//! surfaces) are written when the map loads and read from then on, so a
//! copy that holds the same table, not one of its own, costs a pointer.
//! `Shared<T>` reads as a `Vec<T>`; the first write through it, in the engine
//! or in a copy, makes a table of its own then (`Arc::make_mut`), so what
//! one holds is never what another changes.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// A `Vec<T>` whose clones share their elements until one is written
#[derive(Debug)]
pub struct Shared<T>(Arc<Vec<T>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(Arc::clone(&self.0))
    }
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Shared(Arc::new(Vec::new()))
    }
}

impl<T> From<Vec<T>> for Shared<T> {
    fn from(v: Vec<T>) -> Self {
        Shared(Arc::new(v))
    }
}

impl<T> FromIterator<T> for Shared<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Shared(Arc::new(iter.into_iter().collect()))
    }
}

impl<T> Deref for Shared<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        Arc::make_mut(&mut self.0)
    }
}

impl<'a, T> IntoIterator for &'a Shared<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<T> Shared<T> {
    /// Whether this and `other` are the same table (nothing was written
    /// since one was copied from the other)
    pub fn shares_with(&self, other: &Shared<T>) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_shares_until_written() {
        let mut a: Shared<i32> = vec![1, 2, 3].into();
        let b = a.clone();
        assert!(a.shares_with(&b));
        a[1] = 20;
        assert!(!a.shares_with(&b));
        assert_eq!((a.as_slice(), b.as_slice()), (&[1, 20, 3][..], &[1, 2, 3][..]));
        let c = a.clone();
        a.push(4);
        assert_eq!((c.len(), a.len()), (3, 4));
    }
}
