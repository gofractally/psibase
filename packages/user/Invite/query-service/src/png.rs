//! A PNG writer for a picture of few colours: 8-bit palette, every row
//! filtered against the row above it, and the smallest deflate that takes
//! advantage of it (one block of fixed Huffman codes whose only match is
//! "the byte before, again"). A picture of flat areas is mostly rows equal
//! to the row above, which the filter turns into runs of zero and the runs
//! into a few bytes each. Nothing is linked for it.

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
}
const CRC: [u32; 256] = crc_table();

pub fn crc32(parts: &[&[u8]]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for part in parts {
        for byte in *part {
            c = CRC[((c ^ *byte as u32) & 0xff) as usize] ^ (c >> 8);
        }
    }
    !c
}

pub fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // (5552 bytes: the most that cannot overflow before the remainder is taken.)
    for chunk in bytes.chunks(5552) {
        for byte in chunk {
            a += *byte as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

/// Bits, least significant first, as deflate wants them.
struct Bits {
    out: Vec<u8>,
    hold: u32,
    held: u32,
}
impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.hold |= value << self.held;
        self.held += count;
        while self.held >= 8 {
            self.out.push(self.hold as u8);
            self.hold >>= 8;
            self.held -= 8;
        }
    }
    /// A Huffman code: its bits go most significant first.
    fn code(&mut self, code: u32, count: u32) {
        let mut reversed = 0;
        for bit in 0..count {
            reversed |= ((code >> bit) & 1) << (count - 1 - bit);
        }
        self.put(reversed, count);
    }
    /// A literal or length symbol of the fixed code.
    fn symbol(&mut self, symbol: u32) {
        match symbol {
            0..=143 => self.code(0x30 + symbol, 8),
            144..=255 => self.code(0x190 + symbol - 144, 9),
            256..=279 => self.code(symbol - 256, 7),
            _ => self.code(0xc0 + symbol - 280, 8),
        }
    }
    /// "The byte before, `length` times" (3 to 258).
    fn run(&mut self, length: u32) {
        const BASE: [u32; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        const EXTRA: [u32; 29] = [
            0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
        ];
        let index = BASE.iter().rposition(|base| *base <= length).unwrap();
        self.symbol(257 + index as u32);
        self.put(length - BASE[index], EXTRA[index]);
        // The distance 1: code 0 of five bits, no extra bits.
        self.code(0, 5);
    }
}

/// `data` as a zlib stream.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits {
        out: Vec::with_capacity(data.len() / 16 + 64),
        hold: 0,
        held: 0,
    };
    bits.out.extend_from_slice(&[0x78, 0x01]);
    // The last block, fixed codes.
    bits.put(1, 1);
    bits.put(1, 2);
    let mut at = 0;
    while at < data.len() {
        let byte = data[at];
        bits.symbol(byte as u32);
        at += 1;
        let mut same = 0;
        while at + same < data.len() && data[at + same] == byte {
            same += 1;
        }
        while same >= 3 {
            let length = same.min(258);
            // (A run may not leave a rest shorter than a run can be.)
            let length = if same - length > 0 && same - length < 3 {
                length - 3
            } else {
                length
            };
            bits.run(length as u32);
            at += length;
            same -= length;
        }
    }
    bits.symbol(256);
    if bits.held > 0 {
        bits.put(0, 8 - bits.held);
    }
    let mut out = bits.out;
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32(&[kind, body]).to_be_bytes());
}

/// The picture as a PNG: `pixels` are `width * height` indexes into
/// `palette` (at most 256 colours), rows top to bottom.
pub fn encode(width: u32, height: u32, palette: &[[u8; 3]], pixels: &[u8]) -> Vec<u8> {
    assert!(palette.len() <= 256 && pixels.len() == (width * height) as usize);
    let (w, h) = (width as usize, height as usize);
    // Each row: the filter's number (2: the difference to the row above), then the row.
    let mut raw = Vec::with_capacity((w + 1) * h);
    for y in 0..h {
        raw.push(2);
        let row = &pixels[y * w..(y + 1) * w];
        if y == 0 {
            raw.extend_from_slice(row);
        } else {
            let above = &pixels[(y - 1) * w..y * w];
            raw.extend(
                row.iter()
                    .zip(above)
                    .map(|(here, up)| here.wrapping_sub(*up)),
            );
        }
    }
    let mut out = Vec::with_capacity(raw.len() / 8 + 1024);
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // 8 bits a pixel, palette, deflate, the standard filters, not interlaced.
    header.extend_from_slice(&[8, 3, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    let colours: Vec<u8> = palette.iter().flatten().copied().collect();
    chunk(&mut out, b"PLTE", &colours);
    chunk(&mut out, b"IDAT", &deflate(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A reader for what [`encode`] writes, and for any PNG of the same kind
/// (8-bit palette, not interlaced, fixed or stored deflate blocks): the
/// tests check the writer against it, and it checks every checksum.
#[cfg(test)]
pub mod read {
    use super::*;

    pub struct Picture {
        pub width: u32,
        pub height: u32,
        pub palette: Vec<[u8; 3]>,
        pub pixels: Vec<u8>,
    }
    impl Picture {
        pub fn at(&self, x: u32, y: u32) -> [u8; 3] {
            self.palette[self.pixels[(y * self.width + x) as usize] as usize]
        }
    }

    struct In<'a> {
        data: &'a [u8],
        at: usize,
        bit: u32,
    }
    impl In<'_> {
        fn bits(&mut self, count: u32) -> u32 {
            let mut value = 0;
            for i in 0..count {
                let bit = (self.data[self.at] >> self.bit) & 1;
                value |= (bit as u32) << i;
                self.bit += 1;
                if self.bit == 8 {
                    self.bit = 0;
                    self.at += 1;
                }
            }
            value
        }
        fn code(&mut self, count: u32) -> u32 {
            (0..count).fold(0, |value, _| (value << 1) | self.bits(1))
        }
        fn symbol(&mut self) -> u32 {
            let seven = self.code(7);
            if seven <= 0b0010111 {
                return 256 + seven;
            }
            let eight = (seven << 1) | self.bits(1);
            if (0x30..=0xbf).contains(&eight) {
                return eight - 0x30;
            }
            if (0xc0..=0xc7).contains(&eight) {
                return 280 + eight - 0xc0;
            }
            let nine = (eight << 1) | self.bits(1);
            144 + nine - 0x190
        }
    }

    pub fn inflate(stream: &[u8]) -> Vec<u8> {
        assert_eq!(stream[0] & 0x0f, 8, "deflate");
        assert_eq!(
            u16::from_be_bytes([stream[0], stream[1]]) % 31,
            0,
            "the zlib header checks itself"
        );
        const BASE: [u32; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        const EXTRA: [u32; 29] = [
            0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
        ];
        const DIST: [u32; 30] = [
            1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025,
            1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
        ];
        let mut input = In {
            data: stream,
            at: 2,
            bit: 0,
        };
        let mut out = Vec::new();
        loop {
            let last = input.bits(1);
            match input.bits(2) {
                0 => {
                    if input.bit != 0 {
                        input.bit = 0;
                        input.at += 1;
                    }
                    let length =
                        u16::from_le_bytes([stream[input.at], stream[input.at + 1]]) as usize;
                    input.at += 4;
                    out.extend_from_slice(&stream[input.at..input.at + length]);
                    input.at += length;
                }
                1 => loop {
                    match input.symbol() {
                        256 => break,
                        literal @ 0..=255 => out.push(literal as u8),
                        length => {
                            let index = (length - 257) as usize;
                            let length = BASE[index] + input.bits(EXTRA[index]);
                            let code = input.code(5) as usize;
                            let distance =
                                DIST[code] + input.bits((code as u32 / 2).saturating_sub(1));
                            for _ in 0..length {
                                out.push(out[out.len() - distance as usize]);
                            }
                        }
                    }
                },
                other => panic!("a block of kind {other} is not read here"),
            }
            if last == 1 {
                break;
            }
        }
        if input.bit != 0 {
            input.at += 1;
        }
        assert_eq!(
            &stream[input.at..input.at + 4],
            &adler32(&out).to_be_bytes(),
            "the stream's checksum"
        );
        out
    }

    pub fn decode(file: &[u8]) -> Picture {
        assert_eq!(
            &file[..8],
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
        );
        let (mut at, mut header, mut palette, mut data) = (8, Vec::new(), Vec::new(), Vec::new());
        loop {
            let length = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            let kind = &file[at + 4..at + 8];
            let body = &file[at + 8..at + 8 + length];
            let crc =
                u32::from_be_bytes(file[at + 8 + length..at + 12 + length].try_into().unwrap());
            assert_eq!(
                crc,
                crc32(&[kind, body]),
                "the checksum of {:?}",
                std::str::from_utf8(kind)
            );
            at += 12 + length;
            match kind {
                b"IHDR" => header = body.to_vec(),
                b"PLTE" => palette = body.chunks(3).map(|c| [c[0], c[1], c[2]]).collect(),
                b"IDAT" => data.extend_from_slice(body),
                b"IEND" => break,
                _ => {}
            }
        }
        assert_eq!(at, file.len(), "nothing follows the end");
        let width = u32::from_be_bytes(header[0..4].try_into().unwrap());
        let height = u32::from_be_bytes(header[4..8].try_into().unwrap());
        assert_eq!(
            &header[8..],
            &[8, 3, 0, 0, 0],
            "8-bit palette, not interlaced"
        );
        let raw = inflate(&data);
        let (w, h) = (width as usize, height as usize);
        assert_eq!(raw.len(), (w + 1) * h);
        let mut pixels = vec![0u8; w * h];
        for y in 0..h {
            let line = &raw[y * (w + 1)..(y + 1) * (w + 1)];
            for x in 0..w {
                let (left, up) = (
                    if x > 0 { pixels[y * w + x - 1] } else { 0 },
                    if y > 0 { pixels[(y - 1) * w + x] } else { 0 },
                );
                pixels[y * w + x] = match line[0] {
                    0 => line[1 + x],
                    1 => line[1 + x].wrapping_add(left),
                    2 => line[1 + x].wrapping_add(up),
                    filter => panic!("the filter {filter} is not read here"),
                };
            }
        }
        assert!(
            pixels.iter().all(|index| (*index as usize) < palette.len()),
            "every pixel is a colour of the palette"
        );
        Picture {
            width,
            height,
            palette,
            pixels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksums_are_the_standard_ones() {
        assert_eq!(crc32(&[b"123456789"]), 0xcbf4_3926);
        assert_eq!(crc32(&[b"1234", b"56789"]), 0xcbf4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn what_is_written_is_read_back() {
        // Runs of every length around the limits of a run, and bytes of both code lengths.
        let mut data = Vec::new();
        for length in [
            1usize, 2, 3, 4, 5, 257, 258, 259, 260, 261, 262, 516, 517, 518, 1000,
        ] {
            data.extend(std::iter::repeat((length % 251) as u8).take(length));
            data.push(200);
            data.push(7);
        }
        data.extend(0..=255u8);
        assert_eq!(read::inflate(&deflate(&data)), data);
        assert_eq!(read::inflate(&deflate(&[])), Vec::<u8>::new());

        let palette = [[0, 0, 0], [255, 0, 0], [0, 255, 0]];
        let pixels: Vec<u8> = (0..12 * 5).map(|i| ((i / 7) % 3) as u8).collect();
        let picture = read::decode(&encode(12, 5, &palette, &pixels));
        assert_eq!((picture.width, picture.height), (12, 5));
        assert_eq!(picture.pixels, pixels);
        assert_eq!(picture.at(7, 0), [255, 0, 0]);
    }
}
