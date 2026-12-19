"""AccountNumber reference coder for the Python chain integration tests."""

from bisect import bisect_right
from itertools import accumulate
from pathlib import Path

SYMBOLS = "\0eaorintsldhmcuygbpkw-f12v0j3z9x47856q"
HALF = 1 << 31
QUARTER = HALF >> 1
MASK = (1 << 32) - 1


def _model():
    model = (Path(__file__).resolve().parents[3] /
             "rust/psibase_names/src/account-model.bin").read_bytes()
    for offset in range(0, len(model), 21):
        data = model[offset:offset + 19]
        weights = (1 << exponent for byte in data for exponent in (byte & 15, byte >> 4))
        yield list(accumulate(weights, initial=0))


ROWS = list(_model())


def _narrow(low, high, row, symbol):
    width = high - low + 1
    return (low + width * row[symbol] // row[-1],
            low + width * row[symbol + 1] // row[-1] - 1)


def encode(name):
    low, high, row = 0, MASK, ROWS[0]
    bits = ""
    deferred = 0
    for ch in name + "\0":
        symbol = SYMBOLS.index(ch)
        low, high = _narrow(low, high, row, symbol)
        row = ROWS[symbol]
        while True:
            if (low ^ high) < HALF:
                bits += ("1" + "0" * deferred if low >= HALF else "0" + "1" * deferred)
                deferred = 0
            elif QUARTER <= low and high < 3 * QUARTER:
                deferred += 1
                low -= QUARTER
                high -= QUARTER
            else:
                break
            if len(bits) + deferred > 53:
                return None
            low, high = (low * 2) & MASK, (high * 2 + 1) & MASK
    bits += ("1" + "0" * (deferred + 1) if low >= QUARTER else "0" + "1" * (deferred + 1))
    return int(bits.ljust(55, "0"), 2)


def decode(payload):
    low, high, row = 0, MASK, ROWS[0]
    value = payload >> 23
    remaining = iter(f"{payload & ((1 << 23) - 1):023b}")
    result = ""
    for _ in range(25):
        scaled = ((value - low + 1) * row[-1] - 1) // (high - low + 1)
        symbol = bisect_right(row, scaled) - 1
        if not symbol:
            return result if encode(result) == payload else ""
        result += SYMBOLS[symbol]
        low, high = _narrow(low, high, row, symbol)
        row = ROWS[symbol]
        while (low ^ high) < HALF or (QUARTER <= low and high < 3 * QUARTER):
            offset = QUARTER if (low ^ high) >= HALF else 0
            low = ((low - offset) * 2) & MASK
            high = ((high - offset) * 2 + 1) & MASK
            value = ((value - offset) * 2 + int(next(remaining, "0"))) & MASK
    return ""
