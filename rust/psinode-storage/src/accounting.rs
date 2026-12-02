//! The cancellation points of storage calls (C++ `CpuAccounting.hpp`, the
//! part `psitriStorage.cpp` and `usePsitri.cpp` use).
//!
//! Every storage call is a point where an exhausted budget stops its caller:
//! the C++ calls `accounting::check()` there, which throws
//! `accounting::Cancelled`. The watchdog and the request contexts that drive
//! it are a later task; what is here is the seam: a per-thread check that the
//! storage and database layers call at the places the C++ does, and that does
//! nothing until someone installs one with [`Scope`].
//!
//! Not here: `accounting::Publication` (which holds a cancellation back until
//! a publication that has begun is finished). Nothing publishes under a
//! budget yet; the places are marked in the code.

use std::cell::RefCell;
use std::rc::Rc;

/// C++ `accounting::Cancelled`: the caller's budget is used up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cancelled(pub String);

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Cancelled {}

type Check = Rc<dyn Fn() -> Result<(), Cancelled>>;

thread_local! {
    static CURRENT: RefCell<Option<Check>> = const { RefCell::new(None) };
}

/// C++ `accounting::check()`: fails if the calling thread's request has been
/// cancelled. Without a [`Scope`] it never fails.
pub fn check() -> Result<(), Cancelled> {
    let current = CURRENT.with(|c| c.borrow().clone());
    match current {
        Some(check) => check(),
        None => Ok(()),
    }
}

/// C++ `accounting::Scope`: while it lives, storage calls on this thread ask
/// `check` whether to go on. Scopes nest; dropping one restores the one
/// before.
pub struct Scope {
    previous: Option<Check>,
}

impl Scope {
    pub fn new(check: impl Fn() -> Result<(), Cancelled> + 'static) -> Scope {
        let previous = CURRENT.with(|c| c.borrow_mut().replace(Rc::new(check)));
        Scope { previous }
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        CURRENT.with(|c| *c.borrow_mut() = previous);
    }
}
