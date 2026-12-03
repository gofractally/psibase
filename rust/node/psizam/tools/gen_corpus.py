#!/usr/bin/env python3
"""Writes the generated part of the test corpus of psizam's engine.

    tools/gen_corpus.py            # from rust/node/psizam

Writes tests/corpus/{arith,float,simd,relaxed,stack}.wat and
tests/corpus/generated-cases.txt. The hand-written modules (memory, table,
traps, loops, host, ...) and their cases (tests/corpus/cases.txt) are not
touched. The output is committed; this script only says where it came from.

A case is one line, `group | options | module.wat | steps`: one run of the
scenario runner (`psizam::engine::testing::run_scenario`, and its C++ twin
`cpp-reference/engine/vm-reference`) with those options, that module and those steps.
"""

import os

HERE = os.path.dirname(os.path.abspath(__file__))
CORPUS = os.path.join(HERE, "..", "tests", "corpus")

cases = []


def case(group, options, module, steps):
    cases.append(f"{group} | {options} | {module} | {' '.join(steps)}")


def chunks(items, n):
    for i in range(0, len(items), n):
        yield items[i:i + n]


# ── integers ────────────────────────────────────────────────────────────────

I32 = [0, 1, -1, 2, 7, -7, 31, 32, 33, 0x7fffffff, -0x80000000, 0x55555555, -0x12345678]
I64 = [0, 1, -1, 2, 7, -7, 63, 64, 65, 0x7fffffffffffffff, -0x8000000000000000, 0x123456789abcdef, -0x123456789abcdef]

INT_BINARY = ["add", "sub", "mul", "div_s", "div_u", "rem_s", "rem_u", "and", "or", "xor",
              "shl", "shr_s", "shr_u", "rotl", "rotr"]
INT_COMPARE = ["eq", "ne", "lt_s", "lt_u", "gt_s", "gt_u", "le_s", "le_u", "ge_s", "ge_u"]
INT_UNARY = ["clz", "ctz", "popcnt"]


def gen_arith():
    out = ["(module"]
    for ty, values in (("i32", I32), ("i64", I64)):
        for op in INT_BINARY:
            out.append(f'  (func (export "{ty}.{op}") (param {ty} {ty}) (result {ty}) '
                       f'({ty}.{op} (local.get 0) (local.get 1)))')
            steps = [f"call:{ty}.{op}:{ty}:{a},{ty}:{b}" for a in values for b in values]
            case("arith", "", "arith.wat", steps)
        for op in INT_COMPARE:
            out.append(f'  (func (export "{ty}.{op}") (param {ty} {ty}) (result i32) '
                       f'({ty}.{op} (local.get 0) (local.get 1)))')
        steps = [f"call:{ty}.{op}:{ty}:{a},{ty}:{b}"
                 for op in INT_COMPARE for a in values[:8] for b in values[6:]]
        case("arith", "", "arith.wat", steps)
        for op in INT_UNARY + ["extend8_s", "extend16_s"] + (["extend32_s"] if ty == "i64" else []):
            out.append(f'  (func (export "{ty}.{op}") (param {ty}) (result {ty}) '
                       f'({ty}.{op} (local.get 0)))')
        out.append(f'  (func (export "{ty}.eqz") (param {ty}) (result i32) ({ty}.eqz (local.get 0)))')
        steps = [f"call:{ty}.{op}:{ty}:{a}"
                 for op in INT_UNARY + ["extend8_s", "extend16_s", "eqz"] for a in values + [0x80, 0x8000, 0xff7f]]
        case("arith", "", "arith.wat", steps)
    out.append('  (func (export "i32.wrap_i64") (param i64) (result i32) (i32.wrap_i64 (local.get 0)))')
    out.append('  (func (export "i64.extend_i32_s") (param i32) (result i64) (i64.extend_i32_s (local.get 0)))')
    out.append('  (func (export "i64.extend_i32_u") (param i32) (result i64) (i64.extend_i32_u (local.get 0)))')
    case("arith", "", "arith.wat",
         [f"call:i32.wrap_i64:i64:{a}" for a in I64] +
         [f"call:i64.extend_i32_s:i32:{a}" for a in I32] +
         [f"call:i64.extend_i32_u:i32:{a}" for a in I32] +
         [f"call:i64.extend32_s:i64:{a}" for a in I64])
    # Wide arithmetic: always on in the engine.
    out.append('  (func (export "i64.add128") (param i64 i64 i64 i64) (result i64 i64) '
               '(i64.add128 (local.get 0) (local.get 1) (local.get 2) (local.get 3)))')
    out.append('  (func (export "i64.sub128") (param i64 i64 i64 i64) (result i64 i64) '
               '(i64.sub128 (local.get 0) (local.get 1) (local.get 2) (local.get 3)))')
    out.append('  (func (export "i64.mul_wide_s") (param i64 i64) (result i64 i64) '
               '(i64.mul_wide_s (local.get 0) (local.get 1)))')
    out.append('  (func (export "i64.mul_wide_u") (param i64 i64) (result i64 i64) '
               '(i64.mul_wide_u (local.get 0) (local.get 1)))')
    wide = [0, 1, -1, 0x7fffffffffffffff, -0x8000000000000000, 0x123456789abcdef]
    case("arith", "", "arith.wat",
         [f"call:i64.{op}:i64:{a},i64:{b},i64:{c},i64:{d}"
          for op in ("add128", "sub128") for a in wide[:4] for b in wide[1:5] for c in wide[2:] for d in wide[:3]])
    case("arith", "", "arith.wat",
         [f"call:i64.{op}:i64:{a},i64:{b}" for op in ("mul_wide_s", "mul_wide_u") for a in wide for b in wide])
    out.append(")")
    return "\n".join(out) + "\n"


# ── scalar floats ───────────────────────────────────────────────────────────

F32 = ["00000000", "80000000", "3f800000", "bf800000", "7f800000", "ff800000",
       "7fc00000", "ffc00000", "7fa00001", "7fc12345", "ffc54321", "ff800001",
       "00000001", "7f7fffff", "3fc00000", "40200000", "c0200000", "3f000000",
       "4b800000", "4f000000", "cf000000", "4f800000", "5f000000", "df000000", "bf000000"]
F64 = ["0000000000000000", "8000000000000000", "3ff0000000000000", "bff0000000000000",
       "7ff0000000000000", "fff0000000000000", "7ff8000000000000", "fff8000000000000",
       "7ff4000000000001", "7ff8000012345678", "fff8000087654321", "fff0000000000001",
       "0000000000000001", "7fefffffffffffff", "3ff8000000000000", "4004000000000000",
       "c004000000000000", "3fe0000000000000", "41e0000000000000", "c1e0000000000000",
       "41f0000000000000", "43e0000000000000", "c3e0000000000000", "43f0000000000000",
       "bfe0000000000000"]
FLOAT_BINARY = ["add", "sub", "mul", "div", "min", "max", "copysign"]
FLOAT_UNARY = ["abs", "neg", "sqrt", "ceil", "floor", "trunc", "nearest"]
FLOAT_COMPARE = ["eq", "ne", "lt", "gt", "le", "ge"]


def gen_float():
    out = ["(module", "  (memory 1)"]
    for ty, values in (("f32", F32), ("f64", F64)):
        for op in FLOAT_BINARY:
            out.append(f'  (func (export "{ty}.{op}") (param {ty} {ty}) (result {ty}) '
                       f'({ty}.{op} (local.get 0) (local.get 1)))')
            steps = [f"call:{ty}.{op}:{ty}:{a},{ty}:{b}" for a in values[:16] for b in values[:16]]
            case("float", "", "float.wat", steps)
            case("float", "--profile performance", "float.wat", steps[::3])
        for op in FLOAT_COMPARE:
            out.append(f'  (func (export "{ty}.{op}") (param {ty} {ty}) (result i32) '
                       f'({ty}.{op} (local.get 0) (local.get 1)))')
        case("float", "", "float.wat",
             [f"call:{ty}.{op}:{ty}:{a},{ty}:{b}" for op in FLOAT_COMPARE for a in values[:9] for b in values[:9]])
        for op in FLOAT_UNARY:
            out.append(f'  (func (export "{ty}.{op}") (param {ty}) (result {ty}) ({ty}.{op} (local.get 0)))')
        steps = [f"call:{ty}.{op}:{ty}:{a}" for op in FLOAT_UNARY for a in values]
        case("float", "", "float.wat", steps)
        case("float", "--profile performance", "float.wat", steps)
        # a * b + c: two instructions are never fused, under either profile.
        out.append(f'  (func (export "{ty}.muladd") (param {ty} {ty} {ty}) (result {ty}) '
                   f'({ty}.add ({ty}.mul (local.get 0) (local.get 1)) (local.get 2)))')
        # Through memory and through a local: NaN payloads are stored as given.
        size = 4 if ty == "f32" else 8
        out.append(f'  (func (export "{ty}.store_load") (param {ty}) (result {ty}) '
                   f'({ty}.store (i32.const 64) (local.get 0)) ({ty}.load (i32.const 64)))')
        out.append(f'  (func (export "{ty}.select") (param {ty} {ty} i32) (result {ty}) '
                   f'(select (local.get 0) (local.get 1) (local.get 2)))')
        case("float", "", "float.wat",
             [f"call:{ty}.store_load:{ty}:{a}" for a in values] +
             [f"call:{ty}.select:{ty}:{a},{ty}:{values[6]},i32:{c}" for a in values[6:12] for c in (0, 1)])
        _ = size
    # Fused and unfused differ on these: (1 + e)^2 - (1 + 2e).
    madd = [("f32", "3f800800", "3f800800", "bf801000"), ("f64", "3ff0000002000000", "3ff0000002000000", "bff0000004000000")]
    for options in ("", "--profile performance"):
        case("float", options, "float.wat", [f"call:{ty}.muladd:{ty}:{a},{ty}:{b},{ty}:{c}" for ty, a, b, c in madd])
    # Conversions.
    conversions = []
    for dst in ("i32", "i64"):
        for src, values in (("f32", F32), ("f64", F64)):
            for sign in ("s", "u"):
                for kind in ("trunc", "trunc_sat"):
                    name = f"{dst}.{kind}_{src}_{sign}"
                    out.append(f'  (func (export "{name}") (param {src}) (result {dst}) ({name} (local.get 0)))')
                    conversions += [f"call:{name}:{src}:{a}" for a in values]
    for dst in ("f32", "f64"):
        for src, values in (("i32", I32), ("i64", I64)):
            for sign in ("s", "u"):
                name = f"{dst}.convert_{src}_{sign}"
                out.append(f'  (func (export "{name}") (param {src}) (result {dst}) ({name} (local.get 0)))')
                conversions += [f"call:{name}:{src}:{a}" for a in values]
    out.append('  (func (export "f64.promote_f32") (param f32) (result f64) (f64.promote_f32 (local.get 0)))')
    out.append('  (func (export "f32.demote_f64") (param f64) (result f32) (f32.demote_f64 (local.get 0)))')
    out.append('  (func (export "i32.reinterpret_f32") (param f32) (result i32) (i32.reinterpret_f32 (local.get 0)))')
    out.append('  (func (export "f32.reinterpret_i32") (param i32) (result f32) (f32.reinterpret_i32 (local.get 0)))')
    out.append('  (func (export "i64.reinterpret_f64") (param f64) (result i64) (i64.reinterpret_f64 (local.get 0)))')
    out.append('  (func (export "f64.reinterpret_i64") (param i64) (result f64) (f64.reinterpret_i64 (local.get 0)))')
    conversions += [f"call:f64.promote_f32:f32:{a}" for a in F32]
    conversions += [f"call:f32.demote_f64:f64:{a}" for a in F64]
    conversions += [f"call:i32.reinterpret_f32:f32:{a}" for a in F32[6:12]]
    conversions += [f"call:i64.reinterpret_f64:f64:{a}" for a in F64[6:12]]
    conversions += [f"call:f32.reinterpret_i32:i32:{a}" for a in (0x7fa00001, -1, 0x7fc00000)]
    conversions += [f"call:f64.reinterpret_i64:i64:{a}" for a in (0x7ff4000000000001, -1)]
    for part in chunks(conversions, 150):
        case("float", "", "float.wat", part)
    out.append(")")
    return "\n".join(out) + "\n"


# ── SIMD ────────────────────────────────────────────────────────────────────

def le(hex_be):
    """Big-endian hex of one lane to its bytes in memory order."""
    return "".join(reversed([hex_be[i:i + 2] for i in range(0, len(hex_be), 2)]))


def v_f32(*lanes):
    return "".join(le(x) for x in lanes)


def v_f64(*lanes):
    return "".join(le(x) for x in lanes)


V_F32 = [
    v_f32("3f800000", "7fa00001", "80000000", "7f800000"),
    v_f32("7fc12345", "40200000", "ff800000", "00000000"),
    v_f32("ffc54321", "bf800000", "7fc00000", "3fc00000"),
    v_f32("00000000", "80000000", "00000001", "7f7fffff"),
    v_f32("ff800001", "ffc00000", "3f000000", "bf000000"),
    v_f32("4f000000", "cf000000", "4f800000", "c0200000"),
    v_f32("3f800800", "3f800800", "40490fdb", "c1200000"),
    v_f32("bf801000", "3f800000", "7f800000", "ff800000"),
]
V_F64 = [
    v_f64("3ff0000000000000", "7ff4000000000001"),
    v_f64("7ff8000012345678", "c004000000000000"),
    v_f64("fff8000087654321", "8000000000000000"),
    v_f64("0000000000000000", "7ff0000000000000"),
    v_f64("fff0000000000001", "fff0000000000000"),
    v_f64("41e0000000000000", "c1e0000000000000"),
    v_f64("3ff0000008000000", "43f0000000000000"),
    v_f64("bff0000010000000", "3fe0000000000000"),
]
V_INT = [
    "000102030405060708090a0b0c0d0e0f",
    "ffffffffffffffffffffffffffffffff",
    "80007fff0080ff7f000080ff7f008001",
    "00000000000000000000000000000000",
    "0f1e2d3c4b5a69788796a5b4c3d2e1f0",
    "ff00ff00ff00ff0000ff00ff00ff00ff",
    "1020304050607080f0e0d0c0b0a09080",
    "7f7f7f7f808080800000ffff7fff8000",
]

SIMD_F_BINARY = ["add", "sub", "mul", "div", "min", "max", "pmin", "pmax"]
SIMD_F_UNARY = ["abs", "neg", "sqrt", "ceil", "floor", "trunc", "nearest"]
SIMD_F_COMPARE = ["eq", "ne", "lt", "gt", "le", "ge"]
SIMD_INT = [
    ("i8x16.swizzle", 2), ("i8x16.add_sat_s", 2), ("i8x16.add_sat_u", 2), ("i8x16.sub_sat_s", 2),
    ("i8x16.sub_sat_u", 2), ("i8x16.avgr_u", 2), ("i8x16.min_s", 2), ("i8x16.max_u", 2),
    ("i8x16.narrow_i16x8_s", 2), ("i8x16.narrow_i16x8_u", 2), ("i8x16.popcnt", 1), ("i8x16.abs", 1),
    ("i8x16.neg", 1), ("i16x8.q15mulr_sat_s", 2), ("i16x8.mul", 2), ("i16x8.add_sat_s", 2),
    ("i16x8.extmul_low_i8x16_s", 2), ("i16x8.extmul_high_i8x16_u", 2),
    ("i16x8.extadd_pairwise_i8x16_s", 1), ("i16x8.narrow_i32x4_s", 2), ("i32x4.dot_i16x8_s", 2),
    ("i32x4.mul", 2), ("i32x4.extend_low_i16x8_s", 1), ("i32x4.extend_high_i16x8_u", 1),
    ("i64x2.mul", 2), ("i64x2.abs", 1), ("i64x2.extmul_low_i32x4_u", 2), ("v128.and", 2),
    ("v128.andnot", 2), ("v128.or", 2), ("v128.xor", 2), ("v128.not", 1), ("i8x16.eq", 2),
    ("i16x8.lt_s", 2), ("i32x4.gt_u", 2), ("i64x2.ge_s", 2),
]
SIMD_CONVERT = [
    ("i32x4.trunc_sat_f32x4_s", V_F32), ("i32x4.trunc_sat_f32x4_u", V_F32),
    ("i32x4.trunc_sat_f64x2_s_zero", V_F64), ("i32x4.trunc_sat_f64x2_u_zero", V_F64),
    ("f32x4.convert_i32x4_s", V_INT), ("f32x4.convert_i32x4_u", V_INT),
    ("f64x2.convert_low_i32x4_s", V_INT), ("f64x2.convert_low_i32x4_u", V_INT),
    ("f32x4.demote_f64x2_zero", V_F64), ("f64x2.promote_low_f32x4", V_F32),
]


def unary(name):
    return f'  (func (export "{name}") (param v128) (result v128) ({name} (local.get 0)))'


def binary(name):
    return f'  (func (export "{name}") (param v128 v128) (result v128) ({name} (local.get 0) (local.get 1)))'


def ternary(name):
    return (f'  (func (export "{name}") (param v128 v128 v128) (result v128) '
            f'({name} (local.get 0) (local.get 1) (local.get 2)))')


def gen_simd():
    out = ["(module", "  (memory 1)"]
    for shape, values in (("f32x4", V_F32), ("f64x2", V_F64)):
        for op in SIMD_F_BINARY + SIMD_F_COMPARE:
            out.append(binary(f"{shape}.{op}"))
        for op in SIMD_F_BINARY:
            steps = [f"call:{shape}.{op}:v128:{a},v128:{b}" for a in values for b in values]
            case("simd", "", "simd.wat", steps)
            case("simd", "--profile performance", "simd.wat", steps[::5])
        case("simd", "", "simd.wat",
             [f"call:{shape}.{op}:v128:{a},v128:{b}" for op in SIMD_F_COMPARE for a in values[:5] for b in values[:5]])
        for op in SIMD_F_UNARY:
            out.append(unary(f"{shape}.{op}"))
        steps = [f"call:{shape}.{op}:v128:{a}" for op in SIMD_F_UNARY for a in values]
        case("simd", "", "simd.wat", steps)
        case("simd", "--profile performance", "simd.wat", steps)
    steps = []
    for name, arity in SIMD_INT:
        out.append(unary(name) if arity == 1 else binary(name))
        if arity == 1:
            steps += [f"call:{name}:v128:{a}" for a in V_INT]
        else:
            steps += [f"call:{name}:v128:{a},v128:{b}" for a in V_INT for b in V_INT[::2]]
    for part in chunks(steps, 160):
        case("simd", "", "simd.wat", part)
    steps = []
    for name, values in SIMD_CONVERT:
        out.append(unary(name))
        steps += [f"call:{name}:v128:{a}" for a in values]
    case("simd", "", "simd.wat", steps)
    # Lanes, shuffles, bitselect, and a NaN through memory and a constant.
    out.append('  (func (export "shuffle") (param v128 v128) (result v128) '
               '(i8x16.shuffle 0 17 2 19 4 21 6 23 8 25 10 27 12 29 14 31 (local.get 0) (local.get 1)))')
    out.append(ternary("v128.bitselect"))
    out.append('  (func (export "f32x4.splat") (param f32) (result v128) (f32x4.splat (local.get 0)))')
    out.append('  (func (export "f64x2.splat") (param f64) (result v128) (f64x2.splat (local.get 0)))')
    out.append('  (func (export "f32x4.extract1") (param v128) (result f32) (f32x4.extract_lane 1 (local.get 0)))')
    out.append('  (func (export "f64x2.extract1") (param v128) (result f64) (f64x2.extract_lane 1 (local.get 0)))')
    out.append('  (func (export "f32x4.replace2") (param v128 f32) (result v128) '
               '(f32x4.replace_lane 2 (local.get 0) (local.get 1)))')
    out.append('  (func (export "store_load") (param v128) (result v128) '
               '(v128.store (i32.const 32) (local.get 0)) (v128.load (i32.const 32)))')
    out.append('  (func (export "const_nan") (result v128) '
               '(f32x4.add (v128.const i32x4 0x7fa00001 0x3f800000 0xffc54321 0x7f800000) '
               '(v128.const i32x4 0x3f800000 0x7fc12345 0x3f800000 0xff800000)))')
    out.append('  (func (export "any_true") (param v128) (result i32) (v128.any_true (local.get 0)))')
    out.append('  (func (export "i8x16.bitmask") (param v128) (result i32) (i8x16.bitmask (local.get 0)))')
    out.append('  (func (export "i32x4.all_true") (param v128) (result i32) (i32x4.all_true (local.get 0)))')
    case("simd", "", "simd.wat",
         [f"call:shuffle:v128:{a},v128:{b}" for a in V_INT[:3] for b in V_INT[3:6]] +
         [f"call:v128.bitselect:v128:{a},v128:{b},v128:{c}" for a in V_F32[:3] for b in V_INT[:3] for c in V_INT[4:7]] +
         [f"call:f32x4.splat:f32:{a}" for a in F32[6:12]] +
         [f"call:f64x2.splat:f64:{a}" for a in F64[6:12]] +
         [f"call:f32x4.extract1:v128:{a}" for a in V_F32] +
         [f"call:f64x2.extract1:v128:{a}" for a in V_F64] +
         [f"call:f32x4.replace2:v128:{a},f32:7fa00001" for a in V_F32[:3]] +
         [f"call:store_load:v128:{a}" for a in V_F32 + V_F64] +
         ["call:const_nan"] +
         [f"call:{op}:v128:{a}" for op in ("any_true", "i8x16.bitmask", "i32x4.all_true") for a in V_INT])
    out.append(")")
    return "\n".join(out) + "\n"


# ── relaxed SIMD ────────────────────────────────────────────────────────────

RELAXED = [
    ("i8x16.relaxed_swizzle", 2, V_INT, V_INT),
    ("i32x4.relaxed_trunc_f32x4_s", 1, V_F32, None),
    ("i32x4.relaxed_trunc_f32x4_u", 1, V_F32, None),
    ("i32x4.relaxed_trunc_f64x2_s_zero", 1, V_F64, None),
    ("i32x4.relaxed_trunc_f64x2_u_zero", 1, V_F64, None),
    ("f32x4.relaxed_madd", 3, V_F32, V_F32),
    ("f32x4.relaxed_nmadd", 3, V_F32, V_F32),
    ("f64x2.relaxed_madd", 3, V_F64, V_F64),
    ("f64x2.relaxed_nmadd", 3, V_F64, V_F64),
    ("i8x16.relaxed_laneselect", 3, V_INT, V_INT),
    ("i16x8.relaxed_laneselect", 3, V_INT, V_INT),
    ("i32x4.relaxed_laneselect", 3, V_INT, V_INT),
    ("i64x2.relaxed_laneselect", 3, V_INT, V_INT),
    ("f32x4.relaxed_min", 2, V_F32, V_F32),
    ("f32x4.relaxed_max", 2, V_F32, V_F32),
    ("f64x2.relaxed_min", 2, V_F64, V_F64),
    ("f64x2.relaxed_max", 2, V_F64, V_F64),
    ("i16x8.relaxed_q15mulr_s", 2, V_INT, V_INT),
    ("i16x8.relaxed_dot_i8x16_i7x16_s", 2, V_INT, V_INT),
    ("i32x4.relaxed_dot_i8x16_i7x16_add_s", 3, V_INT, V_INT),
]


def gen_relaxed():
    out = ["(module"]
    for name, arity, a_values, b_values in RELAXED:
        out.append({1: unary, 2: binary, 3: ternary}[arity](name))
        if arity == 1:
            steps = [f"call:{name}:v128:{a}" for a in a_values]
        elif arity == 2:
            steps = [f"call:{name}:v128:{a},v128:{b}" for a in a_values for b in b_values]
        else:
            steps = [f"call:{name}:v128:{a},v128:{b},v128:{c}"
                     for a in a_values for b in b_values[::2] for c in a_values[1::2]]
        # Both profiles: they differ in relaxed madd and nmadd only.
        case("relaxed", "--profile strict", "relaxed.wat", steps)
        case("relaxed", "--profile performance", "relaxed.wat", steps)
    # The operands on which fused and unfused multiply-add differ.
    f32 = (v_f32("3f800800", "3f800800", "3f800800", "3f800000"),
           v_f32("3f800800", "bf800800", "3f800800", "3f800000"),
           v_f32("bf801000", "3f801000", "3f801000", "3f800000"))
    f64 = (v_f64("3ff0000002000000", "3ff0000002000000"),
           v_f64("3ff0000002000000", "bff0000002000000"),
           v_f64("bff0000004000000", "3ff0000004000000"))
    for options in ("--profile strict", "--profile performance"):
        case("relaxed", options, "relaxed.wat",
             [f"call:f32x4.relaxed_{op}:v128:{f32[0]},v128:{f32[1]},v128:{f32[2]}" for op in ("madd", "nmadd")] +
             [f"call:f64x2.relaxed_{op}:v128:{f64[0]},v128:{f64[1]},v128:{f64[2]}" for op in ("madd", "nmadd")])
    out.append(")")
    return "\n".join(out) + "\n"


# ── the stack budget ────────────────────────────────────────────────────────

BUMP = "(global.set $depth (i32.add (global.get $depth) (i32.const 1)))"


def gen_stack():
    live = 100
    pushes = " ".join(f"(i64.add (i64.extend_i32_u (global.get $depth)) (i64.const {i}))" for i in range(live))
    adds = " ".join(["i64.xor"] * (live - 1))
    big = 1000
    big_pushes = " ".join(f"(i64.add (i64.extend_i32_u (global.get $depth)) (i64.const {i}))" for i in range(big))
    big_adds = " ".join(["i64.xor"] * (big - 1))
    out = f"""(module
  ;; Each shape recurses without end, counting its calls in $depth; the test
  ;; reads how deep it got when the stack budget ran out.
  (type $void (func))
  (table 4 funcref)
  (elem (i32.const 0) $indirect)
  (global $depth (mut i32) (i32.const 0))
  (func (export "reset") (global.set $depth (i32.const 0)))
  (func (export "depth") (result i32) (global.get $depth))

  (func $bare (export "bare") {BUMP} (call $bare))
  (func $locals (export "locals") (local i32 i32 i32 i32 i64 i64 f32 f64) {BUMP} (call $locals))
  (func $vectors (export "vectors") (local v128 v128 v128) {BUMP} (call $vectors))
  (func (export "params")
    (call $params (i32.const 0) (i64.const 1) (i64.const 2) (f64.const 3) (f64.const 4)
      (i32.const 5) (i32.const 6) (i64.const 7)))
  (func $params (param i32 i64 i64 f64 f64 i32 i32 i64) {BUMP}
    (call $params (local.get 0) (local.get 1) (local.get 2) (local.get 3) (local.get 4)
      (local.get 5) (local.get 6) (local.get 7)))
  (func $live (export "live") (result i64) {BUMP}
    (i64.add (i64.add (i64.const 1) (i64.extend_i32_u (global.get $depth))) (call $live)))
  (func $indirect (export "indirect") {BUMP} (call_indirect (type $void) (i32.const 0)))
  (func $mutual_a (export "mutual") {BUMP} (call $mutual_b))
  (func $mutual_b (local i64 i64 i64 i64 i64 i64 i64 i64) {BUMP} (call $mutual_a))
  (func $multi (export "multi") (result i64 i64 i32) {BUMP}
    (call $multi) drop drop drop (i64.const 1) (i64.const 2) (i32.const 3))
  (func $biglocals (export "biglocals") (local {' '.join(['i64'] * 200)}) {BUMP} (call $biglocals))
  (func $operands (export "operands") {BUMP}
    {' '.join(['(i32.const 1)'] * 40)} (call $operands) {' '.join(['drop'] * 40)})
  (func $vparams (export "vparams") (param v128 v128) (result v128) {BUMP}
    (call $vparams (local.get 1) (local.get 0)))
  (func (export "vparams0") (drop (call $vparams (v128.const i64x2 1 2) (v128.const i64x2 3 4))))

  ;; {live} i64 values live across the recursive call, counted by psizam.
  (func $counted (export "counted") (result i64) {BUMP}
    {pushes} (call $counted) {adds} i64.xor)
  ;; The same after `block br 0 br 0 end`: psizam's parser stops counting
  ;; operands for the rest of the function (psinode-admission NOTES.md 5.1),
  ;; so this function costs 16 bytes of budget and needs a frame of {live} i64.
  (func $undercount (export "undercount") (result i64)
    (block (br 0) (br 0))
    {BUMP} {pushes} (call $undercount) {adds} i64.xor)

  ;; And with {big} values: a frame of about {big} i64 for 16 bytes of budget.
  (func $undercount_big (export "undercount_big") (result i64)
    (block (br 0) (br 0))
    {BUMP} {big_pushes} (call $undercount_big) {big_adds} i64.xor)

  ;; Bounded: n levels down, and back.
  (func $down (export "down") (param i32) (result i32)
    (if (result i32) (local.get 0)
      (then (i32.add (i32.const 1) (call $down (i32.sub (local.get 0) (i32.const 1)))))
      (else (i32.const 0))))
)
"""
    shapes = ["bare", "locals", "vectors", "params", "live", "indirect", "mutual", "multi",
              "biglocals", "operands", "vparams0", "counted"]
    budgets = [1048576, 65536, 4096, 1000, 100, 64, 32, 24, 17, 16, 15, 1, 0, 16777216]
    for shape in shapes:
        steps = []
        for budget in budgets:
            steps += [f"stack={budget}", "call:reset", f"call:{shape}", "call:depth"]
        case("stack", "", "stack.wat", steps)
    # Every budget from 0 to 255: the exact byte at which one more frame fits.
    for shape in ("bare", "locals", "live", "params"):
        steps = []
        for budget in range(0, 256):
            steps += [f"stack={budget}", "call:reset", f"call:{shape}", "call:depth"]
        case("stack", "", "stack.wat", steps)
    # A fixed budget and every depth around where it runs out.
    for budget in (4096, 5000):
        steps = [f"stack={budget}"] + [f"call:down:i32:{n}" for n in range(100, 200)]
        case("stack", "", "stack.wat", steps)
    # Under both profiles and from a pooled engine: the budget is the same.
    for options in ("--profile performance", "--pool 4", "--debug"):
        case("stack", options, "stack.wat",
             ["stack=65536", "call:reset", "call:locals", "call:depth",
              "stack=4096", "call:down:i32:120", "call:down:i32:150"])
    # The undercounted shapes while the budget is still what binds: a frame
    # is far larger than 16 native bytes per budget byte, but the budget is
    # small enough to run out before 128 MiB of native stack do.
    case("undercount", "", "stack.wat",
         ["stack=1048576", "call:reset", "call:counted", "call:depth",
          "stack=16777216", "call:reset", "call:counted", "call:depth",
          "stack=1048576", "call:reset", "call:undercount", "call:depth",
          "stack=2097152", "call:reset", "call:undercount", "call:depth",
          "stack=65536", "call:reset", "call:undercount_big", "call:depth",
          "stack=262144", "call:reset", "call:undercount_big", "call:depth"])
    # The same shapes where the NATIVE stack runs out first: the call still
    # ends in a stack overflow, but how deep it got is decided by the size of
    # native frames, not by the budget. `undercount_big` does that at the
    # chain's default budget (1 MiB). The test compares everything but the
    # depth, and prints the two depths.
    for options in ("", "--profile performance --pool 4", "--debug"):
        case("native-stack", options, "stack.wat",
             ["stack=1048576", "call:reset", "call:undercount_big", "call:depth",
              "stack=16777216", "call:reset", "call:undercount_big", "call:depth",
              "stack=4194304", "call:reset", "call:undercount", "call:depth",
              "stack=16777216", "call:reset", "call:undercount", "call:depth"])
    return out


def main():
    os.makedirs(CORPUS, exist_ok=True)
    for name, text in (("arith.wat", gen_arith()), ("float.wat", gen_float()), ("simd.wat", gen_simd()),
                       ("relaxed.wat", gen_relaxed()), ("stack.wat", gen_stack())):
        with open(os.path.join(CORPUS, name), "w") as f:
            f.write(";; Generated by tools/gen_corpus.py.\n" + text)
    with open(os.path.join(CORPUS, "generated-cases.txt"), "w") as f:
        f.write("# Generated by tools/gen_corpus.py: group | options | module | steps\n")
        f.write("\n".join(cases) + "\n")
    steps = sum(len([s for s in c.split(" | ")[3].split() if s.startswith(("call", "enter", "exec"))]) for c in cases)
    print(f"{len(cases)} cases, {steps} calls")


if __name__ == "__main__":
    main()
