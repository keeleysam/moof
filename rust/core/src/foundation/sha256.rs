/*!
SHA-256 for WebAssembly, where it has no instruction of its own. The sha2 crate has all 64 rounds written out, which takes a lot of space in the module, or one round in a loop, which takes several times as long. This has 16 to a pass, all in local variables. Everywhere else the crate is used, and the test compares the two.
*/

const START: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];

#[rustfmt::skip]
const K: [[u32; 16]; 4] = [
    [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    ],
    [
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    ],
    [
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    ],
    [
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ],
];

/// digest is the SHA-256 of data.
pub(crate) fn digest(data: &[u8]) -> [u8; 32] {
    let mut state = START;
    let (blocks, rest) = data.as_chunks();
    for block in blocks {
        compress(&mut state, block);
    }
    // what is left, a 1 bit, zeros, and the number of bits in the last 8 bytes
    let mut last = [0; 128];
    last[..rest.len()].copy_from_slice(rest);
    last[rest.len()] = 0x80;
    let end = if rest.len() < 56 { 64 } else { 128 };
    last[end - 8..end].copy_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in last[..end].as_chunks().0 {
        compress(&mut state, block);
    }
    let mut out = [0; 32];
    for (bytes, word) in out.chunks_exact_mut(4).zip(state) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    macro_rules! read {
        ($($i:literal)*) => { [$(u32::from_be_bytes([block[4 * $i], block[4 * $i + 1], block[4 * $i + 2], block[4 * $i + 3]])),*] };
    }
    let mut w: [u32; 16] = read!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (pass, k) in K.iter().enumerate() {
        // the next 16 words of the message, each from four of the 16 before it
        macro_rules! extend {
            ($($i:literal)*) => { $(
                let (x, y) = (w[($i + 1) % 16], w[($i + 14) % 16]);
                let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ x >> 3;
                let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ y >> 10;
                w[$i] = w[$i].wrapping_add(s0).wrapping_add(w[($i + 9) % 16]).wrapping_add(s1);
            )* };
        }
        if pass > 0 {
            extend!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
        }
        macro_rules! round {
            ($i:expr, $a:ident $b:ident $c:ident $d:ident $e:ident $f:ident $g:ident $h:ident) => {
                let s1 = $e.rotate_right(6) ^ $e.rotate_right(11) ^ $e.rotate_right(25);
                let t = $h.wrapping_add(s1).wrapping_add($g ^ $e & ($f ^ $g)).wrapping_add(k[$i]).wrapping_add(w[$i]);
                let s0 = $a.rotate_right(2) ^ $a.rotate_right(13) ^ $a.rotate_right(22);
                $d = $d.wrapping_add(t);
                $h = t.wrapping_add(s0).wrapping_add($a & $b | $c & ($a | $b));
            };
        }
        // instead of moving all eight along after a round, the next one has them one place on
        macro_rules! eight_rounds {
            ($from:literal) => {
                round!($from, a b c d e f g h);
                round!($from + 1, h a b c d e f g);
                round!($from + 2, g h a b c d e f);
                round!($from + 3, f g h a b c d e);
                round!($from + 4, e f g h a b c d);
                round!($from + 5, d e f g h a b c);
                round!($from + 6, c d e f g h a b);
                round!($from + 7, b c d e f g h a);
            };
        }
        eight_rounds!(0);
        eight_rounds!(8);
    }
    for (word, by) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *word = word.wrapping_add(by);
    }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    // Every length up to three blocks, which has each kind of end.
    #[test]
    fn it_is_what_the_crate_gives() {
        let data: Vec<u8> = (0..192_u32).map(|i| (i * 7 + 3) as u8).collect();
        for n in 0..=data.len() {
            let expected: [u8; 32] = Sha256::digest(&data[..n]).into();
            assert_eq!(super::digest(&data[..n]), expected, "{n} bytes");
        }
    }
}
