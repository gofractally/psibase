//! `ActionContext.hpp`: binds an action and its trace for as long as the
//! action runs, and saves and restores the depth of the node-local database
//! sections, so that a section opened in an action is closed in it.
//!
//! The C++ struct refers to a trace owned by the caller; here the context
//! owns the trace while the action runs and hands it back when it ends
//! (a reference into the caller's trace would alias a store that the callee
//! may re-enter).

use crate::db::Database;
use psibase::{Action, ActionTrace};

/// An `ActionTrace` as the C++ default-constructs it.
pub fn empty_action_trace() -> ActionTrace {
    ActionTrace {
        action: Action::default(),
        raw_retval: Vec::new(),
        inner_traces: Vec::new(),
        total_time: psio::time::Duration::from_ticks(0),
        error: None,
    }
}

pub struct ActionContext {
    pub action: Action,
    pub action_trace: ActionTrace,
    pub subjective_depth: usize,
}

impl ActionContext {
    /// `tracing`: whether the trace records the action (C++ `if (tracing)
    /// atrace.action = action`).
    pub fn new(db: &Database, action: Action, tracing: bool) -> ActionContext {
        let mut action_trace = empty_action_trace();
        if tracing {
            action_trace.action = action.clone();
        }
        ActionContext {
            action,
            action_trace,
            subjective_depth: db.save_subjective(),
        }
    }

    /// CODE NAMED BY ITS HASH: THE TRACE RECORDS THE ACTION AS IT IS
    /// ENTERED, AND THE CODE IS HANDED ANOTHER
    /// (doc/consensus/claims-build.md, H.5). `entered` has `service` 0 and
    /// the 32 bytes of the code's hash before its arguments, so a trace
    /// names the code that ran. `handed` is what the code reads as its
    /// current action and is entered with: the same without the 32 bytes.
    pub fn entered_by_hash(
        db: &Database,
        entered: Action,
        handed: Action,
        tracing: bool,
    ) -> ActionContext {
        let mut action_trace = empty_action_trace();
        if tracing {
            action_trace.action = entered;
        }
        ActionContext {
            action: handed,
            action_trace,
            subjective_depth: db.save_subjective(),
        }
    }

    /// C++ `~ActionContext`, returning the trace.
    pub fn finish(self, db: &Database) -> ActionTrace {
        // Closes what the action left open. A destructor in C++: it cannot
        // fail there either.
        let _ = db.restore_subjective(self.subjective_depth);
        self.action_trace
    }
}
