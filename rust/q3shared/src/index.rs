//! Indices that stand in for the C's pointers into a module's own state.
//!
//! [`Idx`] is one link (`cg.snap`, a weapon's item, a cursor's item); it is
//! the index + 1, so a state that starts all zero links to nothing, as the
//! C's NULL pointers did. [`ListPool`] is the C's intrusive doubly linked
//! list with a sentinel node plus a free list (cgame's local entities and
//! mark polys), kept as links between slot numbers beside the slots.

/// An index into one of the state's own arrays, or none (all zero).
#[repr(transparent)]
#[derive(Copy, Clone, PartialEq, Eq, Default, Debug)]
pub struct Idx(u32);

impl Idx {
    pub const NONE: Idx = Idx(0);

    #[inline]
    pub const fn some(i: usize) -> Idx {
        Idx(i as u32 + 1)
    }

    /// `Idx::some(i)` for `i >= 0`, NONE for a negative `i` (the C's -1).
    #[inline]
    pub const fn from_c(i: i32) -> Idx {
        if i < 0 {
            Idx::NONE
        } else {
            Idx::some(i as usize)
        }
    }

    #[inline]
    pub const fn get(self) -> Option<usize> {
        if self.0 == 0 {
            None
        } else {
            Some(self.0 as usize - 1)
        }
    }

    #[inline]
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn is_some(self) -> bool {
        self.0 != 0
    }
}

const NIL: u16 = u16::MAX;

/// N slots, each either on the active list (newest first) or on the free
/// list. Allocation takes the head of the free list and puts it at the
/// front of the active list, as CG_AllocLocalEntity and CG_AllocMark did.
#[derive(Copy, Clone)]
pub struct ListPool<const N: usize> {
    /// towards the oldest, NIL past it
    older: [u16; N],
    /// towards the newest, NIL past it
    newer: [u16; N],
    live: [bool; N],
    newest: u16,
    oldest: u16,
    free: u16,
}

impl<const N: usize> ListPool<N> {
    /// Every slot free, slot 0 first, as the C's init threaded them.
    pub const fn new() -> Self {
        assert!(N < NIL as usize);
        let mut older = [NIL; N];
        let mut i = 0;
        while i + 1 < N {
            older[i] = (i + 1) as u16;
            i += 1;
        }
        ListPool {
            older,
            newer: [NIL; N],
            live: [false; N],
            newest: NIL,
            oldest: NIL,
            free: if N == 0 { NIL } else { 0 },
        }
    }

    fn opt(i: u16) -> Option<usize> {
        if i == NIL {
            None
        } else {
            Some(i as usize)
        }
    }

    pub fn newest(&self) -> Option<usize> {
        Self::opt(self.newest)
    }

    pub fn oldest(&self) -> Option<usize> {
        Self::opt(self.oldest)
    }

    /// The next active slot after `i` towards the oldest.
    pub fn older(&self, i: usize) -> Option<usize> {
        Self::opt(self.older[i])
    }

    /// The next active slot after `i` towards the newest.
    pub fn newer(&self, i: usize) -> Option<usize> {
        Self::opt(self.newer[i])
    }

    pub fn is_live(&self, i: usize) -> bool {
        self.live[i]
    }

    pub fn has_free(&self) -> bool {
        self.free != NIL
    }

    /// A free slot, now the newest active one; None if every slot is active.
    pub fn alloc(&mut self) -> Option<usize> {
        let i = Self::opt(self.free)?;
        self.free = self.older[i];
        self.live[i] = true;
        self.newer[i] = NIL;
        self.older[i] = self.newest;
        match Self::opt(self.newest) {
            Some(n) => self.newer[n] = i as u16,
            None => self.oldest = i as u16,
        }
        self.newest = i as u16;
        Some(i)
    }

    /// Takes active slot `i` off the active list onto the free list.
    pub fn free(&mut self, i: usize) {
        assert!(self.live[i], "ListPool::free: not active");
        let (o, n) = (self.older[i], self.newer[i]);
        match Self::opt(o) {
            Some(o) => self.newer[o] = n,
            None => self.oldest = n,
        }
        match Self::opt(n) {
            Some(n) => self.older[n] = o,
            None => self.newest = o,
        }
        self.live[i] = false;
        self.newer[i] = NIL;
        self.older[i] = self.free;
        self.free = i as u16;
    }
}

impl<const N: usize> Default for ListPool<N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_free_order() {
        let mut p = ListPool::<3>::new();
        assert_eq!(p.alloc(), Some(0));
        assert_eq!(p.alloc(), Some(1));
        assert_eq!(p.alloc(), Some(2));
        assert_eq!(p.alloc(), None);
        assert_eq!((p.newest(), p.oldest()), (Some(2), Some(0)));
        p.free(1);
        assert_eq!(p.older(2), Some(0));
        assert_eq!(p.newer(0), Some(2));
        assert_eq!(p.alloc(), Some(1));
        assert_eq!(p.newest(), Some(1));
        p.free(0);
        p.free(1);
        p.free(2);
        assert_eq!((p.newest(), p.oldest()), (None, None));
        assert_eq!(p.alloc(), Some(2));
        assert_eq!(Idx::some(4).get(), Some(4));
        assert!(Idx::from_c(-1).is_none());
    }
}

impl q3zero::Zeroed for Idx {
    const ZERO: Self = Idx::NONE;
}

impl<const N: usize> q3zero::Zeroed for ListPool<N> {
    const ZERO: Self = ListPool { older: [0; N], newer: [0; N], live: [false; N], newest: 0, oldest: 0, free: 0 };
}
