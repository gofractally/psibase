#!/usr/bin/env python3
"""Writes doc/consensus/vectors/name-price.json: what an account name costs.

  tools/gen-name-price-vectors.py           write the file
  tools/gen-name-price-vectors.py --check   fail if the file in the tree is
                                            not what this writes

This script is a model of the rule, written from the rule's words below and
from nothing else. Every number in the file is computed here, the letters'
part included (from the account-name coder's model,
rust/psibase_names/src/account-model.bin, and nothing of the crate
rust/psibase_name_price); none is copied from an implementation. If an
implementation disagrees with the file, it or the rule is wrong, and the
file is not to be edited by hand.

Python 3, standard library only, whole numbers only. The output depends on
nothing but this file and the model's 798 bytes. (It also reads
doc/consensus/vectors/account-names.json, to hold three of its names to
being ones whose number is a hash.)

THE RULE

Amounts are whole numbers of the token's smallest unit, times are seconds.
Every division rounds down, and so does the square root.

Settings. `shared_from` (1 to 24): names of that many letters and of more
are one band, the shared band; every shorter length is a band of its own, so
there are `shared_from` bands and band L holds the names of L letters.
`bands[L - 1]` is band L's `period` (seconds), `target` (names a period) and
`start` (its opening price). `base` is the lowest price of the shared band;
the lowest price of a band of L letters under the shared length S is
(S - L)^2 * base. `trigger` (a pair, over 1), `step` (a pair, not under 1),
`gift_times`, and the two powers of the letters' part, `likeliness_power`
and `length_power`. PRICE_MOST is (2^64 - 1) / 2.

Settings are refused, with the first of these texts that applies:
shared_from not 1 to 24; not shared_from bands; base 0; trigger with a 0
below or not over 1; step with a 0 below or under 1; gift_times 0; then for
each band, the shortest first: period 0; target 0; start under the band's
lowest price or over PRICE_MOST; ceil(target * trigger) over 2^32 - 1.

A band's row is `began` (when its period began), `sold` (names sold in it)
and `price`. A band opens with began = the moment the fee schedule is set,
sold = 0, price = start.

A row brought up to `now`. Refused: a price over PRICE_MOST; a `now` before
`began` or over 2^32 - 1. A price under the band's lowest is the lowest.
Then while now >= began + period: price = corrected(price, sold, target),
began += period, sold = 0.

corrected(price, n, d), with the step s0/s1: if n * s0^2 <= d * s1^2 the
price is price * s1 / s0; else if n * s1^2 >= d * s0^2 it is
price * s0 / s1; else it is (price * isqrt((n << 64) / d)) >> 32. Then it is
no less than the band's lowest. Over PRICE_MOST it is refused.

quote(settings, row, name, now): the settings are checked, then the name
(an account name: 1 to 24 of a-z, 0-9 and the hyphen, no hyphen first, last
or twice together). Its band is min(letters, shared_from). The row is
brought up. base = the row's price; total = base + ((base * adds) >> 32),
where adds is what the name's letters add (below); added = total - base;
until = began + period. The answer is that quote and the row brought up.

buy(settings, row, name, now, most): as quote; refused if total > most
(the text, then ": total > most"). Then the sale counts: with sold + 1 under
ceil(target * trigger) the row's sold is one more. Otherwise the early
correction: price = corrected(price, (sold + 1) * period, target *
max(1, now - began)), began = now, sold = 0. The answer is the quote and
that row.

band_price(settings, letters, row, now, place): what a name at a stated
place in a band costs. The settings are checked; 0 letters are refused; the
band is min(letters, shared_from); the row is brought up; the answer is
price + ((price * adds) >> 32), where adds is 0 at the place `plain`, and at
`average` and `most` what a name of the band's own length (shared_from in
the shared band) adds whose likeliness is exactly 1/2, and exactly ONE.

gift_least(settings, row, now): the row is the shared band's; the answer is
gift_times * band_price(settings, shared_from, row, now, average), refused
where it passes 2^64 - 1.

What a name's letters add, in Q32 (a whole number times 2^32; ONE = 2^32).
log2 of a whole number v > 1, in Q32: whole = the place of its top bit;
x = v << (63 - whole); 32 times: x = (x * x) >> 63, the next bit of the
fraction is whether x >= 2^64, and if so x >>= 1. The model gives each letter
after each letter (and after the start, and the end after each letter) a
weight 2^e out of a total; the bits of that step are log2(total) - (e << 32)
and a name's bits are the sum over its letters and its end. For each length
the fewest and the most bits any name of that length takes are found. A
name's scale is over the lengths that share its price (its own; or
shared_from to 24): fewest = the least of (a length's fewest / its letters),
most = the greatest of (a length's most / its letters). Its likeliness, with
a = its bits / its letters: 0 if a >= most, ONE if a <= fewest, else
((most - a) << 32) / (most - fewest). Its shortness: ONE up to shared_from
letters, else (shared_from << 32) / letters to the power length_power. With
times(a, b) = (a * b) >> 32 and powers by repeated times from ONE:
value = times(likeliness ^ likeliness_power, shortness). top = ONE in a
band of one length; in the shared band the greatest value among the names of
fewest bits of each of its lengths. adds = 0 for a single letter; else if
value >= top (or top is 0): ONE, or 0 where value is 0; else
(value << 32) / top.
"""
import json
import sys
from math import isqrt
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / 'doc' / 'consensus' / 'vectors' / 'name-price.json'
MODEL = (ROOT / 'rust' / 'psibase_names' / 'src' / 'account-model.bin').read_bytes()
# Read for one thing only: which spellings have a hash for a number.
ACCOUNT_NAMES = ROOT / 'doc' / 'consensus' / 'vectors' / 'account-names.json'

U32_MAX = (1 << 32) - 1
U64_MAX = (1 << 64) - 1
PRICE_MOST = U64_MAX // 2
ONE = 1 << 32

# The texts an implementation refuses with.
SHARED_FROM = 'name price settings: no name has the shared length'
BANDS = 'name price settings: not one band for each length'
BASE = 'name price settings: the base price is 0'
TRIGGER = 'name price settings: the trigger is not over 1'
STEP = 'name price settings: the step is under 1'
GIFT_TIMES = 'name price settings: the gift is 0 names'
PERIOD = 'name price settings: a period is 0'
TARGET = 'name price settings: a target is 0 or too large'
START = 'name price settings: an opening price is under its lowest or over the largest'
NAME = 'not an account name'
ROW = "name price: the row's price is over the largest"
LETTERS_0 = 'name price: no name has 0 letters'
TIME = 'name price: the time is before the period began or past what a row holds'
OVERFLOW = 'name price: over the largest price'
TOO_DEAR = 'name price: costs more than agreed'
TEXTS = [SHARED_FROM, BANDS, BASE, TRIGGER, STEP, GIFT_TIMES, PERIOD, TARGET, START, NAME, LETTERS_0, ROW,
         TIME, OVERFLOW, TOO_DEAR]


class Refused(Exception):
    pass


# ---------------------------------------------------------------------------
# The letters' part
# ---------------------------------------------------------------------------

# The order of the model's rows (the letter before) and of the weights in a
# row (the letter after); the first stands for the start and the end.
SYMBOLS = '\0eaorintsldhmcuygbpkw-f12v0j3z9x47856q'
LETTERS = '-0123456789abcdefghijklmnopqrstuvwxyz'
START_OR_END = '\0'
LETTERS_MOST = 24


def check_the_model():
    assert len(MODEL) == 38 * 21 and sorted(SYMBOLS[1:]) == sorted(LETTERS)
    for row in range(38):
        weights = sum(1 << weight(SYMBOLS[row], s)[0] for s in SYMBOLS)
        assert weights == weight(SYMBOLS[row], START_OR_END)[1], row


def weight(before, after):
    """The exponent of the weight of `after` after `before`, and the total."""
    row = SYMBOLS.index(before) * 21
    place = SYMBOLS.index(after)
    return (MODEL[row + place // 2] >> (4 * (place & 1))) & 15, int.from_bytes(MODEL[row + 19:row + 21], 'little')


def log2(value):
    if value <= 1:
        return 0
    whole = value.bit_length() - 1
    x = value << (63 - whole)
    fraction = 0
    for _ in range(32):
        x = (x * x) >> 63
        fraction <<= 1
        if x >= 1 << 64:
            fraction |= 1
            x >>= 1
    return (whole << 32) | fraction


STEP_BITS = {}
for _before in SYMBOLS:
    for _after in SYMBOLS:
        _exponent, _total = weight(_before, _after)
        STEP_BITS[_before, _after] = log2(_total) - (_exponent << 32)


def is_account_name(name):
    return (1 <= len(name) <= LETTERS_MOST and all(c in LETTERS for c in name)
            and name[0] != '-' and name[-1] != '-' and '--' not in name)


def bits(name):
    return sum(STEP_BITS[a, b] for a, b in zip(START_OR_END + name, name + START_OR_END))


def the_ends_of_every_length():
    """For each number of letters: (fewest bits, a name that takes them,
    most bits, a name that takes them), over every account name of that
    length. Found from the first letter on, keeping for each last letter the
    least and the greatest so far."""
    out = {}
    so_far = {c: (STEP_BITS[START_OR_END, c], c, STEP_BITS[START_OR_END, c], c) for c in LETTERS if c != '-'}
    for letters in range(1, LETTERS_MOST + 1):
        ended = [(lo + STEP_BITS[c, START_OR_END], lo_name, hi + STEP_BITS[c, START_OR_END], hi_name)
                 for c, (lo, lo_name, hi, hi_name) in so_far.items() if c != '-']
        fewest = min(ended, key=lambda e: e[0])
        most = max(ended, key=lambda e: e[2])
        out[letters] = (fewest[0], fewest[1], most[2], most[3])
        longer = {}
        for c in LETTERS:
            before = [(p, v) for p, v in so_far.items() if not (p == '-' and c == '-')]
            p, v = min(before, key=lambda b: b[1][0] + STEP_BITS[b[0], c])
            q, w = max(before, key=lambda b: b[1][2] + STEP_BITS[b[0], c])
            longer[c] = (v[0] + STEP_BITS[p, c], v[1] + c, w[2] + STEP_BITS[q, c], w[3] + c)
        so_far = longer
    return out


ENDS = the_ends_of_every_length()


def times(a, b):
    return min((a * b) >> 32, U64_MAX)


def ratio(a, b):
    return min((a << 32) // b, U64_MAX)


def power(base, exponent):
    out = ONE
    for _ in range(exponent):
        out = times(out, base)
    return out


def sharing(s, letters):
    """The lengths whose names share a price with names of `letters` letters."""
    if letters < s['shared_from']:
        return [letters]
    return list(range(s['shared_from'], LETTERS_MOST + 1))


def scale(s, letters):
    lengths = sharing(s, letters)
    return min(ENDS[l][0] // l for l in lengths), max(ENDS[l][2] // l for l in lengths)


def between(ends, a_letter):
    fewest, most = ends
    if a_letter >= most or most <= fewest:
        return 0
    if a_letter <= fewest:
        return ONE
    return ratio(most - a_letter, most - fewest)


def shortness(s, letters):
    if letters <= s['shared_from']:
        return ONE
    return power(ratio(s['shared_from'], letters), s['length_power'])


def top(s, letters):
    if letters < s['shared_from']:
        return ONE
    ends = scale(s, letters)
    return max(times(power(between(ends, ENDS[l][0] // l), s['likeliness_power']), shortness(s, l))
               for l in sharing(s, letters))


def added(s, likeliness, letters):
    if letters == 1:
        return 0
    value = times(power(likeliness, s['likeliness_power']), shortness(s, letters))
    most = top(s, letters)
    if most == 0 or value >= most:
        return 0 if value == 0 else ONE
    return ratio(value, most)


def adds(s, name):
    return added(s, between(scale(s, len(name)), bits(name) // len(name)), len(name))


PLACES = ('plain', 'average', 'most')


def place_adds(s, place, band):
    """What a name at a place in a band adds: nothing, or what a name of
    the band's own length adds at a likeliness of 1/2, and of 1."""
    if place == 'plain':
        return 0
    return added(s, {'average': ONE // 2, 'most': ONE}[place], band)


# ---------------------------------------------------------------------------
# The bands' part
# ---------------------------------------------------------------------------

def lowest(s, band):
    short = s['shared_from'] - band
    return s['base'] if short == 0 else short * short * s['base']


def trips_at(s, band):
    return -(-(s['bands'][band - 1]['target'] * s['trigger'][0]) // s['trigger'][1])


def check(s):
    if not 1 <= s['shared_from'] <= LETTERS_MOST:
        raise Refused(SHARED_FROM)
    if len(s['bands']) != s['shared_from']:
        raise Refused(BANDS)
    if s['base'] == 0:
        raise Refused(BASE)
    if s['trigger'][1] == 0 or s['trigger'][0] <= s['trigger'][1]:
        raise Refused(TRIGGER)
    if s['step'][1] == 0 or s['step'][0] < s['step'][1]:
        raise Refused(STEP)
    if s['gift_times'] == 0:
        raise Refused(GIFT_TIMES)
    for band in range(1, s['shared_from'] + 1):
        b = s['bands'][band - 1]
        if b['period'] == 0:
            raise Refused(PERIOD)
        if b['target'] == 0:
            raise Refused(TARGET)
        if b['start'] < lowest(s, band) or b['start'] > PRICE_MOST:
            raise Refused(START)
        if trips_at(s, band) > U32_MAX:
            raise Refused(TARGET)


def corrected(s, band, price, n, d):
    s0, s1 = s['step']
    if n * s0 * s0 <= d * s1 * s1:
        out = price * s1 // s0
    elif n * s1 * s1 >= d * s0 * s0:
        out = price * s0 // s1
    else:
        out = (price * isqrt((n << 64) // d)) >> 32
    out = max(out, lowest(s, band))
    if out > PRICE_MOST:
        raise Refused(OVERFLOW)
    return out


def brought_up(s, band, row, now, plainly=False):
    """The row brought up to now. `plainly`: one period at a time, however
    many; otherwise the periods after one that sold nothing and changed
    nothing are taken together, which gives the same (check_the_rule)."""
    began, sold, price = row['began'], row['sold'], row['price']
    if price > PRICE_MOST:
        raise Refused(ROW)
    if now < began or now > U32_MAX:
        raise Refused(TIME)
    price = max(price, lowest(s, band))
    b = s['bands'][band - 1]
    while now >= began + b['period']:
        after = corrected(s, band, price, sold, b['target'])
        if sold == 0 and after == price and not plainly:
            began += (now - began) // b['period'] * b['period']
            break
        began, sold, price = began + b['period'], 0, after
    return {'began': began, 'sold': sold, 'price': price}


def quote(s, row, name, now):
    check(s)
    if not is_account_name(name):
        raise Refused(NAME)
    band = min(len(name), s['shared_from'])
    row = brought_up(s, band, row, now)
    base = row['price']
    total = base + ((base * adds(s, name)) >> 32)
    return ({'band': band, 'base': base, 'added': total - base, 'total': total,
             'until': row['began'] + s['bands'][band - 1]['period']}, row)


def buy(s, row, name, now, most):
    said, row = quote(s, row, name, now)
    if said['total'] > most:
        raise Refused('%s: %d > %d' % (TOO_DEAR, said['total'], most))
    band = said['band']
    b = s['bands'][band - 1]
    sold = row['sold'] + 1
    if sold < trips_at(s, band):
        return said, {'began': row['began'], 'sold': sold, 'price': row['price']}
    price = corrected(s, band, row['price'], sold * b['period'], b['target'] * max(1, now - row['began']))
    return said, {'began': now, 'sold': 0, 'price': price}


def band_price(s, letters, row, now, place):
    check(s)
    if letters == 0:
        raise Refused(LETTERS_0)
    band = min(letters, s['shared_from'])
    row = brought_up(s, band, row, now)
    return row['price'] + ((row['price'] * place_adds(s, place, band)) >> 32)


def gift_least(s, row, now):
    gift = s['gift_times'] * band_price(s, s['shared_from'], row, now, 'average')
    if gift > U64_MAX:
        raise Refused(OVERFLOW)
    return gift


# ---------------------------------------------------------------------------
# The settings the cases use
# ---------------------------------------------------------------------------

DAY = 86_400
WEEK = 7 * DAY


def settings(**changed):
    """The defaults, for a token of 4 decimal places, with changes."""
    s = {
        'shared_from': 8,
        'likeliness_power': 3,
        'length_power': 1,
        'base': 10_000,
        'bands': [
            {'period': 120 * DAY, 'target': 4, 'start': 10_000_000_000},
            {'period': 4 * WEEK, 'target': 4, 'start': 1_389_500_000},
            {'period': WEEK, 'target': 7, 'start': 193_070_000},
            {'period': WEEK, 'target': 14, 'start': 26_830_000},
            {'period': WEEK, 'target': 168, 'start': 3_730_000},
            {'period': WEEK, 'target': 2_030, 'start': 518_000},
            {'period': WEEK, 'target': 25_200, 'start': 72_000},
            {'period': WEEK, 'target': 577_374, 'start': 10_000},
        ],
        'trigger': [5, 4],
        'step': [2, 1],
        'gift_times': 4,
    }
    s.update(changed)
    return s


def band_changed(s, band, **changed):
    bands = [dict(b) for b in s['bands']]
    bands[band - 1].update(changed)
    return dict(s, bands=bands)


DEFAULT = settings()
# A token of 6 decimal places, five bands, another trigger, step and gift,
# and other powers of the letters' part.
SIX_PLACES = settings(
    shared_from=5, likeliness_power=2, length_power=2, base=1_000_000,
    bands=[
        {'period': 30 * DAY, 'target': 3, 'start': 50_000_000_000},
        {'period': WEEK, 'target': 10, 'start': 6_000_000_000},
        {'period': DAY, 'target': 50, 'start': 400_000_000},
        {'period': DAY, 'target': 400, 'start': 20_000_000},
        {'period': 3_600, 'target': 1_000, 'start': 3_000_000},
    ],
    trigger=[3, 2], step=[3, 2], gift_times=10)
# Every name in one band, in the smallest numbers there are.
ONE_BAND = settings(shared_from=1, base=1, bands=[{'period': 1, 'target': 1, 'start': 1}],
                    trigger=[2, 1], step=[2, 1], gift_times=1)
# The largest pairs a setting holds: a correction moves a price by 1/254.
SMALL_STEPS = settings(
    shared_from=3, likeliness_power=1, length_power=0, base=7,
    bands=[{'period': 10, 'target': 5, 'start': 1_000}, {'period': 7, 'target': 3, 'start': 500},
           {'period': 3, 'target': 2_000, 'start': 70_000}],
    trigger=[255, 254], step=[255, 254], gift_times=255)
# A step of 1: no correction moves a price.
NO_STEP = settings(step=[1, 1])
# The shared band opens over its lowest price, so it has room to fall.
SHARED_OVER = band_changed(DEFAULT, 8, start=80_000)


def opened(s, band, now=0):
    return {'began': now, 'sold': 0, 'price': s['bands'][band - 1]['start']}


def periods_to_the_floor(s, band, row):
    """How many of its periods take a row nobody buys from to its band's
    lowest price, and five more."""
    period = s['bands'][band - 1]['period']
    periods = 1
    while brought_up(s, band, row, row['began'] + periods * period)['price'] != lowest(s, band):
        periods += 1
    return periods + 5


def plainest(s, band):
    """A name of the band whose letters add nothing: of the most bits a
    letter among the names that share the band's price."""
    letters = max(sharing(s, band), key=lambda l: ENDS[l][2] // l)
    name = ENDS[letters][3]
    assert adds(s, name) == 0 and min(len(name), s['shared_from']) == band, name
    return name


def likeliest(s, band):
    """A name of the band whose letters add as much again (a single letter
    adds nothing)."""
    ends = scale(s, band)
    letters = max(sharing(s, band), key=lambda l: times(
        power(between(ends, ENDS[l][0] // l), s['likeliness_power']), shortness(s, l)))
    name = ENDS[letters][1]
    assert adds(s, name) == (ONE if len(name) > 1 else 0) and min(len(name), s['shared_from']) == band, name
    return name


# ---------------------------------------------------------------------------
# The rule, held to the figures it was given with
# ---------------------------------------------------------------------------

def check_the_rule():
    check_the_model()
    s = DEFAULT
    check(s)
    # the lowest prices: (8 - L)^2 times the base, and the base
    assert [lowest(s, band) // 10_000 for band in range(1, 9)] == [49, 36, 25, 16, 9, 4, 1, 1]
    # the counts that bring the early correction
    assert [trips_at(s, band) for band in range(1, 9)] == [5, 5, 9, 18, 210, 2_538, 31_500, 721_718]

    def idle(band, periods):
        return [brought_up(s, band, opened(s, band), n * s['bands'][band - 1]['period'])['price']
                for n in range(periods + 1)]
    # nobody buys: 373 -> 186.5 -> 93.25 -> 46.62 -> 23.31 -> 11.66 -> 9; 51.8 -> ... -> 4; 7.2 -> ... -> 1
    assert idle(5, 7) == [3_730_000, 1_865_000, 932_500, 466_250, 233_125, 116_562, 90_000, 90_000]
    assert idle(6, 5) == [518_000, 259_000, 129_500, 64_750, 40_000, 40_000]
    assert idle(7, 4) == [72_000, 36_000, 18_000, 10_000, 10_000]
    # a period sold exactly at its target leaves the price; just under the trigger: +11.8%
    five = plainest(s, 5)

    def end(sold):
        return brought_up(s, 5, {'began': 0, 'sold': sold, 'price': 3_730_000}, WEEK)['price']
    assert end(168) == 3_730_000 and end(209) == 4_160_325
    assert [end(n) for n in (0, 42, 43)] == [1_865_000, 1_865_000, 1_887_071]

    def trigger(at):
        return buy(s, {'began': 0, 'sold': 209, 'price': 3_730_000}, five, at, U64_MAX)[1]
    # the early correction on day 6: +20.8%; at mid-week: +58%; within 2.19 days: doubled
    assert trigger(6 * DAY) == {'began': 6 * DAY, 'sold': 0, 'price': 4_504_402}
    assert trigger(WEEK // 2)['price'] == 5_897_647
    assert trigger(189_000)['price'] == 7_460_000 and trigger(189_001)['price'] == 7_459_980
    assert trigger(0)['price'] == 7_460_000
    # 840 names of five letters at once: 210 each at 373, 746, 1,492 and 2,984
    row, paid = opened(s, 5), []
    for _ in range(840):
        said, row = buy(s, row, five, 0, U64_MAX)
        paid.append(said['total'])
    assert paid[::210] == [3_730_000, 7_460_000, 14_920_000, 29_840_000]
    assert sum(paid) == 11_749_500_000 and row == {'began': 0, 'sold': 0, 'price': 59_680_000}
    # the periods taken together are the periods taken one by one
    for which in (DEFAULT, SIX_PLACES, ONE_BAND, SMALL_STEPS, NO_STEP):
        check(which)
        for band in range(1, which['shared_from'] + 1):
            period = which['bands'][band - 1]['period']
            for sold in (0, 1, trips_at(which, band) - 1):
                for periods in (0, 1, 2, 3, 70, 400):
                    row = {'began': 5, 'sold': sold, 'price': which['bands'][band - 1]['start']}
                    now = 5 + periods * period + period // 2
                    assert brought_up(which, band, row, now) == brought_up(which, band, row, now, True)


# ---------------------------------------------------------------------------
# The cases
# ---------------------------------------------------------------------------

CASES = []
LABELS = set()


def case(label, kind, s, expect, **given):
    assert label not in LABELS, label
    LABELS.add(label)
    out = {'case': label, 'kind': kind, 'settings': s}
    out.update(given)
    out['expect'] = expect
    CASES.append(out)


def settings_case(label, s):
    try:
        check(s)
        case(label, 'settings', s, {'ok': True})
        return True
    except Refused as refused:
        case(label, 'settings', s, {'error': str(refused)})
        return False


def quote_case(label, s, row, name, now):
    """The row brought up, or None where the quote is refused."""
    try:
        said, after = quote(s, row, name, now)
        case(label, 'quote', s, {'quote': said, 'row': after}, row=row, name=name, now=now)
        return after
    except Refused as refused:
        case(label, 'quote', s, {'error': str(refused)}, row=row, name=name, now=now)
        return None


def buy_case(label, s, row, name, now, most=None, under=0):
    """The row after the sale, or None where it is refused. `most`: what the
    name costs less `under`, unless given."""
    if most is None:
        try:
            most = quote(s, row, name, now)[0]['total'] - under
        except Refused:
            most = U64_MAX
    try:
        said, after = buy(s, row, name, now, most)
        case(label, 'buy', s, {'quote': said, 'row': after}, row=row, name=name, now=now, most=most)
        return after
    except Refused as refused:
        case(label, 'buy', s, {'error': str(refused)}, row=row, name=name, now=now, most=most)
        return None


def band_price_case(label, s, letters, row, now, place):
    """The price, or None where it is refused."""
    try:
        price = band_price(s, letters, row, now, place)
        case(label, 'band_price', s, {'price': price}, row=row, letters=letters, now=now, place=place)
        return price
    except Refused as refused:
        case(label, 'band_price', s, {'error': str(refused)}, row=row, letters=letters, now=now, place=place)
        return None


def gift_case(label, s, row, now):
    try:
        case(label, 'gift_least', s, {'gift': gift_least(s, row, now)}, row=row, now=now)
    except Refused as refused:
        case(label, 'gift_least', s, {'error': str(refused)}, row=row, now=now)


def the_settings_cases():
    for label, s in [('the defaults', DEFAULT), ('six decimal places and five bands', SIX_PLACES),
                     ('every name in one band', ONE_BAND), ('the largest trigger and step', SMALL_STEPS),
                     ('a step of 1', NO_STEP), ('the shared band opens over the base', SHARED_OVER)]:
        assert settings_case('settings: ' + label, s)
    eight = DEFAULT['bands']
    refused = [
        ('a shared length of 0', dict(DEFAULT, shared_from=0, bands=[]), SHARED_FROM),
        ('a shared length of 25', dict(DEFAULT, shared_from=25, bands=eight * 3 + eight[:1]), SHARED_FROM),
        ('seven bands for a shared length of 8', dict(DEFAULT, bands=eight[1:]), BANDS),
        ('nine bands for a shared length of 8', dict(DEFAULT, bands=eight[:1] + eight), BANDS),
        ('a base of 0', dict(DEFAULT, base=0), BASE),
        ('a trigger of 5/5', dict(DEFAULT, trigger=[5, 5]), TRIGGER),
        ('a trigger of 4/5', dict(DEFAULT, trigger=[4, 5]), TRIGGER),
        ('a trigger of 5/0', dict(DEFAULT, trigger=[5, 0]), TRIGGER),
        ('a step of 1/2', dict(DEFAULT, step=[1, 2]), STEP),
        ('a step of 2/0', dict(DEFAULT, step=[2, 0]), STEP),
        ('a gift of 0 times', dict(DEFAULT, gift_times=0), GIFT_TIMES),
        ('a period of 0', band_changed(DEFAULT, 3, period=0), PERIOD),
        ('a target of 0', band_changed(DEFAULT, 6, target=0), TARGET),
        ('a target whose trigger count is one over what a row holds',
         band_changed(DEFAULT, 8, target=3_435_973_837), TARGET),
        ('an opening price over the largest price', band_changed(DEFAULT, 1, start=PRICE_MOST + 1), START),
        ('the first of two rules broken is the one said (the base before a band)',
         band_changed(dict(DEFAULT, base=0), 2, period=0), BASE),
        ('the shorter of two bands broken is the one said',
         band_changed(band_changed(DEFAULT, 4, target=0), 2, period=0), PERIOD),
    ]
    for label, s, text in refused:
        assert not settings_case('settings refused: ' + label, s) and CASES[-1]['expect'] == {'error': text}
    assert settings_case('settings: a target whose trigger count is the most a row holds',
                         band_changed(DEFAULT, 8, target=3_435_973_836))
    assert settings_case('settings: an opening price of the largest price',
                         band_changed(DEFAULT, 1, start=PRICE_MOST))
    # An opening price under its own floor, for every band; and at it.
    for which, s in (('the defaults', DEFAULT), ('six decimal places', SIX_PLACES)):
        for band in range(1, s['shared_from'] + 1):
            floor = lowest(s, band)
            assert not settings_case(
                'settings refused: an opening price under its own floor, band %d of %s (one unit under %d)'
                % (band, which, floor), band_changed(s, band, start=floor - 1))
            assert CASES[-1]['expect'] == {'error': START}
        assert settings_case('settings: every band of %s opens at its floor' % which,
                             dict(s, bands=[dict(b, start=lowest(s, band + 1)) for band, b in enumerate(s['bands'])]))
    # Every call checks the settings itself.
    for label, s, text in refused[:1] + refused[2:3] + refused[4:5] + refused[5:6] + refused[8:9] + refused[10:14]:
        row = {'began': 0, 'sold': 0, 'price': 10_000}
        assert quote_case('quote with settings refused: ' + label, s, row, 'mananang', 0) is None
        assert CASES[-1]['expect'] == {'error': text}
        assert buy_case('buy with settings refused: ' + label, s, row, 'mananang', 0, most=U64_MAX) is None
        assert CASES[-1]['expect'] == {'error': text}
        gift_case('gift_least with settings refused: ' + label, s, row, 0)
        assert CASES[-1]['expect'] == {'error': text}
        assert band_price_case('band_price with settings refused: ' + label, s, 8, row, 0, 'most') is None
        assert CASES[-1]['expect'] == {'error': text}
    # The settings are judged before the name is.
    assert quote_case('quote with settings refused and no account name: the settings are said',
                      dict(DEFAULT, base=0), {'began': 0, 'sold': 0, 'price': 10_000}, 'A', 0) is None
    assert CASES[-1]['expect'] == {'error': BASE}


def the_floor_cases():
    for which, s in (('8', DEFAULT), ('5', SIX_PLACES)):
        shared = s['shared_from']
        for band in range(1, shared + 1):
            floor = lowest(s, band)
            what = ('the base' if band == shared else '(%d - %d)^2 x base' % (shared, band))
            name = plainest(s, band)
            row = quote_case('floor: band %d of %s stands at %s = %d, from a row that holds 0'
                             % (band, which, what, floor), s, {'began': 0, 'sold': 0, 'price': 0}, name, 0)
            assert row['price'] == floor
            quote_case('floor: band %d of %s, a row one unit under its floor' % (band, which), s,
                       {'began': 0, 'sold': 0, 'price': floor - 1}, name, 0)
            quote_case('floor: band %d of %s, a row at its floor' % (band, which), s,
                       {'began': 0, 'sold': 0, 'price': floor}, name, 0)
            quote_case('floor: band %d of %s, a row one unit over its floor' % (band, which), s,
                       {'began': 0, 'sold': 0, 'price': floor + 1}, name, 0)
    s = DEFAULT
    under = {'began': 1_000, 'sold': 3, 'price': 123}
    row = buy_case('a row under its floor: a buy writes the floor', s, under, 'alice', 1_000)
    assert row == {'began': 1_000, 'sold': 4, 'price': 90_000}
    quote_case('a row under its floor: a period end is corrected from the floor', s,
               {'began': 0, 'sold': 168 * 2, 'price': 123}, 'alice', WEEK)
    assert CASES[-1]['expect']['row']['price'] == 127_279
    quote_case('a row under its floor: several period ends', s, under, 'alice', 1_000 + 5 * WEEK)
    row = buy_case('a row under its floor: the sale that reaches the trigger is corrected from the floor', s,
                   {'began': 0, 'sold': 209, 'price': 1}, 'alice', 0)
    assert row == {'began': 0, 'sold': 0, 'price': 180_000}
    gift_case('a row under its floor: gift_least is of the floor', s, {'began': 0, 'sold': 0, 'price': 9_999}, 0)


def the_period_cases():
    s = DEFAULT
    five = plainest(s, 5)
    start = 3_730_000
    sold_100 = {'began': 0, 'sold': 100, 'price': start}
    quote_case('brought up: one second before the period ends nothing changes', s, sold_100, five, WEEK - 1)
    assert CASES[-1]['expect']['row'] == sold_100
    quote_case('a quote brought up to now across exactly one period end', s, sold_100, five, WEEK)
    assert CASES[-1]['expect']['row'] == {'began': WEEK, 'sold': 0, 'price': 2_877_757}
    quote_case('a quote brought up to now across several period ends in one step', s, sold_100, five,
               3 * WEEK + 5)
    assert CASES[-1]['expect']['row'] == {'began': 3 * WEEK, 'sold': 0, 'price': 719_439}
    quote_case('brought up: a period that began at an odd second ends a period after it', s,
               {'began': 1_000, 'sold': 100, 'price': start}, five, WEEK + 999)
    quote_case('brought up: a period that began at an odd second, its end', s,
               {'began': 1_000, 'sold': 100, 'price': start}, five, WEEK + 1_000)
    for sold, what in [(0, 'nothing'), (41, 'one under a quarter of the target'), (42, 'a quarter of the target'),
                       (43, 'one over a quarter of the target'), (84, 'half the target'),
                       (126, 'three quarters of the target'), (167, 'one under the target'),
                       (168, 'exactly the target: the price stands'), (169, 'one over the target'),
                       (209, 'just under the trigger')]:
        quote_case('period end: sold %s (%d of 168)' % (what, sold), s,
                   {'began': 0, 'sold': sold, 'price': start}, five, WEEK)
    for sold, what in [(300, 'over the trigger'), (671, 'one under 4 times the target'),
                       (672, '4 times the target: doubled'), (U32_MAX, 'the most a row holds')]:
        quote_case('period end: a row that holds %s (%d of 168), as a target lowered later leaves it'
                   % (what, sold), s, {'began': 0, 'sold': sold, 'price': start}, five, WEEK)
    # Nobody buys: every band from its opening, period by period, each case from the row before.
    for band in range(1, 9):
        name = plainest(s, band)
        period = s['bands'][band - 1]['period']
        row = opened(s, band)
        for n in range(1, 30):
            before = row
            row = quote_case('nobody buys: band %d after %d of its periods' % (band, n), s, row, name, n * period)
            if row['price'] == before['price']:
                break
        assert row['price'] == lowest(s, band)
        quote_case('nobody buys: band %d from its opening, 100 years in one step' % band, s, opened(s, band),
                   name, 36_525 * DAY)
        assert CASES[-1]['expect']['row']['price'] == lowest(s, band)
        quote_case('nobody buys: band %d from its opening, to the last second a row holds' % band, s,
                   opened(s, band), name, U32_MAX)
    for band, what in ((1, '120 days'), (2, '4 weeks')):
        period = s['bands'][band - 1]['period']
        name = plainest(s, band)
        row = {'began': 0, 'sold': 3, 'price': s['bands'][band - 1]['start']}
        quote_case('the period of band %d is %s: one second before its end' % (band, what), s, row, name,
                   period - 1)
        assert CASES[-1]['expect']['row'] == row
        quote_case('the period of band %d is %s: its end' % (band, what), s, row, name, period)
        assert CASES[-1]['expect']['row']['began'] == period
    # Other settings.
    for label, s, band in (('six decimal places, band 4 (step 3/2)', SIX_PLACES, 4),
                           ('the largest step, band 3 (step 255/254)', SMALL_STEPS, 3),
                           ('a step of 1, band 5', NO_STEP, 5)):
        b = s['bands'][band - 1]
        name = plainest(s, band)
        target = b['target']
        for sold in sorted({0, target * 4 // 9, target * 4 // 9 + 1, target // 2, target - 1, target, target + 1,
                            trips_at(s, band) - 1, target * 9 // 4, target * 9 // 4 + 1}):
            quote_case('period end, %s: sold %d of %d' % (label, sold, target), s,
                       {'began': 7, 'sold': sold, 'price': b['start']}, name, 7 + b['period'])
        quote_case('nobody buys, %s: 1000 periods in one step' % label, s, opened(s, band, 7), name,
                   7 + 1_000 * b['period'] + 1)
        quote_case('nobody buys, %s: to the last second a row holds' % label, s, opened(s, band, 7), name,
                   U32_MAX)
    quote_case('nobody buys, every name in one band: a period of one second, to the last second a row holds',
               ONE_BAND, {'began': 0, 'sold': 0, 'price': 1_000_000}, 'a', U32_MAX)


def the_trigger_cases():
    s = DEFAULT
    five = plainest(s, 5)
    start = 3_730_000
    row = buy_case('one sale below the early trigger (4 x 209 < 5 x 168): no correction', s,
                   {'began': 0, 'sold': 208, 'price': start}, five, 302_400)
    assert row == {'began': 0, 'sold': 209, 'price': start}
    at_trigger = {'began': 0, 'sold': 209, 'price': start}
    for now, what in [(0, 'in the first second'), (1, 'after one second'), (2, 'after two seconds'),
                      (189_000, 'after 2.1875 days: doubled'), (189_001, 'a second later: under doubled'),
                      (302_400, 'at mid-period'), (518_400, 'on day 6'),
                      (604_799, 'in the last second of the period')]:
        row = buy_case('the early trigger at exactly 4 x sold = 5 x target (sold 210, target 168), %s' % what, s,
                       at_trigger, five, now)
        assert row['began'] == now and row['sold'] == 0 and row['price'] > start
    # In one block: three sales in one second, the third reaches the trigger; the fourth pays the new price.
    row = {'began': 0, 'sold': 207, 'price': start}
    for n, what in enumerate(['the 208th', 'the 209th', 'the 210th reaches the trigger',
                              'the next pays the corrected price'], 1):
        row = buy_case('the early trigger in one block: sale %d of 4 in one second, %s' % (n, what), s, row,
                       five, 100_000)
    assert row == {'began': 100_000, 'sold': 1, 'price': 2 * start}
    # A new period begins at the early correction.
    row = buy_case('a new period after the early trigger: the sale that brings it, at mid-period', s,
                   {'began': 0, 'sold': 209, 'price': start}, five, 302_400, most=U64_MAX)
    quote_case('a new period after the early trigger: the old period end changes nothing', s, row, five, WEEK)
    assert CASES[-1]['expect']['row'] == row and CASES[-1]['expect']['quote']['until'] == 302_400 + WEEK
    quote_case('a new period after the early trigger: one second before the new period ends', s, row, five,
               302_400 + WEEK - 1)
    assert CASES[-1]['expect']['row'] == row
    quote_case('a new period after the early trigger: the new period ends, nothing sold in it', s, row, five,
               302_400 + WEEK)
    sold = buy_case('a new period after the early trigger: a sale in the new period', s, row, five, 400_000)
    assert sold == dict(row, sold=1)
    # A flood: band 3 (target 7, the 9th sale brings the correction), 27 names in one second.
    three = plainest(s, 3)
    row = opened(s, 3)
    for n in range(1, 28):
        row = buy_case('a flood: band 3, sale %d of 27 in one second' % n, s, row, three, 50)
    assert row == {'began': 50, 'sold': 0, 'price': 8 * 193_070_000}
    for n in range(1, 30):
        before = row
        row = quote_case('after the flood: band 3, %d of its periods with nobody buying' % n, s, row, three,
                         50 + n * WEEK)
        if row['price'] == before['price']:
            break
    assert row['price'] == lowest(s, 3)
    # The floor of every band reached, and left again by the sale that brings the early correction.
    for band in range(1, 9):
        name = plainest(s, band)
        floor = lowest(s, band)
        reached = quote_case('the floor of band %d reached: nobody buys for 50 years' % band, s, opened(s, band),
                             name, 18_262 * DAY)
        assert reached['price'] == floor and reached['sold'] == 0
        last = dict(reached, sold=trips_at(s, band) - 1)
        left = buy_case('the floor of band %d left again: the sale that reaches the trigger, a day into the period'
                        % band, s, last, name, reached['began'] + DAY)
        assert left['price'] > floor
    # Other settings.
    for label, s, band in (('six decimal places, band 4 (trigger 3/2, step 3/2)', SIX_PLACES, 4),
                           ('the largest trigger and step, band 3', SMALL_STEPS, 3),
                           ('a step of 1, band 5', NO_STEP, 5),
                           ('every name in one band', ONE_BAND, 1)):
        b = s['bands'][band - 1]
        name = plainest(s, band) if band > 1 else 'a'
        trips = trips_at(s, band)
        if trips > 1:
            row = buy_case('one sale below the early trigger, %s: no correction' % label, s,
                           {'began': 9, 'sold': trips - 2, 'price': b['start']}, name, 9)
            assert row == {'began': 9, 'sold': trips - 1, 'price': b['start']}
        for elapsed in sorted({0, 1, b['period'] // 3, b['period'] // 2, b['period'] - 1}):
            buy_case('the early trigger, %s: the sale that reaches it %d seconds into the period'
                     % (label, elapsed), s, {'began': 9, 'sold': trips - 1, 'price': b['start']}, name,
                     9 + elapsed)
    buy_case('the early trigger: a row that holds more than the trigger count, as a target lowered later leaves it',
             DEFAULT, {'began': 0, 'sold': 5_000, 'price': start}, five, 302_400)
    buy_case('the early trigger: a row that holds the most a row holds', DEFAULT,
             {'began': 0, 'sold': U32_MAX, 'price': start}, five, 302_400)


def the_largest_price_cases():
    s = DEFAULT
    plain, dear = plainest(s, 8), likeliest(s, 8)
    quote_case('the largest price: a quote of a name that adds as much again is 2^64 - 2', s,
               {'began': 0, 'sold': 0, 'price': PRICE_MOST}, dear, 0)
    assert CASES[-1]['expect']['quote']['total'] == U64_MAX - 1
    quote_case('the largest price: a row one unit over it is refused', s,
               {'began': 0, 'sold': 0, 'price': PRICE_MOST + 1}, plain, 0)
    quote_case('the largest price: a row that holds 2^64 - 1 is refused', s,
               {'began': 0, 'sold': 0, 'price': U64_MAX}, plain, 0)
    target = 577_374
    quote_case('the largest price: a period that sold its target leaves it', s,
               {'began': 0, 'sold': target, 'price': PRICE_MOST}, plain, WEEK)
    quote_case('the largest price: a period that sold one over its target is the overflow error', s,
               {'began': 0, 'sold': target + 1, 'price': PRICE_MOST}, plain, WEEK)
    assert CASES[-1]['expect'] == {'error': OVERFLOW}
    quote_case('the largest price: a period that sold nothing halves it', s,
               {'began': 0, 'sold': 0, 'price': PRICE_MOST}, plain, WEEK)
    buy_case('the largest price: a sale under the trigger is sold', s,
             {'began': 0, 'sold': 5, 'price': PRICE_MOST}, plain, 10, most=U64_MAX)
    buy_case('the largest price: the sale that reaches the trigger is the overflow error, and nothing is sold', s,
             {'began': 0, 'sold': 721_717, 'price': PRICE_MOST}, plain, 10, most=U64_MAX)
    assert CASES[-1]['expect'] == {'error': OVERFLOW}
    half = PRICE_MOST // 2
    row = buy_case('the largest price: half of it doubles to one unit under it', s,
                   {'began': 0, 'sold': 721_717, 'price': half}, plain, 10, most=U64_MAX)
    assert row['price'] == PRICE_MOST - 1
    buy_case('the largest price: one unit over half of it does not double', s,
             {'began': 0, 'sold': 721_717, 'price': half + 1}, plain, 10, most=U64_MAX)
    assert CASES[-1]['expect'] == {'error': OVERFLOW}
    gift_case('the largest price: gift_least of it does not fit', s, {'began': 0, 'sold': 0, 'price': PRICE_MOST},
              0)
    assert CASES[-1]['expect'] == {'error': OVERFLOW}
    gift_case('the largest price: gift_least of a row one unit over it is refused for the row', s,
              {'began': 0, 'sold': 0, 'price': PRICE_MOST + 1}, 0)
    assert place_adds(ONE_BAND, 'average', 1) == 0
    gift_case('the largest price: gift_least of it at 1 times, where a single letter adds nothing', ONE_BAND,
              {'began': 0, 'sold': 0, 'price': PRICE_MOST}, 0)


def the_buy_cases():
    s = DEFAULT
    row = {'began': 10, 'sold': 20, 'price': 30_000}
    said = quote_case('a quote and the buy that follows it: the quote', s, row, 'alphabet', 11)
    assert said == row
    total = CASES[-1]['expect']['quote']['total']
    after = buy_case('a quote and the buy that follows it: the buy', s, row, 'alphabet', 11)
    assert CASES[-1]['expect']['quote'] == CASES[-2]['expect']['quote'] and after == dict(row, sold=21)
    assert CASES[-1]['most'] == total
    assert buy_case('most: one unit under what the name costs is refused, and says both', s, row, 'alphabet', 11,
                    under=1) is None
    assert CASES[-1]['expect'] == {'error': '%s: %d > %d' % (TOO_DEAR, total, total - 1)}
    assert buy_case('most: 0 is refused', s, row, 'alphabet', 11, most=0) is None
    assert buy_case('most: one unit over what the name costs', s, row, 'alphabet', 11, most=total + 1) == after
    assert buy_case('most: the most 64 bits hold', s, row, 'alphabet', 11, most=U64_MAX) == after
    # The most is held against the price after the row is brought up.
    late = {'began': 0, 'sold': 336, 'price': 3_730_000}
    assert buy_case('most: what the name cost before a period end is too little after it', s, late, 'alice',
                    WEEK, most=quote(s, late, 'alice', WEEK - 1)[0]['total']) is None
    # A buy across a period end counts in the new period.
    after = buy_case('a buy across a period end is the first sale of the new period', s,
                     {'began': 0, 'sold': 100, 'price': 3_730_000}, 'alice', WEEK + 3)
    assert after == {'began': WEEK, 'sold': 1, 'price': 2_877_757}


def the_time_cases():
    s = DEFAULT
    row = {'began': 1_000, 'sold': 0, 'price': 10_000}
    plain = plainest(s, 8)
    quote_case('time: a quote one second before the period began is refused', s, row, plain, 999)
    assert CASES[-1]['expect'] == {'error': TIME}
    buy_case('time: a buy one second before the period began is refused', s, row, plain, 999, most=U64_MAX)
    gift_case('time: gift_least one second before the period began is refused', s, row, 999)
    quote_case('time: a quote in the second the period began', s, row, plain, 1_000)
    quote_case('time: a quote in the last second a row holds', s, row, plain, U32_MAX)
    quote_case('time: a quote one second past what a row holds is refused', s, row, plain, U32_MAX + 1)
    assert CASES[-1]['expect'] == {'error': TIME}
    buy_case('time: a buy one second past what a row holds is refused', s, row, plain, U32_MAX + 1, most=U64_MAX)
    gift_case('time: gift_least one second past what a row holds is refused', s, row, U32_MAX + 1)
    quote_case('time: the most 64 bits hold is refused', s, row, plain, U64_MAX)
    last = {'began': U32_MAX, 'sold': 0, 'price': 10_000}
    quote_case('time: a period that began in the last second a row holds ends past it', s, last, plain, U32_MAX)
    assert CASES[-1]['expect']['quote']['until'] == U32_MAX + WEEK
    after = buy_case('time: the early trigger in the last second a row holds', s,
                     {'began': U32_MAX - 5, 'sold': 721_717, 'price': 10_000}, plain, U32_MAX)
    assert after['began'] == U32_MAX
    # A row's price is judged before the time is.
    quote_case('time: a row over the largest price at a time before it began is refused for the row', s,
               {'began': 1_000, 'sold': 0, 'price': PRICE_MOST + 1}, plain, 999)
    assert CASES[-1]['expect'] == {'error': ROW}


def the_name_cases():
    s = DEFAULT
    refused = ['', '-a', 'a-', 'a--b', 'A', 'Alice', 'a_b', 'a.b', 'a b', 'alice+1', 'alice+', '#0123456789abc',
               'caf\u00e9', 'aaaaaaaaaaaaaaaaaaaaaaaaa', 'a' * 100]
    for name in refused:
        assert quote_case('not an account name: quote %s' % json.dumps(name), s, opened(s, 8), name, 0) is None
        assert CASES[-1]['expect'] == {'error': NAME}
    for name in ['', 'alice+1', 'A']:
        assert buy_case('not an account name: buy %s' % json.dumps(name), s, opened(s, 8), name, 0,
                        most=U64_MAX) is None
    # The crate judges no name: these are priced like any other.
    names = ['x-admin', 'x-a', '0', '9', '0a', 'a-0', '123', 'a-b-c-d-e-f-g-h-i-j-k-l']
    # The owner's examples and names of every length.
    names += ['a', 's', 'q', 'ex', 'qx', 'bob', 'dan', 'btc', 'xqx', 'john', 'alice', 'qzxjv', 'wallet',
              'michael', 'bitcoin', 'satoshi', 'psibase', 'alphabet', 'exchange', 'x7q9z2k8', '9c6u6u5j',
              'blacksmith', 'wallet-fan', 'sunflower-garden', 'alphabet4434344343543524',
              'qqqqqqqqqqqqqqqqqqqqqqqq', 'x7q9z2k8v4j6w3p5y1b0h9f8', 'aaaaaaaaaaaaaaaaaaaaaaaa']
    for name in names:
        band = min(len(name), 8)
        assert quote_case('a name: %s (%d letters, band %d)' % (name, len(name), band), s, opened(s, band),
                          name, 0) is not None
    # The names of fewest and of most bits of every length.
    for letters in range(1, LETTERS_MOST + 1):
        band = min(letters, 8)
        for what, name in (('fewest', ENDS[letters][1]), ('most', ENDS[letters][3])):
            if name not in names:
                quote_case('a name: %s, of the %s bits of %d letters' % (name, what, letters), s,
                           opened(s, band), name, 0)
                names.append(name)
    # A name whose number is a hash (its letters do not pack into an account number: so say the shared
    # vectors of account names) has a spelling like any other and is priced by the same formula.
    packed = {row['name']: not row['hashed'] for row in json.loads(ACCOUNT_NAMES.read_text())['names']}
    for name in ['5s2aj-g', '0ff1ciai', 'keo-rlyonneyntaff67cdx4o']:
        assert packed[name] is False and packed['alice'] is True
        band = min(len(name), 8)
        quote_case('a name whose number is a hash: %s, by the same formula in band %d' % (name, band), s,
                   {'began': 0, 'sold': 0, 'price': 7_777_777}, name, 0)
        buy_case('a name whose number is a hash: buy %s' % name, s, {'began': 0, 'sold': 0, 'price': 7_777_777},
                 name, 0)
    # Other rules of the letters' part.
    for label, other in (('six decimal places (shared from 5, powers 2 and 2)', SIX_PLACES),
                         ('every name in one band', ONE_BAND),
                         ('the largest trigger and step (shared from 3, powers 1 and 0)', SMALL_STEPS)):
        shared = other['shared_from']
        for name in ['a', 's', 'ex', 'bob', 'xqx', 'john', 'alice', 'shang', 'wallet', 'mananang', 'alphabet',
                     'sunflower-garden', 'man120000000000000000000', 'x7q9z2k8v4j6w3p5y1b0h9f8',
                     ENDS[shared][1], ENDS[shared][3], ENDS[24][1], ENDS[24][3]]:
            label_of = 'a name under %s: %s' % (label, name)
            if label_of not in LABELS:
                band = min(len(name), shared)
                quote_case(label_of, other, {'began': 0, 'sold': 0, 'price': 987_654_321_987}, name, 0)


def the_gift_cases():
    s = DEFAULT
    opening = opened(s, 8)
    gift_case('gift_least: the defaults, as the shared band opens', s, opening, 0)
    assert CASES[-1]['expect'] == {'gift': 4 * (10_000 + ((10_000 * place_adds(s, 'average', 8)) >> 32))}
    risen = buy_case('gift_least: the sale that brings the early correction of the shared band', s,
                     {'began': 0, 'sold': 721_717, 'price': 10_000}, plainest(s, 8), 1_000)
    assert risen == {'began': 1_000, 'sold': 0, 'price': 20_000}
    gift_case('gift_least: after the shared band has risen by an early correction', s, risen, 1_000)
    gift_case('gift_least: one second before that period ends', s, risen, 1_000 + WEEK - 1)
    assert CASES[-1]['expect'] == CASES[-2]['expect']
    gift_case('gift_least: after it has fallen back to its floor', s, risen, 1_000 + WEEK)
    assert CASES[-1]['expect'] == CASES[-5]['expect']
    twice = {'began': 0, 'sold': 0, 'price': 40_000}
    for periods in range(0, 4):
        gift_case('gift_least: a row last written %d periods ago is brought up first' % periods, s, twice,
                  periods * WEEK + 17)
    gift_case('gift_least: a period that sold over its target', s, {'began': 0, 'sold': 700_000, 'price': 10_000},
              WEEK)
    for label, other in (('six decimal places (10 times)', SIX_PLACES), ('every name in one band (1 times)', ONE_BAND),
                         ('the largest trigger and step (255 times)', SMALL_STEPS), ('a step of 1', NO_STEP),
                         ('the shared band opens over the base', SHARED_OVER)):
        shared = other['shared_from']
        period = other['bands'][shared - 1]['period']
        gift_case('gift_least, %s: as the shared band opens' % label, other, opened(other, shared, 100), 100)
        gift_case('gift_least, %s: one second before its first period ends' % label, other,
                  opened(other, shared, 100), 100 + period - 1)
        gift_case('gift_least, %s: after one period' % label, other, opened(other, shared, 100), 100 + period)
        gift_case('gift_least, %s: after 40 periods' % label, other, opened(other, shared, 100), 100 + 40 * period)
        last = dict(opened(other, shared, 100), sold=trips_at(other, shared) - 1)
        name = plainest(other, shared) if shared > 1 else 'a'
        up = buy_case('gift_least, %s: the sale that brings the early correction' % label, other, last, name, 100)
        gift_case('gift_least, %s: after that early correction' % label, other, up, 100)
    gift_case('gift_least: the largest gift that fits, 255 times', SMALL_STEPS,
              {'began': 0, 'sold': 0, 'price': U64_MAX // 255 * 4 // 5}, 0)
    gift_case('gift_least: a gift that does not fit, 255 times', SMALL_STEPS,
              {'began': 0, 'sold': 0, 'price': U64_MAX // 255 + 1}, 0)
    assert CASES[-1]['expect'] == {'error': OVERFLOW}


def the_band_price_cases():
    for label, s in (('the defaults', DEFAULT), ('six decimal places', SIX_PLACES),
                     ('every name in one band', ONE_BAND), ('the largest trigger and step', SMALL_STEPS)):
        shared = s['shared_from']
        for band in range(1, shared + 1):
            b = s['bands'][band - 1]
            name = plainest(s, band) if band > 1 else 'a'
            rows = [('at its opening price', opened(s, band, 10), 10)]
            risen = buy(s, dict(opened(s, band, 10), sold=trips_at(s, band) - 1), name, 10 + b['period'] // 2,
                        U64_MAX)[1]
            rows.append(('after an early correction', risen, risen['began']))
            far = periods_to_the_floor(s, band, opened(s, band, 10))
            rows.append(('at its floor, the row brought up over %d periods with nobody buying' % far,
                         opened(s, band, 10), 10 + far * b['period']))
            for what, row, now in rows:
                prices = [band_price_case('band_price, %s: band %d %s, %s' % (label, band, what, place), s, band,
                                          row, now, place) for place in PLACES]
                standing = brought_up(s, band, row, now)['price']
                assert prices[0] == standing <= prices[1] <= prices[2] <= 2 * standing, prices
                if band == 1:
                    assert prices[0] == prices[1] == prices[2]
                else:
                    assert prices[2] == 2 * standing
            assert brought_up(s, band, opened(s, band, 10), 10 + far * b['period'])['price'] == lowest(s, band)
            # Across period ends.
            target, end = b['target'], 10 + b['period']
            under = dict(opened(s, band, 10), sold=target // 2)
            over = dict(opened(s, band, 10), sold=min(target + max(1, target // 8), trips_at(s, band) - 1))
            far = periods_to_the_floor(s, band, under)
            for place in PLACES:
                down = band_price_case(
                    'band_price, %s: band %d at the end of a period that sold under its target (%d of %d), %s'
                    % (label, band, under['sold'], target, place), s, band, under, end, place)
                idle = band_price_case(
                    'band_price, %s: band %d after that period and %d more with nobody buying, %s'
                    % (label, band, far - 1, place), s, band, under, 10 + far * b['period'], place)
                if place == 'plain':
                    assert down <= b['start'] and brought_up(s, band, under, end)['began'] == end
                    assert idle == lowest(s, band)
                    assert idle == band_price(s, band, under, 10 + (far + 1) * b['period'], place)
            before = band_price_case(
                'band_price, %s: band %d one second before that period ends, plain' % (label, band), s, band,
                under, end - 1, 'plain')
            assert before == b['start']
            up = band_price_case(
                'band_price, %s: band %d at the end of a period that sold over its target and under its trigger '
                '(%d of %d), plain' % (label, band, over['sold'], target), s, band, over, end, 'plain')
            assert up >= b['start'] and target <= over['sold'] < trips_at(s, band)
            # the place `most` is what the band's likeliest name is quoted at
            if band > 1:
                assert quote(s, opened(s, band), likeliest(s, band), 0)[0]['total'] == band_price(
                    s, band, opened(s, band), 0, 'most')
            assert quote(s, opened(s, band), name, 0)[0]['total'] == band_price(s, band, opened(s, band), 0, 'plain')
    s = DEFAULT
    row = opened(s, 8)
    assert band_price_case('band_price: 0 letters are refused', s, 0, row, 0, 'plain') is None
    assert CASES[-1]['expect'] == {'error': LETTERS_0}
    for letters in (9, 24, 25, 255):
        assert band_price_case('band_price: %d letters are the shared band' % letters, s, letters, row, 0,
                               'average') == band_price(s, 8, row, 0, 'average')
    band_price_case('band_price: a row under its floor stands at the floor', s, 6,
                    {'began': 0, 'sold': 0, 'price': 5}, 0, 'most')
    assert CASES[-1]['expect'] == {'price': 80_000}
    band_price_case('band_price: a row last written 2 periods ago is brought up first', s, 4,
                    {'began': 0, 'sold': 0, 'price': 26_830_000}, 2 * WEEK, 'average')
    band_price_case('band_price: a time before the period began is refused', s, 4,
                    {'began': 5, 'sold': 0, 'price': 26_830_000}, 4, 'plain')
    assert CASES[-1]['expect'] == {'error': TIME}
    band_price_case('band_price: a row over the largest price is refused', s, 4,
                    {'began': 0, 'sold': 0, 'price': PRICE_MOST + 1}, 0, 'plain')
    assert CASES[-1]['expect'] == {'error': ROW}
    band_price_case('band_price: the largest price at the place most is 2^64 - 2', s, 4,
                    {'began': 0, 'sold': 0, 'price': PRICE_MOST}, 0, 'most')
    assert CASES[-1]['expect'] == {'price': U64_MAX - 1}
    # The figures other services will charge by, at the default openings.
    assert band_price(s, 6, opened(s, 6), 0, 'most') == 1_036_000
    assert band_price(s, 4, opened(s, 4), 0, 'plain') == 26_830_000
    assert band_price(s, 4, opened(s, 4), 0, 'average') == 30_183_750
    assert band_price(s, 7, opened(s, 7), 0, 'plain') == 72_000
    assert band_price(s, 7, opened(s, 7), 0, 'average') == 81_000


def build():
    check_the_rule()
    the_settings_cases()
    the_floor_cases()
    the_period_cases()
    the_trigger_cases()
    the_largest_price_cases()
    the_buy_cases()
    the_time_cases()
    the_name_cases()
    the_gift_cases()
    the_band_price_cases()
    # Every text is in the file, and every kind with an answer and with a refusal.
    texts = {c['expect']['error'].split(':')[0] + ':' + c['expect']['error'].split(':')[1]
             if c['expect'].get('error', '').startswith('name price') else c['expect'].get('error')
             for c in CASES}
    for text in TEXTS:
        assert text in texts, text
    for kind in ('settings', 'quote', 'buy', 'gift_least', 'band_price'):
        assert any(c['kind'] == kind and 'error' in c['expect'] for c in CASES), kind
        assert any(c['kind'] == kind and 'error' not in c['expect'] for c in CASES), kind
    description = (
        'What an account name costs. Written by tools/gen-name-price-vectors.py, a model of the rule written '
        'apart from any implementation (the rule is in its head): do not edit. Every number here is worked out '
        'by that script, the letters\' part included (from rust/psibase_names/src/account-model.bin); none is '
        'taken from the crate rust/psibase_name_price, whose tests read this file. Numbers are exact unsigned '
        '64-bit integers: read them as such, not as floating point. Every case stands alone: `case` is its own '
        'name, `kind` is the call, `settings` are the settings in full, and `expect` is the answer, or `error` '
        'with the exact text of the refusal. kind `settings`: are the settings taken (`ok`). kind `quote`: '
        'quote(settings, row, name, now) gives `quote` (band, base = the band\'s standing price, added = what '
        'the letters add, total, until = when the period ends) and `row`, the row brought up to now; nothing '
        'is written. kind `buy`: buy(settings, row, name, now, most) gives the same `quote` and the `row` to '
        'write after the sale. kind `gift_least`: gift_least(settings, row, now), where row is the shared '
        'band\'s, gives `gift`. kind `band_price`: band_price(settings, letters, row, now, place), with place '
        'one of plain, average, most, gives `price`. A row is began, sold, price; `settings.bands[L - 1]` is the band of L letters, '
        'the last the shared band. A chain of cases (a flood, years with nobody buying) is written out case by '
        'case, each with the row the one before it left.')
    lines = ',\n'.join('  ' + json.dumps(c, ensure_ascii=True) for c in CASES)
    return '{\n "description": %s,\n "cases": [\n%s\n ]\n}\n' % (json.dumps(description), lines)


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUTPUT.exists() or OUTPUT.read_text() != text:
            sys.exit('%s is not what tools/gen-name-price-vectors.py writes' % OUTPUT.relative_to(ROOT))
        print('%s is current (%d cases)' % (OUTPUT.relative_to(ROOT), len(CASES)))
    elif sys.argv[1:]:
        sys.exit('usage: tools/gen-name-price-vectors.py [--check]')
    else:
        OUTPUT.write_text(text)
        print('wrote %s (%d cases)' % (OUTPUT.relative_to(ROOT), len(CASES)))


if __name__ == '__main__':
    main()
