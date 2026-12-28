#!/usr/bin/env python3
"""What the code a claim names may hold (../claims.md, section 7; gofractally/psibase#3275),
as numbers written from that text, and the maker of the vector file beside it:

    claim-code.json   modules by their bytes, and what a node says of each where it admits
                      code to run it by its hash: accept, or refuse with the words; and of a
                      refusal that is admission's, for every code, that it is

    claim_code_vectors.py OUTPUT_DIRECTORY
    claim_code_vectors.py --check [DIRECTORY]

It puts every module together byte by byte and takes each verdict from the numbers below, not
from a node program (it imports no node's code): the file is a further reading of the rule.
`--check` writes nothing: it compares what it would write with the file in DIRECTORY (the
directory of this program where none is given), byte for byte, and exits 1 where they differ.

Python 3, standard library only.
"""
import json
import os
import sys

FILE = "claim-code.json"

# ---------------------------------------------------------------------------------------------
# The rule
# ---------------------------------------------------------------------------------------------

I32, I64, F32, F64, V128 = 0x7F, 0x7E, 0x7D, 0x7C, 0x7B
FUNCREF, EXTERNREF = 0x70, 0x6F

# The value types that code named by its hash holds nowhere a value type is written.
REFUSED_TYPES = {F32: "f32", F64: "f64", V128: "v128"}
# The two integer types, in which the rule finds nothing wherever they are written.
INTEGER_TYPES = {I32: "i32", I64: "i64"}
# The reference type funcref (FUNCREF above), likewise: a value of it is no float, no vector
# and no number at all, and a module may write it wherever it writes a value type, and
# where it writes a reference type and no other (a table, an element segment, `ref.null`).

# WHAT ADMISSION REFUSES FOR EVERY CODE, a service's as a claim's, and so before this rule
# is asked: the reference type externref, wherever a module writes it. A value type's
# place (each of the nine below), the type of a table's elements, the type an element
# segment states, and `ref.null` of it. No host function gives a module an external
# reference and the engines run with no collector, so a null is all that could be. It is
# admission's rule and not this one (claims.md, section 7, says where it is stated); its
# cases are here because the nine places are, and a refusal of it says whose it is.
# (the words are the Rust node program's and no rule between nodes; the refusal is)
NO_EXTERNREF = "externref not enabled: externref not enabled"
# A table that is not of funcref is refused before that, where admission reads what a
# module declares, in these words.
NO_SUCH_TABLE = "native WASM requires a funcref table"

# The one-byte operators of floats: the loads, the stores, the constants, the comparisons, the
# arithmetic, and the conversions from a float and to one (0xA7, 0xAC and 0xAD between them
# are of integers alone).
FLOAT_OPERATORS = (
    {0x2A, 0x2B}
    | {0x38, 0x39}
    | {0x43, 0x44}
    | set(range(0x5B, 0x66 + 1))
    | set(range(0x8B, 0xA6 + 1))
    | set(range(0xA8, 0xAB + 1))
    | set(range(0xAE, 0xBF + 1))
)
# After the prefix 0xFC: the truncations of a float that do not trap.
FLOAT_TRUNCATIONS = set(range(0, 7 + 1))
# The prefixes whose every operator is refused.
VECTOR_PREFIX = 0xFD
ATOMIC_PREFIX = 0xFE

assert len(FLOAT_OPERATORS) + len(FLOAT_TRUNCATIONS) == 76

# What every refusal of the rule ends with. The words are the Rust node program's and no rule
# between nodes; the refusal is.
NONE = ": a claim's code may hold none"


def unsigned(data, at):
    """The unsigned LEB128 number at data[at:], and where it ends."""
    value, shift = 0, 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return value, at


def found_in_type(value_type):
    """What the rule finds in a value type that a module writes: its words, or None."""
    name = REFUSED_TYPES.get(value_type)
    return None if name is None else "the type " + name


def found_in_operator(encoded):
    """What the rule finds in an operator, given the bytes it is written with (what follows
    the operator's own number is not looked at): its words, or None."""
    first = encoded[0]
    if first in (0xFC, VECTOR_PREFIX, ATOMIC_PREFIX):
        number, _ = unsigned(encoded, 1)
        if first == VECTOR_PREFIX:
            return "the vector operator 0xfd %d" % number
        if first == ATOMIC_PREFIX:
            return "the atomic operator 0xfe %d" % number
        return "the float operator 0xfc %d" % number if number in FLOAT_TRUNCATIONS else None
    return "the float operator 0x%02x" % first if first in FLOAT_OPERATORS else None


def refused_by_admission(held):
    """What admission says of a module that holds these, where it refuses the module for
    every code: its words, or None. A table that is not of funcref first; then externref,
    as a type that is written or as what `ref.null` is the null of."""
    for kind, what in held:
        if kind == "table" and what != FUNCREF:
            return NO_SUCH_TABLE
    for kind, what in held:
        if kind in ("type", "table") and what == EXTERNREF:
            return NO_EXTERNREF
        if kind == "operator" and what[:2] == bytes([0xD0, EXTERNREF]):
            return NO_EXTERNREF
    return None


def said_of(held):
    """What is said of a module that holds these, and whose refusal it is. Admission comes
    first: (its words, "admission") where it refuses the module for every code. Then the
    rule, in the order a module is read (its types, its globals, the locals of every
    function, then the operators of every function): (None, None) where the module is
    admitted, else (the words of the first thing found, None). (The type of a table's
    elements, held as "table", and the type an element segment writes are reference types,
    in which the rule finds nothing: where they stand among the others changes nothing.)"""
    refused = refused_by_admission(held)
    if refused is not None:
        return refused, "admission"
    for kind, what in held:
        found = found_in_operator(what) if kind == "operator" else found_in_type(what)
        if found is not None:
            return found + NONE, None
    return None, None


# ---------------------------------------------------------------------------------------------
# Modules, byte by byte
# ---------------------------------------------------------------------------------------------

UNREACHABLE = b"\x00"
ELSE = b"\x05"
END = b"\x0b"
DROP = b"\x1a"


def leb(number):
    """A number as unsigned LEB128."""
    out = bytearray()
    while True:
        byte = number & 0x7F
        number >>= 7
        if number:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def vector(items):
    return leb(len(items)) + b"".join(items)


def section(number, content):
    return bytes([number]) + leb(len(content)) + content


def module(*sections):
    return b"\x00asm" + bytes([1, 0, 0, 0]) + b"".join(sections)


def name(text):
    """A name: its length and its bytes."""
    return leb(len(text)) + text.encode("ascii")


def features_section(*features):
    """The custom section `target_features`, in which a toolchain lists the features the
    module was built to use: each as `+` and its name."""
    return section(0, name("target_features") + vector([b"+" + name(f) for f in features]))


def types_section(*types):
    """Function types, each given as its parameters and its results."""
    return section(1, vector([b"\x60" + vector([bytes([t]) for t in parameters])
                              + vector([bytes([t]) for t in results])
                              for parameters, results in types]))


def type_section(parameters, results):
    """One function type."""
    return types_section((parameters, results))


# One function, of type 0.
ONE_FUNCTION = section(3, vector([leb(0)]))
# One memory, of one page and no stated most.
ONE_MEMORY = section(5, vector([b"\x00" + leb(1)]))


def code_section_of(groups, code):
    """The body of the one function: its locals, the code, `end`. A body writes its locals
    as GROUPS, each a count and a type: so many locals of the type."""
    body = vector([leb(count) + bytes([t]) for count, t in groups]) + code + END
    return section(10, vector([leb(len(body)) + body]))


def code_section(local_types, code):
    """The body of the one function: a local of each of the types (a group of one for
    each), the code, `end`."""
    return code_section_of([(1, t) for t in local_types], code)


# One table, of funcref (a table writes the type of its elements, a reference type), of one
# element and no stated most.
ONE_TABLE = section(4, vector([bytes([FUNCREF, 0x00]) + leb(1)]))


def around(operator, more_before_code=b"", more_after_code=b"", more_before_memory=b""):
    """A module with a memory and one function, of no parameter and no result:
    `unreachable`, the operator, `unreachable`, `end`. It is valid for every numeric
    operator, every load and every store, and every operator of references, whatever the
    operator takes and gives: the operator cannot be reached, and nor can what follows it."""
    return module(type_section([], []), ONE_FUNCTION, more_before_memory, ONE_MEMORY,
                  more_before_code, code_section([], UNREACHABLE + operator + UNREACHABLE),
                  more_after_code)


# The constant 0 of a type, as an operator; of a reference type, the null of the type
# (`ref.null`, 0xD0, and the type).
ZERO = {
    I32: b"\x41\x00",
    I64: b"\x42\x00",
    F32: b"\x43" + bytes(4),
    F64: b"\x44" + bytes(8),
    V128: b"\xfd\x0c" + bytes(16),
    FUNCREF: bytes([0xD0, FUNCREF]),
    EXTERNREF: bytes([0xD0, EXTERNREF]),
}

# Where a value type is written: the place, the module, and what the module holds besides the
# type, after it in the order a module is read.
PLACES = [
    ("a parameter",
     lambda t: module(type_section([t], []), ONE_FUNCTION, code_section([], b"")),
     lambda t: []),
    ("a result",
     lambda t: module(type_section([], [t]), ONE_FUNCTION, code_section([], UNREACHABLE)),
     lambda t: [("operator", UNREACHABLE)]),
    ("a local",
     lambda t: module(type_section([], []), ONE_FUNCTION, code_section([t], b"")),
     lambda t: []),
    # (a global that does not change, of the type, with the constant 0 of the type as its
    # value: the type is written before the value, and a module is read in that order)
    ("a global",
     lambda t: module(section(6, vector([bytes([t, 0x00]) + ZERO[t] + END]))),
     lambda t: [("operator", ZERO[t])]),
    # (`unreachable`, a block that gives the type and holds `unreachable`, `drop`)
    ("the result of a block",
     lambda t: module(type_section([], []), ONE_FUNCTION,
                      code_section([], UNREACHABLE + bytes([0x02, t]) + UNREACHABLE + END + DROP)),
     lambda t: [("operator", UNREACHABLE), ("operator", b"\x02"), ("operator", UNREACHABLE),
                ("operator", END), ("operator", DROP)]),
    # (the same with a loop in place of the block)
    ("the result of a loop",
     lambda t: module(type_section([], []), ONE_FUNCTION,
                      code_section([], UNREACHABLE + bytes([0x03, t]) + UNREACHABLE + END + DROP)),
     lambda t: [("operator", UNREACHABLE), ("operator", b"\x03"), ("operator", UNREACHABLE),
                ("operator", END), ("operator", DROP)]),
    # (`unreachable`, an `if` that gives the type and whose two arms each hold `unreachable`,
    # `drop`: an `if` that gives a value has an `else`)
    ("the result of an if",
     lambda t: module(type_section([], []), ONE_FUNCTION,
                      code_section([], UNREACHABLE + bytes([0x04, t]) + UNREACHABLE + ELSE
                                   + UNREACHABLE + END + DROP)),
     lambda t: [("operator", UNREACHABLE), ("operator", b"\x04"), ("operator", UNREACHABLE),
                ("operator", ELSE), ("operator", UNREACHABLE), ("operator", END),
                ("operator", DROP)]),
    # (`unreachable`, a `select` that states its one type, `drop`: the type is written
    # nowhere else in the module, and no operator of the module is one of the rule's)
    ("the type of a select that states one",
     lambda t: module(type_section([], []), ONE_FUNCTION,
                      code_section([], UNREACHABLE + bytes([0x1C, 1, t]) + DROP)),
     lambda t: [("operator", UNREACHABLE), ("operator", b"\x1c"), ("operator", DROP)]),
    # (two function types: the first takes and gives nothing and is the one function's; the
    # second takes the type, and nothing of the module names it)
    ("a parameter of a function type that no function has",
     lambda t: module(types_section(([], []), ([t], [])), ONE_FUNCTION, code_section([], b"")),
     lambda t: []),
]

# A load or a store is written with its alignment and its offset, a constant with its value.
MEMORY_ARGUMENT = bytes([0, 0])

# One-byte operators: each end of each range of the rule, and the operator just outside it on
# each side. The name is the one the WebAssembly text format gives the operator.
ONE_BYTE = [
    (0x29, "i64.load", MEMORY_ARGUMENT),
    (0x2A, "f32.load", MEMORY_ARGUMENT),
    (0x2B, "f64.load", MEMORY_ARGUMENT),
    (0x2C, "i32.load8_s", MEMORY_ARGUMENT),
    (0x37, "i64.store", MEMORY_ARGUMENT),
    (0x38, "f32.store", MEMORY_ARGUMENT),
    (0x39, "f64.store", MEMORY_ARGUMENT),
    (0x3A, "i32.store8", MEMORY_ARGUMENT),
    (0x42, "i64.const", bytes(1)),
    (0x43, "f32.const", bytes(4)),
    (0x44, "f64.const", bytes(8)),
    (0x45, "i32.eqz", b""),
    (0x5A, "i64.ge_u", b""),
    (0x5B, "f32.eq", b""),
    (0x66, "f64.ge", b""),
    (0x67, "i32.clz", b""),
    (0x8A, "i64.rotr", b""),
    (0x8B, "f32.abs", b""),
    (0xA6, "f64.copysign", b""),
    (0xA7, "i32.wrap_i64", b""),
    (0xA8, "i32.trunc_f32_s", b""),
    (0xAB, "i32.trunc_f64_u", b""),
    (0xAC, "i64.extend_i32_s", b""),
    (0xAD, "i64.extend_i32_u", b""),
    (0xAE, "i64.trunc_f32_s", b""),
    (0xBF, "f64.reinterpret_i64", b""),
    (0xC0, "i32.extend8_s", b""),
]


def cases():
    out = []

    def case(name, wasm, held):
        said, by = said_of(held)
        entry = {"name": name, "wasm": wasm.hex()}
        if said is None:
            entry["verdict"] = "accept"
        else:
            entry["verdict"] = "refuse"
            entry["text"] = said
            if by is not None:
                entry["refused_by"] = by
        out.append(entry)

    # Each of the three types in each of nine places.
    for value_type in (F32, F64, V128):
        for place, built, besides in PLACES:
            case("the type %s as %s" % (REFUSED_TYPES[value_type], place), built(value_type),
                 [("type", value_type)] + besides(value_type))

    # The one-byte operators.
    for number, name, follows in ONE_BYTE:
        operator = bytes([number]) + follows
        case("the operator 0x%02x (%s)" % (number, name), around(operator),
             [("operator", operator)])

    # The truncations that do not trap, 0xFC 0 to 7: the two ends, and the operator after
    # them, `memory.init` (of data segment 0 into memory 0), which is of integers alone. A
    # module that holds it states how many data segments it has before its code, and has
    # one: a segment of no bytes, put nowhere when the instance is made.
    for number, name in ((0, "i32.trunc_sat_f32_s"), (7, "i64.trunc_sat_f64_u")):
        operator = b"\xfc" + leb(number)
        case("the operator 0xfc %d (%s)" % (number, name), around(operator),
             [("operator", operator)])
    operator = b"\xfc" + leb(8) + bytes([0, 0])
    case("the operator 0xfc 8 (memory.init)",
         around(operator, more_before_code=section(12, leb(1)),
                more_after_code=section(11, vector([b"\x01" + vector([])]))),
         [("operator", operator)])

    # The prefix 0xFD: an operator whose number is one byte, and one whose number is two (174
    # is written AE 01).
    for number, name, follows in ((15, "i8x16.splat", b""), (174, "i32x4.add", b"")):
        operator = bytes([VECTOR_PREFIX]) + leb(number) + follows
        case("the operator 0xfd %d (%s)" % (number, name), around(operator),
             [("operator", operator)])

    # The prefix 0xFE: `atomic.fence`, which is followed by one byte of 0, and an atomic load,
    # which is written with its alignment (a load of four bytes: 2) and its offset.
    for number, name, follows in ((3, "atomic.fence", bytes(1)),
                                  (16, "i32.atomic.load", bytes([2, 0]))):
        operator = bytes([ATOMIC_PREFIX]) + leb(number) + follows
        case("the operator 0xfe %d (%s)" % (number, name), around(operator),
             [("operator", operator)])

    # A module with none of it, which has an integer type in each of five of the nine
    # places: as a parameter, a result, a local, a global and the result of a block:
    #
    #   (module
    #     (type (func (param i32 i64) (result i64)))
    #     (memory 1)
    #     (global (mut i64) (i64.const 0))
    #     (func (type 0) (local i32)
    #       (block (result i64)
    #         local.get 1  local.get 0  i64.extend_i32_u  i64.add
    #         i32.wrap_i64  local.tee 2  i64.extend_i32_s)
    #       global.set 0
    #       global.get 0))
    operators = [
        bytes([0x02, I64]),  # block (result i64)
        bytes([0x20, 1]),    # local.get 1
        bytes([0x20, 0]),    # local.get 0
        b"\xad",             # i64.extend_i32_u
        b"\x7c",             # i64.add
        b"\xa7",             # i32.wrap_i64
        bytes([0x22, 2]),    # local.tee 2
        b"\xac",             # i64.extend_i32_s
        END,
        bytes([0x24, 0]),    # global.set 0
        bytes([0x23, 0]),    # global.get 0
    ]
    case("no float, no vector and no atomic operator: integers as a parameter, a result, "
         "a local, a global and the result of a block",
         module(type_section([I32, I64], [I64]), ONE_FUNCTION, ONE_MEMORY,
                section(6, vector([bytes([I64, 0x01]) + ZERO[I64] + END])),
                code_section([I32], b"".join(operators))),
         # (the function type's three, the global's and its value, the local's, the block's)
         [("type", I32), ("type", I64), ("type", I64), ("type", I64),
          ("operator", ZERO[I64]), ("type", I32), ("type", I64)]
         + [("operator", operator) for operator in operators])

    # THE INTEGER TYPES IN THE OTHER FOUR PLACES, where the module above has no type: each
    # of i32 and i64 as the result of a loop, the result of an `if`, the type of a `select`
    # that states one, and a parameter of a function type that no function has. Each module
    # is the one of a refused type in the same place with the type alone changed, so what
    # is refused there is the type that is written and not the place.
    others = [place for place in PLACES if place[0] in (
        "the result of a loop", "the result of an if",
        "the type of a select that states one",
        "a parameter of a function type that no function has")]
    assert len(others) == 4
    for value_type in (I32, I64):
        for place, built, besides in others:
            case("the type %s as %s" % (INTEGER_TYPES[value_type], place), built(value_type),
                 [("type", value_type)] + besides(value_type))

    # FUNCREF IN EACH OF THE NINE PLACES, accepted wherever a value type is written. Each
    # module is the one of a refused type in the same place with the type alone changed
    # (and, in the global, the constant: the null of the type). A reading of the rule that
    # let i32 and i64 alone be written would refuse every one of them.
    for place, built, besides in PLACES:
        case("the type funcref as %s" % place, built(FUNCREF),
             [("type", FUNCREF)] + besides(FUNCREF))

    # EXTERNREF IN EACH OF THE NINE PLACES, REFUSED, AND BY ADMISSION: the same modules with
    # the type alone changed. Each is valid, and each is refused for every code.
    for place, built, besides in PLACES:
        case("the type externref as %s" % place, built(EXTERNREF),
             [("type", EXTERNREF)] + besides(EXTERNREF))

    # A GROUP OF NO LOCALS OF EXTERNREF, refused by admission too: the type is written, and
    # the function has no local of it (as for the three refused types, below).
    case("the type externref as the type of a group of no locals",
         module(type_section([], []), ONE_FUNCTION, code_section_of([(0, EXTERNREF)], b"")),
         [("type", EXTERNREF)])

    # EXTERNREF WHERE A REFERENCE TYPE AND NO OTHER IS WRITTEN, REFUSED BY ADMISSION TOO: as
    # the type of a table's elements; as the type an element segment states, with the
    # flags 5 (a segment kept for the code to use) and 7 (one that declares); and as what
    # `ref.null` is the null of, in a function. (An element segment that is put into a
    # table is of the table's type, and the table is of funcref.) Each segment twice: with
    # one item, the null of the type, as the segments of funcref below have; and with no
    # item, where the type the segment states is the one thing of externref in the module,
    # so a reading that looked at the items alone would admit it.
    case("a table of externref", module(section(4, vector([bytes([EXTERNREF, 0x00]) + leb(1)]))),
         [("table", EXTERNREF)])
    for flags, kind in ((5, "kept for the code to use"), (7, "that declares")):
        case("the type externref as the type of an element segment %s (flags %d)" % (kind, flags),
             module(section(9, vector([bytes([flags, EXTERNREF])
                                       + vector([ZERO[EXTERNREF] + END])]))),
             [("type", EXTERNREF), ("operator", ZERO[EXTERNREF])])
        case("the type externref as the type of an element segment of no item, %s "
             "(flags %d)" % (kind, flags),
             module(section(9, vector([bytes([flags, EXTERNREF]) + vector([])]))),
             [("type", EXTERNREF)])
    operator = ZERO[EXTERNREF]
    case("the operator 0xd0 (ref.null) of externref", around(operator), [("operator", operator)])

    # A GROUP OF NO LOCALS OF A REFUSED TYPE. The count of a group may be 0: the group gives
    # the function no local, and its type is written all the same. The rule goes by the
    # type that is written, whatever the count: a function of one group, of 0 locals of the
    # type, and of no operator is refused for each of the three types. (A tool that prints
    # the module shows a function with no local. A reading of the rule that went by the
    # locals a function HAS would admit every one of them.)
    for value_type in (F32, F64, V128):
        case("the type %s as the type of a group of no locals" % REFUSED_TYPES[value_type],
             module(type_section([], []), ONE_FUNCTION, code_section_of([(0, value_type)], b"")),
             [("type", value_type)])

    # FUNCREF WHERE NO VALUE TYPE IS WRITTEN, AND THE OPERATORS OF REFERENCES AND OF TABLES.
    # A module writes the reference type in two places more (the type of a table's
    # elements, the type an element segment states), and with one operator more
    # (`ref.null`). Eleven operators that admission admits under code version 0 are of
    # references or of tables and write no type. Six take or give a reference, whatever
    # the module: `ref.is_null`, `ref.func`, `table.get`, `table.set`, `table.grow` and
    # `table.fill`. Five work on a table or on an element segment and take and give no
    # reference of their own: `table.init`, `elem.drop`, `table.copy`, `table.size`, and
    # `call_indirect`, which calls the function that an element of a table refers to. The
    # rule finds nothing in any of the eleven. The first version of the format has the
    # table of funcref and `call_indirect` and none of the rest: a reading that let a
    # module hold what that version has, and no more, would refuse 16 of these 18 modules,
    # every one but the table alone and `call_indirect` alone.
    #
    # A table, of funcref.
    case("a table of funcref", module(ONE_TABLE), [("table", FUNCREF)])

    # An element segment that writes its type (the flags 5, 6 and 7; with the flags 0 to 4
    # a segment writes none): one item, the null of the type, as an expression. Flags 5:
    # the segment is kept for the code to use (a passive one). Flags 6: it is put into the
    # table it names, table 0, at the offset 0, when the instance is made (an active one),
    # so the module has a table. Flags 7: it is there to declare what `ref.func` may name
    # (a declared one).
    item = vector([ZERO[FUNCREF] + END])
    for flags, kind in ((5, "kept for the code to use"), (6, "put into a table"),
                        (7, "that declares")):
        if flags == 6:
            segment = bytes([6]) + leb(0) + ZERO[I32] + END + bytes([FUNCREF]) + item
            before, held = ONE_TABLE, [("table", FUNCREF), ("operator", ZERO[I32])]
        else:
            segment = bytes([flags, FUNCREF]) + item
            before, held = b"", []
        case("the type funcref as the type of an element segment %s (flags %d)" % (kind, flags),
             module(before, section(9, vector([segment]))),
             held + [("type", FUNCREF), ("operator", ZERO[FUNCREF])])

    # `ref.null` (0xD0) of funcref, which writes the type it is the null of, in a function.
    operator = ZERO[FUNCREF]
    case("the operator 0xd0 (ref.null) of funcref", around(operator), [("operator", operator)])

    # Four of the six that take or give a reference: `ref.is_null` (0xD1); `ref.func`
    # (0xD2) of function 0, which an element segment declares (flags 3: a declared one
    # that writes no type, with the number of the function); `table.get` (0x25) and
    # `table.set` (0x26) of table 0.
    case("the operator 0xd1 (ref.is_null)", around(b"\xd1"), [("operator", b"\xd1")])
    declares = section(9, vector([bytes([3, 0]) + vector([leb(0)])]))
    operator = b"\xd2" + leb(0)
    case("the operator 0xd2 (ref.func)", around(operator, more_before_code=declares),
         [("operator", operator)])
    for number, name in ((0x25, "table.get"), (0x26, "table.set")):
        operator = bytes([number]) + leb(0)
        case("the operator 0x%02x (%s)" % (number, name),
             around(operator, more_before_memory=ONE_TABLE),
             [("table", FUNCREF), ("operator", operator)])

    # A module of funcref alone, in which each of those operators is reached:
    #
    #   (module
    #     (type (func))
    #     (table 1 funcref)
    #     (elem declare func 0)
    #     (func (type 0)
    #       ref.null func  ref.is_null  drop
    #       i32.const 0  ref.func 0  table.set 0
    #       i32.const 0  table.get 0  ref.is_null  drop))
    operators = [
        ZERO[FUNCREF], b"\xd1", DROP,               # ref.null func, ref.is_null, drop
        ZERO[I32], b"\xd2" + leb(0),                # i32.const 0, ref.func 0
        bytes([0x26, 0]),                           # table.set 0
        ZERO[I32], bytes([0x25, 0]), b"\xd1", DROP,  # i32.const 0, table.get 0, ref.is_null, drop
    ]
    case("no float, no vector and no atomic operator: funcref in a table, its null, "
         "ref.is_null, ref.func, table.set and table.get, each reached",
         module(type_section([], []), ONE_FUNCTION, ONE_TABLE, declares,
                code_section([], b"".join(operators))),
         [("table", FUNCREF)] + [("operator", operator) for operator in operators])

    # The other two, and the five that take and give no reference of their own. After the
    # prefix 0xFC: `table.init` (12) of element segment 0 into table 0, and `elem.drop`
    # (13) of that segment, where the module has one segment that is kept for the code to
    # use (flags 1: a passive one that writes no type, with the number of the function);
    # `table.copy` (14) from table 0 to itself; `table.grow` (15), `table.size` (16) and
    # `table.fill` (17) of table 0. And `call_indirect` (0x11) of the type 0, through table
    # 0. The module of `elem.drop`, which names no table, has none.
    kept = section(9, vector([bytes([1, 0]) + vector([leb(0)])]))
    for number, name, follows, table, segment in (
            (12, "table.init", leb(0) + leb(0), ONE_TABLE, kept),
            (13, "elem.drop", leb(0), b"", kept),
            (14, "table.copy", leb(0) + leb(0), ONE_TABLE, b""),
            (15, "table.grow", leb(0), ONE_TABLE, b""),
            (16, "table.size", leb(0), ONE_TABLE, b""),
            (17, "table.fill", leb(0), ONE_TABLE, b"")):
        operator = b"\xfc" + leb(number) + follows
        case("the operator 0xfc %d (%s)" % (number, name),
             around(operator, more_before_memory=table, more_before_code=segment),
             ([("table", FUNCREF)] if table else []) + [("operator", operator)])
    operator = bytes([0x11]) + leb(0) + leb(0)
    case("the operator 0x11 (call_indirect)", around(operator, more_before_memory=ONE_TABLE),
         [("table", FUNCREF), ("operator", operator)])

    # A module in which each of those seven is reached:
    #
    #   (module
    #     (type (func))
    #     (table 1 funcref)
    #     (elem func 0)
    #     (func (type 0)
    #       i32.const 0  i32.const 0  i32.const 1  table.init 0 0
    #       elem.drop 0
    #       i32.const 0  i32.const 0  i32.const 1  table.copy 0 0
    #       ref.null func  i32.const 1  table.grow 0  drop
    #       table.size 0  drop
    #       i32.const 0  ref.null func  i32.const 1  table.fill 0
    #       i32.const 0  call_indirect (type 0)))
    one = b"\x41\x01"
    operators = [
        ZERO[I32], ZERO[I32], one, b"\xfc" + leb(12) + leb(0) + leb(0),  # table.init 0 0
        b"\xfc" + leb(13) + leb(0),                                     # elem.drop 0
        ZERO[I32], ZERO[I32], one, b"\xfc" + leb(14) + leb(0) + leb(0),  # table.copy 0 0
        ZERO[FUNCREF], one, b"\xfc" + leb(15) + leb(0), DROP,            # table.grow 0, drop
        b"\xfc" + leb(16) + leb(0), DROP,                               # table.size 0, drop
        ZERO[I32], ZERO[FUNCREF], one, b"\xfc" + leb(17) + leb(0),       # table.fill 0
        ZERO[I32], bytes([0x11]) + leb(0) + leb(0),                     # call_indirect
    ]
    case("no float, no vector and no atomic operator: table.init, elem.drop, table.copy, "
         "table.grow, table.size, table.fill and call_indirect, each reached",
         module(type_section([], []), ONE_FUNCTION, ONE_TABLE, kept,
                code_section([], b"".join(operators))),
         [("table", FUNCREF)] + [("operator", operator) for operator in operators])

    # THE RULE GOES BY WHAT A MODULE HOLDS, NOT BY WHAT IT SAYS IT MAY USE. A module whose
    # custom section `target_features` names `simd128`, and that holds no vector operator
    # and no vector type anywhere: one function of no parameter, no result, no local and no
    # operator. (A toolchain writes the name where any part it linked was built with the
    # feature on, whether or not an instruction of it is left.) The rule takes nothing from
    # a custom section, and of this one admission reads the name alone: the names of the
    # features are read by nothing.
    case("a feature list that names simd128 and no vector operator or type anywhere",
         module(type_section([], []), ONE_FUNCTION, code_section([], b""),
                features_section("simd128")),
         [])
    return out


# ---------------------------------------------------------------------------------------------
# The file
# ---------------------------------------------------------------------------------------------

WHAT = (
    "What the code a claim names may hold (doc/consensus/claims.md, section 7): no float, no "
    "vector and no atomic operator. Written by claim_code_vectors.py beside this file: do not "
    "edit. cases: a module, as its bytes in lower-case hex, and what a node says of it where it "
    "admits code to run it by its hash: accept, or refuse with the text. A case with no member "
    "refused_by is a module that admission admits as code under the default limits, asked "
    "without the rules for a service and under code version 0, so its refusal is this rule's. "
    "Its text says the first thing found in the order a module is read (its types, its globals, "
    "the locals of every function, then the operators of every function). A case whose "
    "refused_by is admission is refused before the rule is asked, by admission and for every "
    "code, a service's as a claim's: it holds the reference type externref, which no code may "
    "write. A text is the Rust node program's and no rule between "
    "nodes, the refusal is. The rule takes nothing from a custom section, and of the section "
    "`target_features` admission reads the name alone: the features that it lists refuse "
    "nothing. (Admission does read one custom section in which a module says what it is "
    "built for, `psizam.execution`: claims.md, section 7.) One value, with every case on a "
    "line of its own."
)


def file_bytes():
    """The file: one JSON value, written so that every case is one line."""
    entries = cases()
    names = [entry["name"] for entry in entries]
    assert len(set(names)) == len(names), "two cases of one name"
    lines = ["{", " \"what\": %s," % json.dumps(WHAT), " \"cases\": ["]
    lines += ["  %s%s" % (json.dumps(entry), "," if at + 1 < len(entries) else "")
              for at, entry in enumerate(entries)]
    lines += [" ]", "}"]
    text = "\n".join(lines) + "\n"
    assert json.loads(text) == {"what": WHAT, "cases": entries}
    return text.encode("ascii")


def main():
    arguments = sys.argv[1:]
    check = arguments[:1] == ["--check"]
    if len(arguments) != 1 and not (check and len(arguments) == 2):
        sys.exit("usage: claim_code_vectors.py OUTPUT_DIRECTORY | "
                 "claim_code_vectors.py --check [DIRECTORY]")
    made = file_bytes()
    if not check:
        # (written as the bytes the check compares: no platform's line ending is put in)
        with open(os.path.join(arguments[0], FILE), "wb") as f:
            f.write(made)
        return
    directory = arguments[1] if len(arguments) == 2 else os.path.dirname(os.path.abspath(__file__))
    path = os.path.join(directory, FILE)
    with open(path, "rb") as f:
        stored = f.read()
    if stored != made:
        at = next((i for i, (a, b) in enumerate(zip(stored, made)) if a != b),
                  min(len(stored), len(made)))
        sys.exit("%s is not what claim_code_vectors.py writes: they first differ at byte %d "
                 "(line %d)" % (path, at, stored[:at].count(b"\n") + 1))


if __name__ == "__main__":
    main()
