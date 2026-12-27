//! psizam's validation of one function body, statement for statement:
//! `parse_function_body_code_impl` (parser.hpp:1355), its operand stack
//! (`operand_stack_type_tracker`, parser.hpp:1219) and its byte accounting
//! (`max_func_local_bytes_stack_checker`, parser.hpp:143, and
//! `max_stack_usage_calculator`, parser.hpp:277).
//!
//! This is not the WebAssembly validation algorithm and is not meant to be:
//! where the two differ this does what psizam does (NOTES.md lists what is
//! known). The order of the checks is psizam's too, so that a refusal has
//! psizam's reason.

use crate::admission::claim::Notes;
use crate::admission::module::{
    is_memory16_profile, no_externref, size_for_type, Body, FuncType, Module, EXNREF, EXTERNREF,
    F32, F64, FUNCREF, I32, I64, MEMORY16_ADDRESS_MASK, PSEUDO, V128,
};
use crate::admission::options::{policy, VmOptions};
use crate::admission::reader::{check, Fail, Ptr, R};
use crate::admission::tables::{self, Scalar, Vector};
use crate::admission::writer::Writer;
use crate::admission::TAIL_CALLS_NOT_ENABLED;

/// `operand_stack_type_tracker::any_type`: an operand of unreachable code.
const ANY_TYPE: u8 = 0x82;
const UNREACHABLE_TAG: u8 = 0x80;
const SCOPE_TAG: u8 = 0x81;

/// The operand stack with the byte accounting folded in. The code writer of
/// admission gives every type a depth of 0 (`null_writer::get_depth_for_type`),
/// so the parser's operand depths are all 0 and are left out.
struct OpStack {
    state: Vec<u8>,
    /// `max_func_local_bytes_checker::_count`: bytes of parameters, locals
    /// and operands counted so far. 32 bits, as `max_func_local_bytes` is.
    count: u32,
    /// `max_func_local_bytes_stack_checker::unreachable_depth`
    unreachable_depth: u32,
    /// `max_stack_usage_calculator::_max`
    max: u32,
    /// `max_func_local_bytes`
    limit: u32,
}

impl OpStack {
    fn new(local_bytes: u32, limit: u32) -> Self {
        OpStack {
            state: vec![SCOPE_TAG],
            count: local_bytes,
            unreachable_depth: 0,
            max: local_bytes,
            limit,
        }
    }

    /// `push` (parser.hpp:1232)
    #[inline]
    fn push(&mut self, ty: u8) -> R<()> {
        self.state.push(ty);
        // `push_stack`: operands of unreachable code are not counted.
        if self.unreachable_depth == 0 && policy::COUNT_STACK {
            let size = size_for_type(ty);
            self.count = self.count.wrapping_add(size);
            check(
                self.count <= self.limit && self.count >= size,
                "local variable limit exceeded",
            )?;
        }
        self.max = self.max.max(self.count);
        Ok(())
    }

    #[inline]
    fn pop_stack(&mut self, ty: u8) {
        if self.unreachable_depth == 0 && policy::COUNT_STACK {
            self.count = self.count.wrapping_sub(size_for_type(ty));
        }
    }

    /// `pop(expected)` (parser.hpp:1242)
    #[inline]
    fn pop(&mut self, expected: u8) -> R<()> {
        if expected == PSEUDO {
            return Ok(());
        }
        let Some(&back) = self.state.last() else {
            return Err(Fail::Psizam("unexpected pop"));
        };
        if back != UNREACHABLE_TAG {
            check(back == expected || back == ANY_TYPE, "wrong type")?;
            self.pop_stack(expected);
            self.state.pop();
        }
        Ok(())
    }

    /// `pop()` (parser.hpp:1258)
    fn pop_any(&mut self) -> R<u8> {
        let back = match self.state.last() {
            Some(&back) if back != SCOPE_TAG => back,
            _ => return Err(Fail::Psizam("unexpected pop")),
        };
        if back == UNREACHABLE_TAG {
            Ok(ANY_TYPE)
        } else {
            self.pop_stack(back);
            self.state.pop();
            Ok(back)
        }
    }

    /// `top(expected)`
    fn top(&mut self, expected: u8) -> R<()> {
        self.pop(expected)?;
        self.push(expected)
    }

    /// `start_unreachable` (parser.hpp:1275). What it discards stays counted,
    /// and a second one in a scope counts its scope twice: psizam's
    /// accounting, kept as it is (NOTES.md).
    fn start_unreachable(&mut self) {
        // A scope has one unreachable tag however many instructions end its
        // reachable code, and the scope's end undoes one count for it. Only
        // the first may count (psizam counted every one until its
        // "stack bytes: dead code" fix, and then charged no operand for the
        // rest of the function: NOTES.md 5.1).
        let mut already_unreachable = false;
        while let Some(&back) = self.state.last() {
            if back == SCOPE_TAG {
                break;
            }
            already_unreachable |= back == UNREACHABLE_TAG;
            self.state.pop();
        }
        if !already_unreachable {
            self.unreachable_depth = self.unreachable_depth.wrapping_add(1);
        }
        self.state.push(UNREACHABLE_TAG);
    }

    fn push_scope(&mut self) {
        self.state.push(SCOPE_TAG);
    }

    /// `pop_scope_multi` (parser.hpp:1292); `pop_scope` is this with at most
    /// one result.
    fn pop_scope(&mut self, expected_results: &[u8]) -> R<()> {
        for &ty in expected_results.iter().rev() {
            self.pop(ty)?;
        }
        check(!self.state.is_empty(), "unexpected end")?;
        if self.state.last() == Some(&UNREACHABLE_TAG) {
            self.unreachable_depth = self.unreachable_depth.wrapping_sub(1);
            self.state.pop();
        }
        // (The C++ reads `state.back()` here without asking whether there is
        // one. There always is: a scope's tag is below its unreachable tag.)
        check(self.state.last() == Some(&SCOPE_TAG), "unexpected end")?;
        self.state.pop();
        for &ty in expected_results {
            self.push(ty)?;
        }
        Ok(())
    }

    fn is_polymorphic(&self) -> bool {
        self.state.last() == Some(&UNREACHABLE_TAG)
    }
}

/// The type of a block, loop or if as the parser holds it: one value type or
/// none (`single_type`), or a function type's parameters and results.
#[derive(Clone, Copy)]
enum BlockType<'m> {
    Single(u8),
    Func(&'m FuncType),
}

/// `pc_element_t` (parser.hpp:1200), for what validation reads of it.
struct Frame<'m> {
    /// `expected_result`: the one result, or `PSEUDO`.
    expected_result: u8,
    /// `label_result`
    label_result: u8,
    is_if: bool,
    /// `expected_results`, `label_results`, `block_params`: empty unless the
    /// block type is a function type (see where each frame is made).
    expected_results: &'m [u8],
    label_results: &'m [u8],
    block_params: &'m [u8],
}

/// `local_types_t` (parser.hpp:1316)
struct LocalTypes<'m> {
    params: &'m [u8],
    locals: &'m [(u32, u8)],
    boundaries: Vec<u32>,
}

impl<'m> LocalTypes<'m> {
    fn new(ft: &'m FuncType, locals: &'m [(u32, u8)]) -> R<Self> {
        let mut count = ft.params.len() as u32;
        let mut boundaries = Vec::with_capacity(locals.len() + 1);
        boundaries.push(count);
        for &(n, _) in locals {
            check(count <= 0xffff_ffff - n, "too many locals")?;
            count += n;
            boundaries.push(count);
        }
        Ok(LocalTypes {
            params: &ft.params,
            locals,
            boundaries,
        })
    }

    /// `operator[]`
    #[inline]
    fn get(&self, local_idx: u32) -> R<u8> {
        let total = *self.boundaries.last().unwrap_or(&0);
        check(local_idx < total, "undefined local")?;
        // `std::upper_bound`: the first boundary above the index.
        let pos = self
            .boundaries
            .partition_point(|&boundary| boundary <= local_idx);
        if pos == 0 {
            Ok(self.params[local_idx as usize])
        } else {
            Ok(self.locals[pos - 1].1)
        }
    }
}

struct Validator<'a, 'm, 'w> {
    module: &'m Module<'a>,
    options: &'m VmOptions,
    code: Ptr<'a>,
    op_stack: OpStack,
    pc_stack: Vec<Frame<'m>>,
    writer: &'w mut Writer,
    local_types: LocalTypes<'m>,
    memory16: bool,
    /// `get_enable_tail_calls(_options)`: by the code version.
    tail_calls: bool,
    /// No part of the port: what is read that the code a claim names may
    /// not hold (`claim.rs`). Nothing here reads it.
    notes: &'w mut Notes,
    /// The function's own result types (`ft.return_types`): those of a
    /// function it tail-calls must be the same.
    results: &'m [u8],
}

/// THE FIXED PART OF A FUNCTION'S COST OF THE STACK: what
/// `byte_stack_usage` adds to the bytes of the function's parameters,
/// locals and operands (parser.hpp:3331). Every function costs it,
/// whatever it holds. The one place the figure is written.
const FRAME_BYTES: u32 = 16;

/// `byte_stack_usage` (parser.hpp:3331) of a function whose parameters,
/// locals and operands take `most` bytes at their most: that, and the
/// fixed part.
fn byte_stack_usage(most: u32) -> R<u32> {
    let usage = u64::from(most);
    check(
        usage <= u64::from(u32::MAX - FRAME_BYTES),
        "function stack usage exceeds byte metadata limit",
    )?;
    Ok((usage + u64::from(FRAME_BYTES)) as u32)
}

/// THE LEAST A FUNCTION WITH THESE PARAMETERS COSTS OF THE STACK: the
/// `byte_stack_usage` of one with no local and no operand, by the steps
/// the accounting of every body goes through. The parameters are counted
/// as `parse_function_body` counts them; the count of a body's operands
/// starts from there and its most is never under it ([`OpStack::new`]);
/// the fixed part is added. So no function of this type costs less,
/// whatever its body is.
pub(crate) fn least_stack_cost(params: &[u8]) -> R<u32> {
    let counted = super::module::param_bytes(params, u32::MAX)?;
    byte_stack_usage(OpStack::new(counted, u32::MAX).max)
}

/// Validates `body` (of a function of type `ft`) and returns its
/// `byte_stack_usage`: the most bytes its parameters, locals and operand
/// stack take, plus the fixed part of every function ([`FRAME_BYTES`]).
/// The caller calls the writer's `emit_epilogue`.
pub(crate) fn validate<'a, 'm>(
    module: &'m Module<'a>,
    options: &'m VmOptions,
    tail_calls: bool,
    wasm: &'a [u8],
    body: &'m Body,
    ft: &'m FuncType,
    writer: &mut Writer,
    notes: &mut Notes,
) -> R<u32> {
    let local_types = LocalTypes::new(ft, &body.locals)?;
    // `emit_prologue`: parameters plus declared locals, summed in 64 bits.
    let locals =
        ft.params.len() as u64 + body.locals.iter().map(|&(n, _)| u64::from(n)).sum::<u64>();
    writer.emit_prologue(locals, ft.results.len() as u32);

    // The function is the sole element of the control stack (parser.hpp:1363).
    let multi = ft.results.len() > 1;
    let result = ft.results.first().copied().unwrap_or(PSEUDO);
    let func_scope = Frame {
        expected_result: result,
        label_result: result,
        is_if: false,
        expected_results: if multi { &ft.results } else { &[] },
        label_results: if multi { &ft.results } else { &[] },
        block_params: &[],
    };
    let mut validator = Validator {
        module,
        options,
        code: Ptr::new(wasm, body.start, body.size as usize),
        op_stack: OpStack::new(body.local_bytes, options.max_func_local_bytes),
        pc_stack: vec![func_scope],
        writer,
        local_types,
        memory16: is_memory16_profile(module.execution_profile),
        tail_calls,
        notes,
        results: &ft.results,
    };
    validator.run(body.size as usize)?;

    let usage = byte_stack_usage(validator.op_stack.max)?;
    check(validator.pc_stack.is_empty(), "function body too long")?;
    Ok(usage)
}

impl<'a, 'm, 'w> Validator<'a, 'm, 'w> {
    /// `return` (parser.hpp:1986), and the second half of a tail call: the
    /// function's results must be on the stack, and what follows in the
    /// block is unreachable.
    fn leave_function(&mut self) -> R<()> {
        let label = (self.pc_stack.len() - 1) as u32;
        self.compute_depth_change(label)?;
        self.op_stack.start_unreachable();
        Ok(())
    }

    /// `compute_depth_change` (parser.hpp:1404): the operands a branch to
    /// `label` carries must be on the stack, and stay there.
    fn compute_depth_change(&mut self, label: u32) -> R<()> {
        check((label as usize) < self.pc_stack.len(), "invalid label")?;
        let target = &self.pc_stack[self.pc_stack.len() - label as usize - 1];
        let (label_results, label_result) = (target.label_results, target.label_result);
        if !label_results.is_empty() {
            for &ty in label_results.iter().rev() {
                self.op_stack.pop(ty)?;
            }
            for &ty in label_results {
                self.op_stack.push(ty)?;
            }
        } else if label_result != PSEUDO {
            self.op_stack.top(label_result)?;
        }
        Ok(())
    }

    /// The number of operands a branch to this frame carries, as br_table
    /// compares it (parser.hpp:1940).
    fn label_arity(frame: &Frame<'_>) -> u32 {
        if !frame.label_results.is_empty() {
            frame.label_results.len() as u32
        } else {
            u32::from(frame.label_result != PSEUDO)
        }
    }

    /// The type of a block, loop or if (parser.hpp:1567, 1626, 1689).
    fn block_type(&mut self, invalid: &'static str) -> R<BlockType<'m>> {
        let first_byte = self.code.peek()?;
        if matches!(
            first_byte,
            PSEUDO | I32 | I64 | F32 | F64 | V128 | FUNCREF | EXTERNREF | EXNREF
        ) {
            self.code.bump()?;
            check(
                first_byte == I32
                    || first_byte == I64
                    || first_byte == F32
                    || first_byte == F64
                    || (first_byte == V128 && policy::SIMD)
                    || first_byte == FUNCREF
                    || first_byte == EXTERNREF
                    || (first_byte == EXNREF && policy::EXCEPTION_HANDLING)
                    || first_byte == PSEUDO,
                invalid,
            )?;
            no_externref(first_byte)?;
            self.notes.value_type(first_byte);
            Ok(BlockType::Single(first_byte))
        } else if first_byte == 0x63 || first_byte == 0x64 {
            check(policy::TYPED_REFERENCES, "typed references not enabled")?;
            Err(Fail::Other(
                "psinode-admission: typed references are not ported".into(),
            ))
        } else {
            let type_idx = self.code.varint32()?;
            check(
                type_idx >= 0 && (type_idx as usize) < self.module.types.len(),
                "invalid block type index",
            )?;
            Ok(BlockType::Func(&self.module.types[type_idx as usize]))
        }
    }

    /// (`single_type`, parameters, results) of a block type.
    fn split(block_type: BlockType<'m>) -> (u8, &'m [u8], &'m [u8]) {
        match block_type {
            BlockType::Single(ty) => (ty, &[], &[]),
            BlockType::Func(ft) => (
                ft.results.first().copied().unwrap_or(PSEUDO),
                &ft.params,
                &ft.results,
            ),
        }
    }

    /// `exit_scope` (parser.hpp:1430)
    fn exit_scope(&mut self) -> R<()> {
        let Some(frame) = self.pc_stack.last_mut() else {
            return Err(Fail::Psizam("unexpected end instruction"));
        };
        // An if with an empty else requires params == results.
        if frame.is_if {
            if !frame.block_params.is_empty() || !frame.expected_results.is_empty() {
                check(
                    frame.block_params == frame.expected_results,
                    "type mismatch: if without else requires matching params and results",
                )?;
            } else {
                check(
                    frame.expected_result == PSEUDO,
                    "type mismatch: if without else cannot have a return value",
                )?;
            }
            // With parameters, the missing else passes them through.
            if !frame.block_params.is_empty() {
                let (expected_results, expected_result, block_params) = (
                    frame.expected_results,
                    frame.expected_result,
                    frame.block_params,
                );
                frame.is_if = false;
                if !expected_results.is_empty() {
                    for &ty in expected_results.iter().rev() {
                        self.op_stack.pop(ty)?;
                    }
                } else {
                    self.op_stack.pop(expected_result)?;
                }
                self.op_stack.pop_scope(&[])?;
                self.op_stack.push_scope();
                for &ty in block_params {
                    self.op_stack.push(ty)?;
                }
            }
        }
        self.writer.emit_end();
        let frame = &self.pc_stack[self.pc_stack.len() - 1];
        let (expected_results, expected_result) = (frame.expected_results, frame.expected_result);
        if !expected_results.is_empty() {
            self.op_stack.pop_scope(expected_results)?;
        } else if expected_result == PSEUDO {
            self.op_stack.pop_scope(&[])?;
        } else {
            self.op_stack.pop_scope(&[expected_result])?;
        }
        self.pc_stack.pop();
        Ok(())
    }

    /// A memory access's alignment and offset (the start of `LOAD_OP`,
    /// parser.hpp:2358). There is no 64-bit memory.
    fn memarg(&mut self, max_align: u32, too_large: &'static str) -> R<()> {
        let alignment = self.code.varuint32()?;
        let offset = self.code.varuint32()?;
        self.check_memarg(alignment, offset, max_align, too_large)
    }

    fn check_memarg(
        &self,
        alignment: u32,
        offset: u32,
        max_align: u32,
        too_large: &'static str,
    ) -> R<()> {
        check(
            alignment <= max_align,
            "alignment cannot be greater than size.",
        )?;
        // `max_memory_offset` is not a member of the configuration.
        let limit = if self.memory16 {
            MEMORY16_ADDRESS_MASK
        } else {
            u32::MAX
        };
        check(offset <= limit, too_large)
    }

    fn has_memory(&self) -> bool {
        !self.module.memories.is_empty()
    }

    fn table_type(&self, table_idx: u32, out_of_range: &'static str) -> R<u8> {
        check(
            (table_idx as usize) < self.module.tables.len(),
            out_of_range,
        )?;
        Ok(self.module.tables[table_idx as usize].element_type)
    }

    /// The instructions (parser.hpp:1533 to 3330).
    fn run(&mut self, bounds: usize) -> R<()> {
        while self.code.offset() < bounds {
            check(
                self.pc_stack.len() as u64 <= u64::from(self.options.max_nested_structures),
                "nested structures validation failure",
            )?;
            let op_byte = self.code.next()?;
            self.notes.operator(op_byte);
            // `check_in_bounds()` ("code after function end") cannot fail:
            // the control stack is only empty after the function's own end,
            // and that end must be the body's last byte ("function too
            // short").
            match op_byte {
                // unreachable
                0x00 => self.op_stack.start_unreachable(),
                // nop
                0x01 => {}
                // block
                0x02 => {
                    let block_type = self.block_type("Invalid type code in block")?;
                    let (single_type, bp, br) = Self::split(block_type);
                    for &ty in bp.iter().rev() {
                        self.op_stack.pop(ty)?;
                    }
                    self.pc_stack.push(Frame {
                        expected_result: single_type,
                        label_result: single_type,
                        is_if: false,
                        expected_results: br,
                        label_results: br,
                        block_params: bp,
                    });
                    self.writer
                        .emit_block(single_type, br.len() as u32, bp.len() as u32)?;
                    self.op_stack.push_scope();
                    for &ty in bp {
                        self.op_stack.push(ty)?;
                    }
                }
                // loop
                0x03 => {
                    let block_type = self.block_type("Invalid type code in loop")?;
                    let (single_type, bp, br) = Self::split(block_type);
                    for &ty in bp.iter().rev() {
                        self.op_stack.pop(ty)?;
                    }
                    self.writer.emit_loop(bp.len() as u32)?;
                    self.pc_stack.push(Frame {
                        expected_result: single_type,
                        // A loop's label carries its parameters, not its results.
                        label_result: PSEUDO,
                        is_if: false,
                        expected_results: br,
                        label_results: bp,
                        block_params: bp,
                    });
                    self.op_stack.push_scope();
                    for &ty in bp {
                        self.op_stack.push(ty)?;
                    }
                }
                // if
                0x04 => {
                    let block_type = self.block_type("Invalid type code in if")?;
                    let (single_type, bp, br) = Self::split(block_type);
                    self.writer
                        .emit_if(single_type, br.len() as u32, bp.len() as u32)?;
                    self.op_stack.pop(I32)?;
                    for &ty in bp.iter().rev() {
                        self.op_stack.pop(ty)?;
                    }
                    self.pc_stack.push(Frame {
                        expected_result: single_type,
                        label_result: single_type,
                        is_if: true,
                        expected_results: br,
                        label_results: br,
                        block_params: bp,
                    });
                    self.op_stack.push_scope();
                    for &ty in bp {
                        self.op_stack.push(ty)?;
                    }
                }
                // else
                0x05 => {
                    let Some(frame) = self.pc_stack.last_mut() else {
                        return Err(Fail::Psizam("code after function end"));
                    };
                    check(frame.is_if, "else outside if")?;
                    frame.is_if = false;
                    let (expected_results, expected_result, block_params) = (
                        frame.expected_results,
                        frame.expected_result,
                        frame.block_params,
                    );
                    if !expected_results.is_empty() {
                        for &ty in expected_results.iter().rev() {
                            self.op_stack.pop(ty)?;
                        }
                    } else {
                        self.op_stack.pop(expected_result)?;
                    }
                    self.op_stack.pop_scope(&[])?;
                    self.op_stack.push_scope();
                    for &ty in block_params {
                        self.op_stack.push(ty)?;
                    }
                }
                // try, catch, throw, rethrow, throw_ref, catch_all, delegate,
                // try_table: psizam's numbers for catch_all and delegate are
                // 0x18 and 0x19 (opcodes_def.hpp), and it refuses each of
                // these bytes at this check.
                0x06 | 0x07 | 0x08 | 0x09 | 0x0a | 0x18 | 0x19 | 0x1f => {
                    check(policy::EXCEPTION_HANDLING, "Exception handling not enabled")?;
                    return Err(Fail::Other(
                        "psinode-admission: exception handling is not ported".into(),
                    ));
                }
                // end
                0x0b => {
                    self.exit_scope()?;
                    check(
                        !self.pc_stack.is_empty() || self.code.offset() == bounds,
                        "function too short",
                    )?;
                }
                // br
                0x0c => {
                    let label = self.code.varuint32()?;
                    self.compute_depth_change(label)?;
                    self.writer.branch(label);
                    self.op_stack.start_unreachable();
                }
                // br_if
                0x0d => {
                    let label = self.code.varuint32()?;
                    self.op_stack.pop(I32)?;
                    self.compute_depth_change(label)?;
                    self.writer.branch(label);
                }
                // br_table
                0x0e => self.br_table()?,
                // return
                0x0f => self.leave_function()?,
                // call
                0x10 => {
                    let funcnum = self.code.varuint32()?;
                    check(
                        u64::from(funcnum)
                            < u64::from(self.module.imported_functions)
                                + self.module.functions.len() as u64,
                        "call function index out of range",
                    )?;
                    let ft = self.module.function_type(funcnum)?;
                    for &ty in ft.params.iter().rev() {
                        self.op_stack.pop(ty)?;
                    }
                    for &ty in &ft.results {
                        self.op_stack.push(ty)?;
                    }
                }
                // call_indirect
                0x11 => {
                    let functypeidx = self.code.varuint32()?;
                    check(
                        (functypeidx as usize) < self.module.types.len(),
                        "call_indirect type index out of range",
                    )?;
                    let ft = &self.module.types[functypeidx as usize];
                    check(
                        !self.module.tables.is_empty(),
                        "call_indirect requires a table",
                    )?;
                    self.op_stack.pop(I32)?;
                    for &ty in ft.params.iter().rev() {
                        self.op_stack.pop(ty)?;
                    }
                    for &ty in &ft.results {
                        self.op_stack.push(ty)?;
                    }
                    let table_idx = self.code.varuint32()?;
                    let element_type =
                        self.table_type(table_idx, "call_indirect table index out of range")?;
                    check(
                        element_type == FUNCREF,
                        "call_indirect requires funcref table",
                    )?;
                }
                // return_call (parser.hpp:2025): a call, then a return. The
                // callee's results are pushed and then left where a return
                // leaves them, so they stay counted (NOTES.md 5.1);
                // doc/consensus/tail-calls.md, section 3.
                0x12 => {
                    check(self.tail_calls, TAIL_CALLS_NOT_ENABLED)?;
                    let funcnum = self.code.varuint32()?;
                    check(
                        u64::from(funcnum)
                            < u64::from(self.module.imported_functions)
                                + self.module.functions.len() as u64,
                        "return_call function index out of range",
                    )?;
                    let ft = self.module.function_type(funcnum)?;
                    check(
                        ft.results.as_slice() == self.results,
                        "return_call type mismatch",
                    )?;
                    for &ty in ft.params.iter().rev() {
                        self.op_stack.pop(ty)?;
                    }
                    for &ty in &ft.results {
                        self.op_stack.push(ty)?;
                    }
                    self.leave_function()?;
                }
                // return_call_indirect (parser.hpp:2060)
                0x13 => {
                    check(self.tail_calls, TAIL_CALLS_NOT_ENABLED)?;
                    let functypeidx = self.code.varuint32()?;
                    // (psizam reads the type with `types.at()`, whose failure
                    // is not one of the parser's: the rule gives it the
                    // parser's form, tail-calls.md, section 2.)
                    check(
                        (functypeidx as usize) < self.module.types.len(),
                        "return_call_indirect type index out of range",
                    )?;
                    let ft = &self.module.types[functypeidx as usize];
                    check(
                        ft.results.as_slice() == self.results,
                        "return_call_indirect type mismatch",
                    )?;
                    check(
                        !self.module.tables.is_empty(),
                        "return_call_indirect requires a table",
                    )?;
                    self.op_stack.pop(I32)?;
                    for &ty in ft.params.iter().rev() {
                        self.op_stack.pop(ty)?;
                    }
                    for &ty in &ft.results {
                        self.op_stack.push(ty)?;
                    }
                    let table_idx = self.code.varuint32()?;
                    let element_type = self
                        .table_type(table_idx, "return_call_indirect table index out of range")?;
                    check(
                        element_type == FUNCREF,
                        "return_call_indirect requires funcref table",
                    )?;
                    self.leave_function()?;
                }
                // drop
                0x1a => {
                    self.op_stack.pop_any()?;
                }
                // select
                0x1b => {
                    self.op_stack.pop(I32)?;
                    let t0 = self.op_stack.pop_any()?;
                    let t1 = self.op_stack.pop_any()?;
                    check(
                        t0 == t1 || t0 == ANY_TYPE || t1 == ANY_TYPE,
                        "incorrect types for select",
                    )?;
                    // Without a type, select takes numbers only.
                    let resolved = if t0 != ANY_TYPE { t0 } else { t1 };
                    check(
                        matches!(resolved, ANY_TYPE | I32 | I64 | F32 | F64 | V128),
                        "type mismatch",
                    )?;
                    self.op_stack.push(resolved)?;
                }
                // select t
                0x1c => {
                    let vec_len = self.code.varuint32()?;
                    check(vec_len == 1, "select t* must have exactly one type")?;
                    let valtype = self.code.next()?;
                    check(
                        valtype == I32
                            || valtype == I64
                            || valtype == F32
                            || valtype == F64
                            || valtype == FUNCREF
                            || valtype == EXTERNREF
                            || (valtype == V128 && policy::SIMD)
                            || (valtype == EXNREF && policy::EXCEPTION_HANDLING),
                        "invalid value type for select",
                    )?;
                    no_externref(valtype)?;
                    self.notes.value_type(valtype);
                    self.op_stack.pop(I32)?;
                    self.op_stack.pop(valtype)?;
                    self.op_stack.pop(valtype)?;
                    self.op_stack.push(valtype)?;
                }
                // local.get
                0x20 => {
                    let local_idx = self.code.varuint32()?;
                    let ty = self.local_types.get(local_idx)?;
                    self.op_stack.push(ty)?;
                }
                // local.set
                0x21 => {
                    let local_idx = self.code.varuint32()?;
                    let ty = self.local_types.get(local_idx)?;
                    self.op_stack.pop(ty)?;
                    self.writer.write(local_idx);
                }
                // local.tee
                0x22 => {
                    let local_idx = self.code.varuint32()?;
                    let ty = self.local_types.get(local_idx)?;
                    self.op_stack.top(ty)?;
                    self.writer.write(local_idx);
                }
                // global.get
                0x23 => {
                    let global_idx = self.code.varuint32()?;
                    check(
                        (global_idx as usize) < self.module.globals.len(),
                        "global index out of range",
                    )?;
                    self.op_stack
                        .push(self.module.globals[global_idx as usize].content_type)?;
                }
                // global.set
                0x24 => {
                    let global_idx = self.code.varuint32()?;
                    check(
                        (global_idx as usize) < self.module.globals.len(),
                        "global index out of range",
                    )?;
                    let global = self.module.globals[global_idx as usize];
                    check(global.mutable, "cannot set const global")?;
                    self.op_stack.pop(global.content_type)?;
                }
                // table.get
                0x25 => {
                    let table_idx = self.code.varuint32()?;
                    let element_type =
                        self.table_type(table_idx, "table.get table index out of range")?;
                    self.op_stack.pop(I32)?;
                    self.op_stack.push(element_type)?;
                }
                // table.set
                0x26 => {
                    let table_idx = self.code.varuint32()?;
                    let element_type =
                        self.table_type(table_idx, "table.set table index out of range")?;
                    self.op_stack.pop(element_type)?;
                    self.op_stack.pop(I32)?;
                }
                // memory.size
                0x3f => {
                    check(self.has_memory(), "memory.size requires memory")?;
                    self.op_stack.push(I32)?;
                    check(self.code.peek()? == 0, "memory.size must end with 0x00")?;
                    self.code.bump()?;
                }
                // memory.grow
                0x40 => {
                    check(self.has_memory(), "memory.grow requires memory")?;
                    self.op_stack.pop(I32)?;
                    self.op_stack.push(I32)?;
                    check(self.code.peek()? == 0, "memory.grow must end with 0x00")?;
                    self.code.bump()?;
                }
                // i32.const, i64.const, f32.const, f64.const
                0x41 => {
                    self.code.varint32()?;
                    self.op_stack.push(I32)?;
                }
                0x42 => {
                    self.code.varint64()?;
                    self.op_stack.push(I64)?;
                }
                0x43 => {
                    self.code.raw(4)?;
                    self.op_stack.push(F32)?;
                }
                0x44 => {
                    self.code.raw(8)?;
                    self.op_stack.push(F64)?;
                }
                // ref.null
                0xd0 => {
                    let first = self.code.next()?;
                    no_externref(first)?;
                    let ref_type = if first == EXTERNREF {
                        EXTERNREF
                    } else if first == FUNCREF {
                        FUNCREF
                    } else {
                        // Any other heap type is a typed reference.
                        check(policy::TYPED_REFERENCES, "typed references not enabled")?;
                        return Err(Fail::Other(
                            "psinode-admission: typed references are not ported".into(),
                        ));
                    };
                    self.op_stack.push(ref_type)?;
                }
                // ref.is_null
                0xd1 => {
                    let ref_type = self.op_stack.pop_any()?;
                    check(
                        ref_type == FUNCREF || ref_type == EXTERNREF || ref_type == ANY_TYPE,
                        "ref.is_null requires reference type",
                    )?;
                    self.op_stack.push(I32)?;
                }
                // ref.func
                0xd2 => {
                    let func_idx = self.code.varuint32()?;
                    check(
                        func_idx < self.module.functions_total(),
                        "ref.func function index out of range",
                    )?;
                    // Only a function the module declares outside the bodies:
                    // in an element segment, an export or a global's value.
                    check(
                        self.module.declared_functions.get(func_idx as usize) == Some(&true),
                        "undeclared function reference",
                    )?;
                    self.op_stack.push(FUNCREF)?;
                }
                0xfc => self.ext()?,
                0xfd => self.vector()?,
                0xfe => self.atomic()?,
                _ => match tables::scalar(op_byte) {
                    Some(Scalar::Num { pops, push }) => {
                        // 0xC0 to 0xC4 are the sign-extension operators.
                        if (0xc0..=0xc4).contains(&op_byte) {
                            check(policy::SIGN_EXT, "Sign-extension operators not enabled")?;
                        }
                        for &ty in pops {
                            self.op_stack.pop(ty)?;
                        }
                        if let Some(ty) = push {
                            self.op_stack.push(ty)?;
                        }
                    }
                    Some(Scalar::Load { max_align, ty }) => {
                        check(self.has_memory(), "load requires memory")?;
                        self.memarg(max_align, "load offset too large.")?;
                        self.op_stack.pop(I32)?;
                        self.op_stack.push(ty)?;
                    }
                    Some(Scalar::Store { max_align, ty }) => {
                        check(self.has_memory(), "store requires memory")?;
                        self.memarg(max_align, "store offset too large.")?;
                        self.op_stack.pop(ty)?;
                        self.op_stack.pop(I32)?;
                    }
                    None => return Err(Fail::Psizam("Illegal instruction")),
                },
            }
        }
        Ok(())
    }

    /// br_table (parser.hpp:1920)
    fn br_table(&mut self) -> R<()> {
        let table_size = self.code.varuint32()?;
        check(
            table_size <= self.options.max_br_table_elements,
            "Too many labels in br_table",
        )?;
        self.op_stack.pop(I32)?;
        // In unreachable code the labels may differ in type, not in arity.
        let polymorphic = self.op_stack.is_polymorphic();
        // (The C++ allocates `table_size` labels here, which the limit
        // bounds. Reading them first bounds this by the body as well.)
        let mut case_labels = Vec::with_capacity((table_size as usize).min(self.code.remaining()));
        for _ in 0..table_size {
            case_labels.push(self.code.varuint32()?);
        }
        let default_label = self.code.varuint32()?;
        check(
            (default_label as usize) < self.pc_stack.len(),
            "invalid label",
        )?;
        let def_tgt = &self.pc_stack[self.pc_stack.len() - default_label as usize - 1];
        let def_rc = Self::label_arity(def_tgt);
        let def_result = def_tgt.label_result;
        for &label in &case_labels {
            check((label as usize) < self.pc_stack.len(), "invalid label")?;
            let tgt = &self.pc_stack[self.pc_stack.len() - label as usize - 1];
            check(
                Self::label_arity(tgt) == def_rc,
                "br_table labels must have the same arity",
            )?;
            if !polymorphic {
                check(
                    tgt.label_result == def_result,
                    "br_table labels must have the same type",
                )?;
            }
        }
        for &label in &case_labels {
            self.writer.branch(label);
        }
        self.compute_depth_change(default_label)?;
        self.writer.branch(default_label);
        self.op_stack.start_unreachable();
        Ok(())
    }

    /// The 0xFC instructions (parser.hpp:3144)
    fn ext(&mut self) -> R<()> {
        match self.code.varuint32()? {
            sub @ 0..=7 => {
                check(
                    policy::NONTRAPPING_FPTOINT,
                    "Non-trapping float-to-int conversions not enabled",
                )?;
                self.notes.truncation(sub);
                // i32 or i64 from f32 or f64, signed or unsigned.
                let src = if sub & 2 == 0 { F32 } else { F64 };
                let dest = if sub < 4 { I32 } else { I64 };
                self.op_stack.pop(src)?;
                self.op_stack.push(dest)?;
            }
            // memory.init
            8 => {
                check(policy::BULK_MEMORY, "Bulk memory not enabled")?;
                check(self.has_memory(), "memory.init requires memory")?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
                let x = self.code.varuint32()?;
                let datacount = self.datacount("memory.init requires datacount section")?;
                check(x < datacount, "data segment does not exist")?;
                check(self.code.peek()? == 0, "memory.init must end with 0x00")?;
                self.code.bump()?;
            }
            // data.drop
            9 => {
                check(policy::BULK_MEMORY, "Bulk memory not enabled")?;
                let x = self.code.varuint32()?;
                let datacount = self.datacount("data.drop requires datacount section")?;
                check(x < datacount, "data segment does not exist")?;
            }
            // memory.copy
            10 => {
                check(policy::BULK_MEMORY, "Bulk memory not enabled")?;
                check(self.has_memory(), "memory.copy requires memory")?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
                check(
                    self.code.peek()? == 0,
                    "memory.copy must end with 0x00 0x00",
                )?;
                self.code.bump()?;
                check(
                    self.code.peek()? == 0,
                    "memory.copy must end with 0x00 0x00",
                )?;
                self.code.bump()?;
            }
            // memory.fill
            11 => {
                check(policy::BULK_MEMORY, "Bulk memory not enabled")?;
                check(self.has_memory(), "memory.fill requires memory")?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
                check(self.code.peek()? == 0, "memory.fill must end with 0x00")?;
                self.code.bump()?;
            }
            // table.init
            12 => {
                check(policy::BULK_MEMORY, "Bulk memory not enabled")?;
                check(!self.module.tables.is_empty(), "table.init requires table")?;
                let elem_idx = self.code.varuint32()?;
                let table_idx = self.code.varuint32()?;
                let element_type =
                    self.table_type(table_idx, "table.init table index out of range")?;
                check(
                    (elem_idx as usize) < self.module.elements.len(),
                    "elem segment does not exist",
                )?;
                check(
                    self.module.elements[elem_idx as usize] == element_type,
                    "type mismatch",
                )?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
            }
            // elem.drop
            13 => {
                check(policy::BULK_MEMORY, "Bulk memory not enabled")?;
                let x = self.code.varuint32()?;
                check(
                    (x as usize) < self.module.elements.len(),
                    "elem segment does not exist",
                )?;
            }
            // table.copy
            14 => {
                check(policy::BULK_MEMORY, "Bulk memory not enabled")?;
                check(!self.module.tables.is_empty(), "table.copy requires table")?;
                let dst_table = self.code.varuint32()?;
                let src_table = self.code.varuint32()?;
                let dst = self.table_type(dst_table, "table.copy dst table index out of range")?;
                let src = self.table_type(src_table, "table.copy src table index out of range")?;
                check(dst == src, "type mismatch")?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(I32)?;
            }
            // table.grow
            15 => {
                let table_idx = self.code.varuint32()?;
                let element_type =
                    self.table_type(table_idx, "table.grow table index out of range")?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(element_type)?;
                self.op_stack.push(I32)?;
            }
            // table.size
            16 => {
                let table_idx = self.code.varuint32()?;
                self.table_type(table_idx, "table.size table index out of range")?;
                self.op_stack.push(I32)?;
            }
            // table.fill
            17 => {
                let table_idx = self.code.varuint32()?;
                let element_type =
                    self.table_type(table_idx, "table.fill table index out of range")?;
                self.op_stack.pop(I32)?;
                self.op_stack.pop(element_type)?;
                self.op_stack.pop(I32)?;
            }
            // Wide arithmetic: i64.add128, i64.sub128 take four i64 and
            // i64.mul_wide_s, i64.mul_wide_u two; each gives two.
            sub @ 19..=22 => {
                let operands = if sub <= 20 { 4 } else { 2 };
                for _ in 0..operands {
                    self.op_stack.pop(I64)?;
                }
                self.op_stack.push(I64)?;
                self.op_stack.push(I64)?;
            }
            _ => return Err(Fail::Psizam("Illegal instruction")),
        }
        Ok(())
    }

    fn datacount(&self, missing: &'static str) -> R<u32> {
        self.module.datacount.ok_or(Fail::Psizam(missing))
    }

    /// The 0xFD instructions (parser.hpp:2621)
    fn vector(&mut self) -> R<()> {
        check(policy::SIMD, "SIMD not enabled")?;
        let simd_opcode = self.code.varuint32()?;
        self.notes.vector(simd_opcode);
        check(
            simd_opcode < 0x100 || policy::RELAXED_SIMD,
            "relaxed SIMD not enabled",
        )?;
        if simd_opcode == tables::V128_CONST {
            self.code.raw(16)?;
            return self.op_stack.push(V128);
        }
        if simd_opcode == tables::I8X16_SHUFFLE {
            let lanes = self.code.rest();
            self.code.advance(16)?;
            for &lane in &lanes[..16] {
                check(lane < 32, "shuffle laneidx must be less than 32")?;
            }
            self.op_stack.pop(V128)?;
            self.op_stack.pop(V128)?;
            return self.op_stack.push(V128);
        }
        match tables::vector(simd_opcode) {
            Some(Vector::Num { pops, push }) => {
                for &ty in pops {
                    self.op_stack.pop(ty)?;
                }
                if let Some(ty) = push {
                    self.op_stack.push(ty)?;
                }
            }
            Some(Vector::Load { max_align }) => {
                check(self.has_memory(), "load requires memory")?;
                self.memarg(max_align, "load offset too large.")?;
                self.op_stack.pop(I32)?;
                self.op_stack.push(V128)?;
            }
            Some(Vector::Store { max_align }) => {
                check(self.has_memory(), "store requires memory")?;
                self.memarg(max_align, "store offset too large.")?;
                self.op_stack.pop(V128)?;
                self.op_stack.pop(I32)?;
            }
            Some(Vector::LoadLane { max_align }) => {
                check(self.has_memory(), "load requires memory")?;
                let alignment = self.code.varuint32()?;
                let offset = self.code.varuint32()?;
                let lane = self.code.next()?;
                self.check_memarg(alignment, offset, max_align, "load offset too large.")?;
                check(
                    u32::from(lane) < (1u32 << (4 - max_align)),
                    "laneidx out of bounds",
                )?;
                self.op_stack.pop(V128)?;
                self.op_stack.pop(I32)?;
                self.op_stack.push(V128)?;
            }
            Some(Vector::StoreLane { max_align }) => {
                check(self.has_memory(), "store requires memory")?;
                let alignment = self.code.varuint32()?;
                let offset = self.code.varuint32()?;
                let lane = self.code.next()?;
                self.check_memarg(alignment, offset, max_align, "store offset too large.")?;
                check(
                    u32::from(lane) < (1u32 << (4 - max_align)),
                    "laneidx out of bounds",
                )?;
                self.op_stack.pop(V128)?;
                self.op_stack.pop(I32)?;
            }
            Some(Vector::Extract { ty, lanes }) => {
                let laneidx = self.code.next()?;
                check(laneidx < lanes, "laneidx must be smaller than dim(shape)")?;
                self.op_stack.pop(V128)?;
                self.op_stack.push(ty)?;
            }
            Some(Vector::Replace { ty, lanes }) => {
                let laneidx = self.code.next()?;
                check(laneidx < lanes, "laneidx must be smaller than dim(shape)")?;
                self.op_stack.pop(ty)?;
                self.op_stack.pop(V128)?;
                self.op_stack.push(V128)?;
            }
            None => return Err(Fail::Psizam("Illegal instruction")),
        }
        Ok(())
    }

    /// The 0xFE instructions (parser.hpp:3293; `atomic_access_size` and
    /// `atomic_value_is_i64` are in psizam/detail/opcodes.hpp).
    fn atomic(&mut self) -> R<()> {
        check(policy::ATOMICS, "atomics not enabled")?;
        let sub = self.code.varuint32()?;
        self.notes.atomic(sub);
        check(
            sub <= 3 || (0x10..=0x4e).contains(&sub),
            "Illegal atomic instruction",
        )?;
        if sub == 3 {
            // atomic.fence
            return check(self.code.next()? == 0, "atomic.fence must have 0x00 byte");
        }
        check(self.has_memory(), "atomic instruction requires memory")?;
        let align = self.code.varuint32()?;
        // `parse_memarg_offset`
        let offset = self.code.varuint32()?;
        check(
            !self.memory16 || offset <= MEMORY16_ADDRESS_MASK,
            "memory16 offset too large",
        )?;
        const SIZES: [u32; 7] = [4, 8, 1, 2, 1, 2, 4];
        let width = match sub {
            0..=2 => {
                if sub == 2 {
                    8
                } else {
                    4
                }
            }
            0x10..=0x16 => SIZES[(sub - 0x10) as usize],
            0x17..=0x1d => SIZES[(sub - 0x17) as usize],
            _ => SIZES[((sub - 0x1e) % 7) as usize],
        };
        check(
            align < 4 && (1u32 << align) == width,
            "atomic alignment must equal access size",
        )?;
        let is_i64 = match sub {
            0..=3 => sub == 2,
            0x10..=0x16 => sub == 0x11 || sub >= 0x14,
            0x17..=0x1d => sub == 0x18 || sub >= 0x1b,
            _ => {
                let kind = (sub - 0x1e) % 7;
                kind == 1 || kind >= 4
            }
        };
        let value_type = if is_i64 { I64 } else { I32 };
        if sub == 0 {
            // memory.atomic.notify: the count
            self.op_stack.pop(I32)?;
        } else if sub == 1 || sub == 2 {
            // memory.atomic.wait32, wait64: the timeout, the expected value
            self.op_stack.pop(I64)?;
            self.op_stack.pop(value_type)?;
        } else if sub >= 0x17 {
            if sub >= 0x48 {
                self.op_stack.pop(value_type)?; // replacement
            }
            self.op_stack.pop(value_type)?; // stored or combined value, or expected
        }
        self.op_stack.pop(I32)?;
        if sub <= 2 {
            self.op_stack.push(I32)?;
        } else if !(0x17..=0x1d).contains(&sub) {
            self.op_stack.push(value_type)?;
        }
        Ok(())
    }
}
