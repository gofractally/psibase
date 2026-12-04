//! What admission's code writer checks while psizam's parser validates the
//! bodies: `AdmissionWriter` in `PsizamPolicy.cpp`.
//!
//! The parameters of a block, loop or if (`max_block_params`), and the
//! measure that `max_branch_local_pairs` and `max_module_branch_local_pairs`
//! limit. The definition of the measure is at `vmOptionCeilings` in
//! `PsizamPolicy.hpp`:
//!
//! A region is a block, a loop or an if. For each region of a function,
//!   edges  = the branches that name its label (one for each br and br_if,
//!            one for each entry of a br_table and one for its default), plus
//!            1 for a block or a loop, plus 2 for an if
//!   values = the distinct locals that a local.set or local.tee inside the
//!            region names, plus the operands a branch to its label carries
//! and the measure of a function is the sum of edges x values over its
//! regions, plus (branches to the function's own label + 1) x its results.

use crate::admission::options::VmOptions;
use crate::admission::reader::{Fail, R};

/// A block, loop or if that is open; the first is the function.
struct Region {
    /// Into its label: its own, and one for each branch so far.
    edges: u64,
    /// The operands a branch to its label carries.
    carried: u32,
    /// The number of the first write inside it.
    opened: u64,
    /// The locals whose latest write is inside it and before the next open
    /// region began.
    written: u64,
}

pub(crate) struct Writer {
    max_block_params: u32,
    /// `None`: not applied (`nativeBranchLocalPairs`).
    max_branch_local_pairs: Option<u64>,
    max_module_branch_local_pairs: Option<u64>,
    imported: u32,
    /// The sum over the functions read so far.
    module_pairs: u64,
    /// Writes of a local read so far in the module, and for each local index
    /// the number of the latest one (0: never). The C++ sizes this to the
    /// function's locals in its prologue; here it grows when a local is
    /// written, which reads the same.
    writes: u64,
    last_write: Vec<u64>,
    /// Of the function being read: parameters plus declared locals, the
    /// number of its first write, its measure so far, its open regions.
    locals: u64,
    began: u64,
    pairs: u64,
    regions: Vec<Region>,
}

fn exceeds(member: &str, actual: u64, limit: u64) -> Fail {
    Fail::Other(format!(
        "native WASM exceeds {member}: {actual} is more than {limit}"
    ))
}

impl Writer {
    pub(crate) fn new(options: &VmOptions, imported: u32, measure_only: bool) -> Self {
        Writer {
            max_block_params: options.max_block_params,
            max_branch_local_pairs: (!measure_only)
                .then(|| u64::from(options.max_branch_local_pairs)),
            max_module_branch_local_pairs: (!measure_only)
                .then(|| u64::from(options.max_module_branch_local_pairs)),
            imported,
            module_pairs: 0,
            writes: 0,
            last_write: Vec::new(),
            locals: 0,
            began: 1,
            pairs: 0,
            regions: Vec::new(),
        }
    }

    /// `emit_prologue`: `locals` is parameters plus declared locals,
    /// `results` the number of the function's results.
    pub(crate) fn emit_prologue(&mut self, locals: u64, results: u32) {
        self.locals = locals;
        // Writes are numbered through the whole module, so that a number left
        // by an earlier function is below `began`.
        self.began = self.writes + 1;
        self.pairs = 0;
        self.regions.clear();
        // The function itself: its end is reached by falling into it.
        self.regions.push(Region {
            edges: 1,
            carried: results,
            opened: self.began,
            written: 0,
        });
    }

    /// `emit_epilogue`: applies the two limits and returns the function's
    /// measure. `index` is the function's index among those the module
    /// defines.
    pub(crate) fn emit_epilogue(&mut self, index: u32) -> R<u64> {
        let function = u64::from(self.imported) + u64::from(index);
        if let Some(limit) = self.max_branch_local_pairs {
            if self.pairs > limit {
                return Err(Fail::Other(format!(
                    "native WASM exceeds max_branch_local_pairs: {} is more than {} in function {}",
                    self.pairs, limit, function
                )));
            }
        }
        self.module_pairs = self.module_pairs.wrapping_add(self.pairs);
        if let Some(limit) = self.max_module_branch_local_pairs {
            if self.module_pairs > limit {
                return Err(Fail::Other(format!(
                    "native WASM exceeds max_module_branch_local_pairs: {} is more than {} at function {}",
                    self.module_pairs, limit, function
                )));
            }
        }
        Ok(self.pairs)
    }

    /// The results of a block type as the parser passes it: a count for a
    /// type index, otherwise one value type or none (0x40).
    fn results_of(ty: u8, results: u32) -> u32 {
        if results != 0 {
            results
        } else {
            u32::from(ty != 0x40)
        }
    }

    fn open(&mut self, params: u32, edges: u64, carried: u32) -> R<()> {
        if params > self.max_block_params {
            return Err(exceeds(
                "max_block_params",
                u64::from(params),
                u64::from(self.max_block_params),
            ));
        }
        self.regions.push(Region {
            edges,
            carried,
            opened: self.writes + 1,
            written: 0,
        });
        Ok(())
    }

    pub(crate) fn emit_block(&mut self, ty: u8, results: u32, params: u32) -> R<()> {
        self.open(params, 1, Self::results_of(ty, results))
    }

    pub(crate) fn emit_loop(&mut self, params: u32) -> R<()> {
        self.open(params, 1, params)
    }

    pub(crate) fn emit_if(&mut self, ty: u8, results: u32, params: u32) -> R<()> {
        self.open(params, 2, Self::results_of(ty, results))
    }

    pub(crate) fn emit_end(&mut self) {
        let Some(mut region) = self.regions.pop() else {
            return; // The parser refuses an end that closes nothing.
        };
        match self.regions.last_mut() {
            None => region.written = 0, // No local is read after the function's end.
            Some(outer) => outer.written = outer.written.wrapping_add(region.written),
        }
        self.pairs = self.pairs.wrapping_add(
            region
                .edges
                .wrapping_mul(region.written.wrapping_add(u64::from(region.carried))),
        );
    }

    /// `emit_br`, `emit_br_if`, and a br_table's `emit_case` and
    /// `emit_default`.
    pub(crate) fn branch(&mut self, label: u32) {
        let label = label as usize;
        if label < self.regions.len() {
            // The parser has refused any other.
            let at = self.regions.len() - 1 - label;
            self.regions[at].edges += 1;
        }
    }

    /// `emit_set_local` and `emit_tee_local`.
    pub(crate) fn write(&mut self, local: u32) {
        if u64::from(local) >= self.locals || self.regions.is_empty() {
            return; // The parser has refused it.
        }
        let local = local as usize;
        if local >= self.last_write.len() {
            self.last_write.resize(local + 1, 0);
        }
        let last = self.last_write[local];
        if last >= self.began {
            // Written before in this function: it is no longer the latest
            // write of the region that one was in, which is the last region
            // opened at or before it.
            let after = self.regions.partition_point(|region| region.opened <= last);
            // `std::prev(after)`: the function's region opened at `began`,
            // which is at or before `last`, so `after` is at least 1.
            let region = &mut self.regions[after - 1];
            region.written = region.written.wrapping_sub(1);
        }
        self.writes += 1;
        self.last_write[local] = self.writes;
        if let Some(innermost) = self.regions.last_mut() {
            innermost.written += 1;
        }
    }
}
