//! The native game module's entity and client arrays, as the server sees
//! them: what the C's `trap_LocateGameData` passed as `g_entities` and
//! `g_clients` pointers.
//!
//! The arrays have one owner at a time. While the module runs, its `Game`
//! owns them; whenever it calls into the engine in a way that can read or
//! write them (a trace, a link, a botlib call...) and whenever it is idle
//! between the engine's calls, it has lent them: [`put`] hands them to the
//! engine, [`take`] gets them back. The server copies a record out
//! ([`GameMemory::entity`]), changes the copy and copies it back
//! ([`GameMemory::set_entity`]); it never holds a reference into the
//! module's memory. A bytecode module's memory is not lent: the server
//! reads it through the VM's bounds-checked accessors.

use std::any::Any;

use q3types::{playerState_t, sharedEntity_t};

/// The game module's arrays, as the module implements them: copies of the
/// server-visible head of each record (`sharedEntity_t` of a `gentity_t`,
/// the `playerState_t` that begins a `gclient_t`).
pub trait GameMemory: Any {
    /// How many entities the array holds (MAX_GENTITIES)
    fn entity_capacity(&self) -> usize;
    /// How many clients the array holds (MAX_CLIENTS)
    fn client_capacity(&self) -> usize;
    fn entity(&self, n: usize) -> Option<sharedEntity_t>;
    /// Writes entity `n` back; false out of bounds
    fn set_entity(&mut self, n: usize, e: &sharedEntity_t) -> bool;
    fn client(&self, n: usize) -> Option<playerState_t>;
    fn set_client(&mut self, n: usize, p: &playerState_t) -> bool;
    /// For the module to get its own type back from [`take`]
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
    /// A copy of the arrays, for a copy of the engine
    fn boxed_clone(&self) -> Box<dyn GameMemory>;
}

impl Clone for Box<dyn GameMemory> {
    fn clone(&self) -> Self {
        self.boxed_clone()
    }
}

crate::global!(static LENT: Option<Box<dyn GameMemory>> = None;);

/// Lends the arrays to the engine
pub fn put(m: Box<dyn GameMemory>) {
    LENT.with(|l| *l = Some(m));
}

/// Takes the arrays back
pub fn take() -> Option<Box<dyn GameMemory>> {
    LENT.with(|l| l.take())
}

/// Runs `f` on the lent arrays (`None` if the module has them). Not
/// re-entrant: `f` must not call `with`, `put` or `take`.
pub fn with<R>(f: impl FnOnce(Option<&mut dyn GameMemory>) -> R) -> R {
    LENT.with(|l| f(l.as_deref_mut()))
}
