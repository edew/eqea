//! The engine as a value: every piece of engine state at rest in one
//! [`Engine`], lent to the thread that runs it.
//!
//! The state is declared where it is used, as a [`Global`](crate::global::Global)
//! (a subsystem's struct) or a [`LocalI32`](crate::local::LocalI32) or
//! [`LocalBool`](crate::local::LocalBool) (a counter or flag), and reached
//! through the thread's cell as before. What `Engine::run` does is move it:
//!
//! - on entry, whatever the thread's cells hold goes aside (an engine that
//!   was running here, or the bare thread's own), and the engine's states
//!   are put into the cells;
//! - the closure runs, building any state it touches for the first time
//!   from its initial value;
//! - on exit, every cell that holds state gives it back to the engine, and
//!   the cells hold what they held before.
//!
//! So between two `run`s the engine is an ordinary owned value (nothing of
//! it is in a thread-local), a thread can run several engines in turn, and
//! each engine's state is exactly what it has done itself.
//!
//! A cell registers itself with the thread the first time it holds state
//! (a [`Lend`] in the thread's list), so nothing enumerates the states:
//! a new `global!` is part of the engine from its first use.

use core::any::Any;
use core::cell::{Cell, RefCell};

/// What a cell gave up
pub enum Took {
    /// it never held a state on this thread
    Absent,
    State(Box<dyn Any>),
    /// a guard is live on it: it cannot be moved now
    Entered,
}

/// A cell of engine state that [`Engine::run`] can move: implemented by
/// `Global<T>`, `LocalI32` and `LocalBool`.
pub trait Lend {
    /// Names the cell, the same on every thread (the address of its
    /// thread-local), so an engine's states find their cells again
    fn key(&self) -> usize;
    /// Takes the state out, leaving the cell as if never used
    fn take(&self) -> Took;
    /// Puts a state taken from this cell into it (the cell is empty)
    fn put(&self, state: Box<dyn Any>);
    /// The same cell, for the thread's list
    fn boxed(&self) -> Box<dyn Lend>;
}

thread_local! {
    /// the cells of this thread that hold state
    static REGISTRY: RefCell<Vec<Box<dyn Lend>>> = const { RefCell::new(Vec::new()) };
    static RUNNING: Cell<u32> = const { Cell::new(0) };
}

/// A cell has just come to hold a state on this thread
pub fn register(cell: Box<dyn Lend>) {
    // None while the thread's storage is being destroyed: nothing to lend
    let _ = REGISTRY.try_with(|r| r.borrow_mut().push(cell));
}

struct Entry {
    cell: Box<dyn Lend>,
    state: Box<dyn Any>,
}

/// Takes every state off this thread's cells. `Err(n)`: `n` cells could not
/// give theirs up because a guard on them is live (the rest were taken).
fn take_all() -> (Vec<Entry>, usize) {
    let cells = REGISTRY.with(|r| std::mem::take(&mut *r.borrow_mut()));
    let mut entries = Vec::with_capacity(cells.len());
    let mut stuck = 0;
    for cell in cells {
        match cell.take() {
            Took::State(state) => entries.push(Entry { cell, state }),
            Took::Absent => {}
            Took::Entered => {
                stuck += 1;
                // still the thread's: it registers again
                register(cell);
            }
        }
    }
    (entries, stuck)
}

fn put_all(entries: Vec<Entry>) {
    for Entry { cell, state } in entries {
        cell.put(state);
        register(cell);
    }
}

/// One engine's state, at rest: every `Global`, counter and flag it has
/// built, by cell. A new engine is empty and builds each from its initial
/// value on first use.
#[derive(Default)]
pub struct Engine {
    entries: Vec<Entry>,
}

/// Puts the thread back as it was when the engine is done, or unwinds
struct Running<'a> {
    engine: &'a mut Engine,
    aside: Vec<Entry>,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let (entries, stuck) = take_all();
        self.engine.entries = entries;
        put_all(std::mem::take(&mut self.aside));
        RUNNING.with(|r| r.set(r.get() - 1));
        if stuck > 0 && !std::thread::panicking() {
            panic!("an engine's run ended with {stuck} of its states entered");
        }
    }
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    /// Runs `f` as this engine: its states are the thread's for the
    /// duration, and are the engine's again when it returns or unwinds. Runs
    /// of other engines on this thread may come before and after, not
    /// inside.
    pub fn run<R>(&mut self, f: impl FnOnce() -> R) -> R {
        assert!(RUNNING.with(|r| r.get()) == 0, "an engine runs inside another's run");
        let (aside, stuck) = take_all();
        assert!(stuck == 0, "an engine's run starts with {stuck} states entered");
        RUNNING.with(|r| r.set(r.get() + 1));
        put_all(std::mem::take(&mut self.entries));
        let _running = Running { engine: self, aside };
        f()
    }

    /// How many states the engine holds at rest
    pub fn states(&self) -> usize {
        self.entries.len()
    }

    /// Whether the engine holds the state of `cell`
    pub fn holds(&self, cell: &dyn Lend) -> bool {
        self.entries.iter().any(|e| e.cell.key() == cell.key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::LocalI32;
    use std::sync::atomic::Ordering::Relaxed;

    static COUNT: LocalI32 = crate::local_i32!(7);

    crate::global!(
        static LOG: Vec<i32> = Vec::new();
    );

    fn step(n: i32) {
        COUNT.fetch_add(n, Relaxed);
        LOG.enter().push(COUNT.load(Relaxed));
    }

    #[test]
    fn engines_take_turns_on_a_thread() {
        let (mut a, mut b) = (Engine::new(), Engine::new());
        // the bare thread's own state is aside while an engine runs
        step(100);
        a.run(|| step(1));
        b.run(|| step(10));
        a.run(|| step(1));
        b.run(|| step(10));
        assert_eq!(a.run(|| (COUNT.load(Relaxed), LOG.enter().clone())), (9, vec![8, 9]));
        assert_eq!(b.run(|| (COUNT.load(Relaxed), LOG.enter().clone())), (27, vec![17, 27]));
        assert_eq!((COUNT.load(Relaxed), LOG.enter().clone()), (107, vec![107]));
        assert_eq!(a.states(), 2);
    }

    #[test]
    fn a_run_that_unwinds_keeps_its_state() {
        let mut e = Engine::new();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            e.run(|| {
                step(1);
                let _g = LOG.enter();
                panic!("inside");
            })
        }));
        assert!(r.is_err());
        assert_eq!(e.run(|| LOG.enter().clone()), vec![8]);
    }
}
