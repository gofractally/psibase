#!/usr/bin/env python3
"""Writes src/admission/tables.rs: the operand signatures of the instructions psizam's
parser validates by table (its UNOP/BINOP/CASTOP/EXTENDOP/LOAD_OP/STORE_OP,
lane and NUMERIC_OP macros and its relaxed-SIMD cases), read from psizam's own
sources so that nothing is transcribed by hand.

    tools/gen_tables.py /path/to/psizam > src/admission/tables.rs

Reads include/psizam/detail/parser.hpp (which instruction pops and pushes
what) and include/psizam/detail/opcodes_def.hpp (which number an instruction
name has). Fails if a name has no number or two instructions get one number.
Standard library only.
"""

import re
import subprocess
import sys

root = sys.argv[1]
parser = open(root + "/include/psizam/detail/parser.hpp").read()
defs = open(root + "/include/psizam/detail/opcodes_def.hpp").read()
commit = subprocess.run(["git", "-C", root, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()

# name -> number, separately for the one-byte opcodes, the 0xFD ones and the 0xFC ones
groups = {}
current = None
for line in defs.splitlines():
    m = re.match(r"#define (PSIZAM_\w+)\(opcode_macro\)", line)
    if m:
        current = m.group(1)
        groups[current] = {}
        continue
    if line.startswith("#define") or line.startswith("/*"):
        current = None
    if current:
        for name, value in re.findall(r"opcode_macro\((\w+)\s*,\s*(0x[0-9A-Fa-f]+|\d+)\)", line):
            groups[current][name] = int(value, 0)
scalar_numbers, vec_numbers, ext_numbers = {}, {}, {}
for group, names in groups.items():
    if group in ("PSIZAM_DATA_OPS", "PSIZAM_EXT_OPS"):
        target = ext_numbers
    elif group.startswith("PSIZAM_VEC_"):
        target = vec_numbers
    else:
        target = scalar_numbers
    for name, value in names.items():
        assert name not in target, name
        target[name] = value

TYPES = {"i32": "I32", "i64": "I64", "f32": "F32", "f64": "F64", "v128": "V128"}

begin = parser.index("#define UNOP(opname)")
vector = parser.index("case opcodes::vector_prefix", begin)
ext = parser.index("case opcodes::ext_prefix", vector)

scalar = {}  # number -> (rust expression, name)


def put(table, number, entry, name):
    assert number not in table, (name, hex(number), table[number])
    table[number] = (entry, name)


def num(pops, push):
    return "Num { pops: &[%s], push: %s }" % (
        ", ".join(TYPES[p] for p in pops), "Some(%s)" % TYPES[push] if push else "None")


# LOAD_OP / STORE_OP before the vector prefix are the one-byte ones.
for kind, name, align, ty in re.findall(r"^\s*(LOAD_OP|STORE_OP)\((\w+), (\d), (\w+)\)", parser[:begin], re.M):
    put(scalar, scalar_numbers[name],
        "%s { max_align: %s, ty: %s }" % ("Load" if kind == "LOAD_OP" else "Store", align, TYPES[ty]), name)

a = r = None
for line in parser[begin:vector].splitlines():
    line = line.strip()
    m = re.match(r"#define ([AR]) (\w+)$", line)
    if m:
        if m.group(1) == "A":
            a = m.group(2)
        else:
            r = m.group(2)
        continue
    m = re.match(r"#undef ([AR])$", line)
    if m:
        if m.group(1) == "A":
            a = None
        else:
            r = None
        continue
    result = a if r == "A" else r
    m = re.match(r"UNOP\((\w+)\)$", line)
    if m:
        put(scalar, scalar_numbers[m.group(1)], num([a], result), m.group(1))
        continue
    m = re.match(r"BINOP\((\w+)\)$", line)
    if m:
        put(scalar, scalar_numbers[m.group(1)], num([a, a], result), m.group(1))
        continue
    m = re.match(r"CASTOP\((\w+), (\w+), (\w+)\)$", line)
    if m:
        name = "%s_%s_%s" % m.groups()
        put(scalar, scalar_numbers[name], num([m.group(3)], m.group(1)), name)
        continue
    m = re.match(r"EXTENDOP\((\w+), (\w+)\)$", line)
    if m:
        name = "%s_%s" % m.groups()
        put(scalar, scalar_numbers[name], num([m.group(1)], m.group(1)), name)
        continue
    assert not re.match(r"(UNOP|BINOP|CASTOP|EXTENDOP)\(", line), line

vec = {}
body = parser[vector:ext]
for kind, name, align, ty in re.findall(r"^\s*(LOAD_OP|STORE_OP)\((\w+), (\d), (\w+)\)", body, re.M):
    put(vec, vec_numbers[name],
        "%s { max_align: %s }" % ("Load" if kind == "LOAD_OP" else "Store", align), name)
for kind, name, align, ty in re.findall(r"^\s*(LOADLANE_OP|STORELANE_OP)\((\w+), (\d), (\w+)\)", body, re.M):
    put(vec, vec_numbers[name],
        "%s { max_align: %s }" % ("LoadLane" if kind == "LOADLANE_OP" else "StoreLane", align), name)
for kind, name, ty, lanes in re.findall(r"^\s*(EXTRACT_LANE_OP|REPLACE_LANE_OP)\((\w+), (\w+), (\d+)\)", body, re.M):
    put(vec, vec_numbers[name],
        "%s { ty: %s, lanes: %s }" % ("Extract" if kind == "EXTRACT_LANE_OP" else "Replace", TYPES[ty], lanes), name)
for name, inputs, outputs in re.findall(r"^\s*NUMERIC_OP\((\w+), \(([\w, ]*)\), \(([\w, ]*)\)\)", body, re.M):
    inputs = [x.strip() for x in inputs.split(",") if x.strip()]
    outputs = [x.strip() for x in outputs.split(",") if x.strip()]
    # INPUTS_1(t0) pops t0; INPUTS_2(t0, t1) pops t1 then t0; INPUTS_3(t0, t1, t2)
    # pops t2, then INPUTS_2(t1, t0): t0, then t1.
    if len(inputs) == 3:
        pops = [inputs[2], inputs[0], inputs[1]]
    else:
        pops = list(reversed(inputs))
    assert len(outputs) <= 1
    put(vec, vec_numbers[name], num(pops, outputs[0] if outputs else None), name)
count_numeric = len(re.findall(r"^\s*NUMERIC_OP\(", body, re.M))
assert count_numeric == len([1 for e, _ in vec.values() if e.startswith("Num")]), "a NUMERIC_OP line was not understood"

# The relaxed-SIMD cases are written out: `case 0x1NN:` labels, then pops and pushes.
relaxed = body[body.index("// ── Relaxed SIMD"):body.index("default: PSIZAM_ASSERT(false, wasm_parse_exception, \"Illegal instruction\");")]
labels = []
pops = []
push = None
for line in relaxed.splitlines():
    line = line.strip()
    m = re.match(r"case (0x[0-9A-Fa-f]+):", line)
    if m:
        labels.append(int(m.group(1), 16))
        continue
    pops += re.findall(r"op_stack\.pop\(types::(\w+)\)", line)
    for t in re.findall(r"op_stack\.push\(types::(\w+)\)", line):
        assert push is None
        push = t
    if line == "break;":
        assert labels and pops and push, (labels, pops, push)
        for label in labels:
            put(vec, label, num(pops, push), "relaxed 0x%x" % label)
        labels, pops, push = [], [], None
assert not labels

# The parser handles these two 0xFD instructions in code of their own.
V128_CONST = vec_numbers["v128_const"]
I8X16_SHUFFLE = vec_numbers["i8x16_shuffle"]
assert V128_CONST not in vec and I8X16_SHUFFLE not in vec

out = []
out.append("// @generated by tools/gen_tables.py from psizam %s. Do not edit." % commit)
out.append("// include/psizam/detail/parser.hpp says what each instruction pops and pushes,")
out.append("// include/psizam/detail/opcodes_def.hpp what number it has.")
out.append("")
out.append("pub(crate) const I32: u8 = 0x7f;")
out.append("pub(crate) const I64: u8 = 0x7e;")
out.append("pub(crate) const F32: u8 = 0x7d;")
out.append("pub(crate) const F64: u8 = 0x7c;")
out.append("pub(crate) const V128: u8 = 0x7b;")
out.append("")
out.append("/// `pops` is in the order the parser pops (the last operand first).")
out.append("#[derive(Clone, Copy)]")
out.append("pub(crate) enum Scalar {")
out.append("    Num { pops: &'static [u8], push: Option<u8> },")
out.append("    Load { max_align: u32, ty: u8 },")
out.append("    Store { max_align: u32, ty: u8 },")
out.append("}")
out.append("")
out.append("#[derive(Clone, Copy)]")
out.append("pub(crate) enum Vector {")
out.append("    Num { pops: &'static [u8], push: Option<u8> },")
out.append("    Load { max_align: u32 },")
out.append("    Store { max_align: u32 },")
out.append("    LoadLane { max_align: u32 },")
out.append("    StoreLane { max_align: u32 },")
out.append("    Extract { ty: u8, lanes: u8 },")
out.append("    Replace { ty: u8, lanes: u8 },")
out.append("}")
out.append("")
out.append("pub(crate) const V128_CONST: u32 = %d;" % V128_CONST)
out.append("pub(crate) const I8X16_SHUFFLE: u32 = %d;" % I8X16_SHUFFLE)
out.append("")
out.append("/// The one-byte instructions validated by table (%d)." % len(scalar))
out.append("pub(crate) fn scalar(op: u8) -> Option<Scalar> {")
out.append("    use Scalar::*;")
out.append("    Some(match op {")
for number in sorted(scalar):
    entry, name = scalar[number]
    out.append("        0x%02x => %s, // %s" % (number, entry, name))
out.append("        _ => return None,")
out.append("    })")
out.append("}")
out.append("")
out.append("/// The 0xFD instructions validated by table (%d)." % len(vec))
out.append("pub(crate) fn vector(op: u32) -> Option<Vector> {")
out.append("    use Vector::*;")
out.append("    Some(match op {")
for number in sorted(vec):
    entry, name = vec[number]
    out.append("        0x%02x => %s, // %s" % (number, entry, name))
out.append("        _ => return None,")
out.append("    })")
out.append("}")
print("\n".join(out))
print("// one-byte: %d, 0xFD: %d" % (len(scalar), len(vec)), file=sys.stderr)
# What the hand-written part of body.rs must agree with.
for name in ("memory_init", "data_drop", "memory_copy", "memory_fill", "table_init", "elem_drop",
             "table_copy", "table_grow", "table_size", "table_fill", "i32_trunc_sat_f32_s",
             "i64_trunc_sat_f64_u", "i64_add128", "i64_sub128", "i64_mul_wide_s", "i64_mul_wide_u"):
    print("// ext %s = %d" % (name, ext_numbers[name]), file=sys.stderr)
for name in ("unreachable", "nop", "block", "loop", "if_", "else_", "end", "br", "br_if", "br_table",
             "return_", "call", "call_indirect", "drop", "select", "typed_select", "get_local",
             "set_local", "tee_local", "get_global", "set_global", "table_get", "table_set",
             "current_memory", "grow_memory", "i32_const", "i64_const", "f32_const", "f64_const",
             "ref_null", "ref_is_null", "ref_func", "ext_prefix", "vector_prefix", "atomic_prefix",
             "try_", "catch_", "throw_", "rethrow_", "throw_ref_", "catch_all_", "delegate_", "try_table_"):
    print("// op %s = 0x%02x" % (name, scalar_numbers[name]), file=sys.stderr)
