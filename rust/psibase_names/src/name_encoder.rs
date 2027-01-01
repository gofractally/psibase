//! Static first-order arithmetic coder for the 55-bit AccountNumber payload.
//! Encoding is integer-only, including during constant evaluation. A row
//! contains 38 four-bit frequency exponents followed by a little-endian total.

const SYMBOLS: &[u8; 38] = b"\0eaorintsldhmcuygbpkw-f12v0j3z9x47856q";
const MODEL: &[u8; 798] = include_bytes!("account-model.bin");
const ROW_SIZE: usize = 21;
const QUARTER: u64 = 1 << 30;
const HALF: u64 = 2 * QUARTER;
const MASK: u64 = 2 * HALF - 1;
pub(crate) const BITS: u32 = 55;

const fn frequency(row: usize, symbol: usize) -> u64 {
    let byte = MODEL[row + symbol / 2];
    1 << ((byte >> ((symbol & 1) * 4)) & 15)
}

const fn total(row: usize) -> u64 {
    MODEL[row + 19] as u64 | (MODEL[row + 20] as u64) << 8
}

/// What the coder's model gives the letter `next` after the letter
/// `previous`: the exponent of its weight (the weight is 2 to that power)
/// and the total of the weights `previous` is followed by. The chance the
/// model gives `next` there is the weight over the total, so a name takes
/// about the sum of `log2(total) - exponent` bits over its letters and its
/// end.
///
/// Both are bytes of a name's spelling; 0 stands for the start of a name
/// as `previous` and for its end as `next`. None: not a letter of a name.
pub const fn model_weight(previous: u8, next: u8) -> Option<(u32, u32)> {
    let (Some(row), Some(symbol)) = (symbol_of(previous), symbol_of(next)) else {
        return None;
    };
    let byte = MODEL[row * ROW_SIZE + symbol / 2];
    Some((
        ((byte >> ((symbol & 1) * 4)) & 15) as u32,
        total(row * ROW_SIZE) as u32,
    ))
}

const fn symbol_of(byte: u8) -> Option<usize> {
    match byte {
        0 => Some(0),
        b'-' | b'0'..=b'9' | b'a'..=b'z' => Some(LOOKUP[(byte - b'-') as usize] as usize),
        _ => None,
    }
}

// Read the packed row directly. The first frequency in each byte is
// stored in its low nibble.
const fn cumulative(row: usize, symbol: usize) -> u64 {
    let mut sum = 0;
    let mut j = 0;
    while j < symbol / 2 {
        let pair = MODEL[row + j];
        sum += (1 << (pair & 15)) + (1 << (pair >> 4));
        j += 1;
    }
    if symbol & 1 != 0 {
        sum += frequency(row, symbol - 1);
    }
    sum
}

const fn lookup() -> [u8; 78] {
    let mut table = [0; 78]; // '-' through 'z'
    let mut i = 1;
    while i < SYMBOLS.len() {
        table[(SYMBOLS[i] - b'-') as usize] = i as u8;
        i += 1;
    }
    table
}
const LOOKUP: [u8; 78] = lookup();

// Inclusive 32-bit interval. A normalized interval has width > 2^30,
// so all positive frequencies have a non-empty subinterval. The largest
// intermediate (2^32 * row total) fits in 64 bits.
#[derive(Copy, Clone)]
struct Interval {
    low: u64,
    high: u64,
}
impl Interval {
    const FULL: Self = Self { low: 0, high: MASK };

    const fn narrow(self, row: usize, symbol: usize, start: u64) -> Self {
        let width = self.high - self.low + 1;
        Self {
            low: self.low + width * start / total(row),
            high: self.low + width * (start + frequency(row, symbol)) / total(row) - 1,
        }
    }

    const fn common_bit(self) -> bool {
        (self.low ^ self.high) & HALF == 0
    }

    const fn middle_half(self) -> bool {
        self.low >= QUARTER && self.high < 3 * QUARTER
    }

    const fn shift(self, offset: u64) -> Self {
        Self {
            low: ((self.low - offset) << 1) & MASK,
            high: (((self.high - offset) << 1) | 1) & MASK,
        }
    }
}

const fn emit(code: u64, one: bool, pending: u32) -> u64 {
    // Deferred bits are the complement of the next emitted bit.
    let first = 1u64 << pending;
    (code << (pending + 1)) | if one { first } else { first - 1 }
}

/// The input is a validated base spelling in the first len bytes of text.
/// Symbol zero is the initial context and the end-of-name marker.
pub(crate) const fn encode(text: &[u8], len: usize) -> Option<u64> {
    let mut interval = Interval::FULL;
    let mut row = 0;
    let mut code = 0;
    let mut pending = 0;
    let mut used = 0;
    let mut pos = 0;
    while pos <= len {
        let symbol = if pos == len {
            0
        } else {
            LOOKUP[(text[pos] - b'-') as usize] as usize
        };
        interval = interval.narrow(row, symbol, cumulative(row, symbol));
        row = symbol * ROW_SIZE;
        while interval.common_bit() || interval.middle_half() {
            // Every shift commits one bit, even if it cannot be emitted yet.
            // Two more are always needed for termination.
            if used == BITS - 2 {
                return None;
            }
            used += 1;
            if interval.common_bit() {
                code = emit(code, interval.low >= HALF, pending);
                pending = 0;
                interval = interval.shift(0);
            } else {
                pending += 1;
                interval = interval.shift(QUARTER);
            }
        }
        pos += 1;
    }
    code = emit(code, interval.low >= QUARTER, pending + 1);
    Some(code << (BITS - used - 2))
}

/// Only the canonical encoding of a valid spelling has a text form.
/// Keep the output and input bounded even for arbitrary wire values.
/// The spelling is the first `len` bytes of the returned array.
pub(crate) const fn decode_bytes(
    payload: u64,
) -> Option<(
    [u8; crate::account_number::MAX_ACCOUNT_NAME_LENGTH as usize],
    usize,
)> {
    let mut bits = payload << (64 - BITS);
    let mut value = bits >> 32;
    bits <<= 32;
    let mut interval = Interval::FULL;
    let mut row = 0;
    let mut bytes = [0; crate::account_number::MAX_ACCOUNT_NAME_LENGTH as usize];
    let mut pos = 0;
    while pos <= bytes.len() {
        let width = interval.high - interval.low + 1;
        let scaled = ((value - interval.low + 1) * total(row) - 1) / width;
        let mut symbol = 0;
        let mut start = 0;
        while start + frequency(row, symbol) <= scaled {
            start += frequency(row, symbol);
            symbol += 1;
        }
        if symbol == 0 {
            if !crate::account_number::valid_base(&bytes, pos) {
                return None;
            }
            return match encode(&bytes, pos) {
                Some(code) if code == payload => Some((bytes, pos)),
                _ => None,
            };
        }
        if pos == bytes.len() {
            return None;
        }
        bytes[pos] = SYMBOLS[symbol];
        interval = interval.narrow(row, symbol, start);
        row = symbol * ROW_SIZE;
        while interval.common_bit() || interval.middle_half() {
            let offset = if interval.common_bit() { 0 } else { QUARTER };
            interval = interval.shift(offset);
            value = (((value - offset) << 1) | (bits >> 63)) & MASK;
            bits <<= 1;
        }
        pos += 1;
    }
    None
}

pub(crate) fn decode(payload: u64) -> Option<String> {
    let (bytes, len) = decode_bytes(payload)?;
    Some(std::str::from_utf8(&bytes[..len]).ok()?.to_owned())
}

#[cfg(test)]
#[test]
fn model_weight_is_the_coders_own() {
    for (r, &previous) in SYMBOLS.iter().enumerate() {
        for (s, &next) in SYMBOLS.iter().enumerate() {
            let (exponent, sum) = model_weight(previous, next).unwrap();
            assert_eq!(1u64 << exponent, frequency(r * ROW_SIZE, s));
            assert_eq!(sum as u64, total(r * ROW_SIZE));
        }
    }
    for byte in [b'A', b'_', b'.', b'/', b':', b'{', 1, 255] {
        assert_eq!(model_weight(byte, b'a'), None);
        assert_eq!(model_weight(b'a', byte), None);
    }
}

#[cfg(test)]
#[test]
fn model_totals_are_exact() {
    for row in (0..MODEL.len()).step_by(ROW_SIZE) {
        assert_eq!(total(row), cumulative(row, SYMBOLS.len()));
        assert!(total(row) <= 32768);
    }
}
