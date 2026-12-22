#!/usr/bin/env python3
"""Writes Favor's table of built-in units, `core/src/units_table.rs` (the crate `favor-core`).

The built-in set is the ISO 4217 currencies in circulation, gold and silver
(ISO 4217's XAU and XAG, a troy ounce), and the units of `OWN` below, which
ISO 4217 does not have. The ISO part is taken from the list ISO's
maintenance agency publishes ("List One: current currency & funds"), a
snapshot of which is kept beside this script:

    iso4217/list-one.xml
    from https://www.six-group.com/dam/download/financial-information/data-center/iso-currrency/lists/list-one.xml

To do it again: download that file into `iso4217/` (alone there: it is
data from outside, and this script is run so that nothing beside it is
loaded as code), then

    python3 -I packages/user/Favor/core/units/generate.py \
        packages/user/Favor/core/units/iso4217/list-one.xml \
        packages/user/Favor/core/src/units_table.rs

and look at what it prints (what was left out, and why), then run
`intl-check.mjs` (read the note below on what it prints) and the crate's
tests.

What is left out of the ISO list, by rule and never by name alone:

- an entry with no code ("No universal currency");
- a fund (`IsFund="true"`);
- a code whose minor unit is "N.A." other than gold and silver: the bond
  market units, the code for testing, the code for "no currency", the
  other metals, and the units of account of institutions (the SDR, the
  Sucre, the ADB unit of account).

A code's number, letters, name and minor unit are ISO's, as published. A
unit's code here is ISO's NUMERIC code; the units of `OWN` have codes from
1000 up, which ISO 4217 (three digits) can never assign.
"""

import sys
import xml.etree.ElementTree as ElementTree

# WHERE A JAVASCRIPT ENGINE DISAGREES, ISO IS KEPT. DO NOT "FIX" THESE.
#
# `intl-check.mjs` compares the ISO part of the table with what an engine's
# `Intl` knows (ICU's data, from CLDR). With Node 22.22.2 (ICU 78.3, CLDR
# 48.0) and List One of 2026-09-17 it prints 19 disagreements over the 157
# ISO units, and the table follows ISO in every one of them:
#
#   ISO 2 places, the engine 0 (15):
#       AFN ALL COP HUF IDR IRR KPW LAK LBP MGA MMK PKR SOS SYP YER
#   ISO 3 places, the engine 0 (1):
#       IQD
#   in ISO's list, not a currency the engine knows (3):
#       VED XAU XAG
#
# Why ISO, and why the next refresh must leave them as they are:
#
# - The places are ISO 4217's minor unit, from the same published list the
#   codes and the letters are from: one source for all of a row. The
#   engine's figure is not a different reading of that list. It is CLDR's
#   habit of writing a currency whose small coins are out of use with no
#   fraction: how a price is DISPLAYED somewhere, which changes from one
#   release of an engine to the next, and not what the currency is counted in.
# - An amount on the chain is a whole number of the unit's smallest steps,
#   and the places say what a step is. To give HUF no places where it has
#   two is to make every amount of HUF that was ever recorded a hundred
#   times what the two people agreed on. A row's places are never changed
#   once a chain has the unit, whoever disagrees with them.
# - VED, gold and silver are units here because ISO lists them. That an
#   engine cannot format them is the page's to deal with, and no reason to
#   leave them out.
#
# What follows for a page: it writes an amount with the table's places and
# letters, never with `Intl`'s default for the currency.
#
# After a refresh, run `intl-check.mjs` again. A line that is not one of
# the 19 above is news to read (a new currency, or ISO itself changing a
# minor unit, which the second point above forbids taking over for a unit
# that is already in the table): bring this note up to date. A line that IS
# one of the 19 is expected, and wants nothing done.

# The units ISO 4217 does not have: (code, letters, name, places). A code
# is never reused and never changed.
#
# PSI has 4 places: the token's own. (The invite service passes an
# invite's favor in them: its `favorDecimals` is this row's places, and its
# query service says a favor by this row, `favor_core::row`. Nothing here,
# and nothing in Favor, scales.)
OWN = [
    (1000, "BTC", "Bitcoin", 8),
    (1001, "ETH", "Ether", 9),
    (1002, "PSI", "PSI", 4),
    (1003, "HOUR", "hour", 2),
]

# The two metals that are units here, with the places an ounce is counted
# to (ISO gives a metal no minor unit).
METALS = {"XAU": 4, "XAG": 4}

MAX_LETTERS = 4
MAX_NAME = 64
SOURCE_LIMIT = 1 << 20


def fail(message):
    sys.exit(f"generate.py: {message}")


def read(path):
    with open(path, "rb") as file:
        data = file.read(SOURCE_LIMIT + 1)
    if len(data) > SOURCE_LIMIT:
        fail("the list is larger than a megabyte: not ISO's list")
    # ISO's list declares no document type and no entity. A file that does
    # is refused before any parser sees it.
    if b"<!DOCTYPE" in data or b"<!ENTITY" in data:
        fail("the list declares a document type or an entity")
    return ElementTree.fromstring(data)


def text(entry, tag):
    found = entry.find(tag)
    return None if found is None or found.text is None else found.text.strip()


def iso_units(root):
    published = root.get("Pblshd") or fail("the list has no publication date")
    units, left_out = {}, {}
    for entry in root.iter("CcyNtry"):
        letters = text(entry, "Ccy")
        name = text(entry, "CcyNm")
        if letters is None:
            continue
        number = text(entry, "CcyNbr")
        minor = text(entry, "CcyMnrUnts")
        if number is None or minor is None or name is None:
            fail(f"{letters}: an entry without a number, a name or a minor unit")
        if entry.find("CcyNm").get("IsFund") == "true":
            left_out[letters] = f"{name}: a fund"
            continue
        if letters in METALS:
            places = METALS[letters]
        elif minor == "N.A.":
            left_out[letters] = f"{name}: no minor unit (not a currency in circulation)"
            continue
        elif minor.isascii() and minor.isdigit() and len(minor) == 1:
            places = int(minor)
        else:
            fail(f"{letters}: minor unit {minor!r}")
        if not (len(letters) == 3 and letters.isascii() and letters.isupper() and letters.isalpha()):
            fail(f"{letters!r}: not three upper-case letters")
        if not (len(number) == 3 and number.isascii() and number.isdigit()):
            fail(f"{letters}: number {number!r}")
        row = (int(number), letters, name, places)
        # A currency is listed once for each country that uses it.
        if units.setdefault(letters, row) != row:
            fail(f"{letters}: listed twice with different particulars")
    return published, units, left_out


def checked(rows):
    codes, letters = set(), set()
    for code, word, name, places in rows:
        if code in codes or word in letters:
            fail(f"{word} ({code}): a code or its letters twice")
        codes.add(code)
        letters.add(word)
        if not 0 < code <= 0xFFFF:
            fail(f"{word}: code {code}")
        if not (2 <= len(word) <= MAX_LETTERS and word.isascii() and word.isupper() and word.isalpha()):
            fail(f"{word!r}: letters")
        if not 0 < len(name.encode()) <= MAX_NAME or '"' in name or "\\" in name or not name.isprintable():
            fail(f"{word}: name {name!r}")
        if not 0 <= places <= 9:
            fail(f"{word}: {places} places")
    return sorted(rows)


def main():
    if len(sys.argv) != 3:
        fail("usage: generate.py <list-one.xml> <units_table.rs>")
    published, iso, left_out = iso_units(read(sys.argv[1]))
    for metal in METALS:
        if metal not in iso:
            fail(f"{metal} is not in the list")
    if any(code >= 1000 for code, _, _, _ in iso.values()):
        fail("an ISO number of four digits: the units of OWN need other codes")
    rows = checked(list(iso.values()) + OWN)
    lines = [
        "// GENERATED by core/units/generate.py from core/units/iso4217/list-one.xml",
        f"// (ISO 4217 List One, published {published}). Do not edit: change the generator",
        "// or the snapshot and run it again. Sorted by code.",
        "//",
        "// code, letters, name, places;",
        "units! {",
    ]
    lines += [f'    {code}, "{letters}", "{name}", {places};' for code, letters, name, places in rows]
    lines += ["}", ""]
    with open(sys.argv[2], "w", encoding="utf-8", newline="\n") as file:
        file.write("\n".join(lines))
    print(f"ISO 4217 List One, published {published}: {len(iso)} units taken, {len(OWN)} of our own, {len(rows)} in all")
    print("left out:")
    for letters in sorted(left_out):
        print(f"  {letters}  {left_out[letters]}")


main()
