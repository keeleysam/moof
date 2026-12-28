//! When two nodes are the same, and their hash (spec/foundation/wire.md, "Equality and hashes of nodes"). What goes through each kind of node is in types.rs.

use crate::foundation::value::Value;

/// same says whether two constants are the same: of one type, and reals of the same bits, but for a NaN's. Two sets are if each has the items of the other.
pub(crate) fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Real(a), Value::Real(b)) => bits(*a) == bits(*b),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Dictionary(a), Value::Dictionary(b)) => a.len() == b.len() && a.iter().zip(b).all(|((k, a), (l, b))| k == l && same(a, b)),
        _ => a == b,
    }
}

/// bits is the bits of a real. Every NaN has the same.
pub(crate) fn bits(real: f64) -> u64 {
    if real.is_nan() {
        0x7ff8_0000_0000_0000
    } else {
        real.to_bits()
    }
}

/// Fnv is a 64-bit FNV-1a hash as far as it has got.
pub(super) struct Fnv(u64);

impl Fnv {
    pub(super) fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    pub(super) fn done(self) -> u64 {
        self.0
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
        }
    }

    pub(super) fn kind(&mut self, number: u8) {
        self.bytes(&[number]);
    }

    pub(super) fn number(&mut self, number: u64) {
        self.bytes(&number.to_le_bytes());
    }

    // node is another node, by its hash, or 0 where there is none.
    pub(super) fn node(&mut self, hash: u64) {
        self.number(hash);
    }

    pub(super) fn nodes(&mut self, hashes: impl ExactSizeIterator<Item = u64>) {
        self.number(hashes.len() as u64);
        hashes.for_each(|h| self.node(h));
    }

    pub(super) fn flag(&mut self, flag: bool) {
        self.bytes(&[flag.into()]);
    }

    pub(super) fn text(&mut self, text: &str) {
        self.data(text.as_bytes());
    }

    fn data(&mut self, data: &[u8]) {
        self.number(data.len() as u64);
        self.bytes(data);
    }

    pub(super) fn value(&mut self, value: &Value) {
        let tag = |h: &mut Fnv, tag: u8| h.bytes(&[tag]);
        match value {
            Value::Null => tag(self, 0),
            Value::Bool(b) => {
                tag(self, 1);
                self.flag(*b);
            }
            Value::Int(i) => {
                tag(self, 2);
                self.number(*i as u64);
            }
            Value::Real(f) => {
                tag(self, 3);
                self.number(bits(*f));
            }
            Value::String(s) => {
                tag(self, 4);
                self.text(s);
            }
            Value::Date(d) => {
                tag(self, 5);
                self.text(&crate::foundation::gofmt::rfc3339(*d, true));
            }
            Value::Data(b) => {
                tag(self, 6);
                self.data(b);
            }
            Value::Symbol(_) | Value::Decimal(_) | Value::Char(_) => unreachable!("no expression has one as its constant"),
            Value::Array(items) => {
                tag(self, 7);
                self.number(items.len() as u64);
                items.iter().for_each(|v| self.value(v));
            }
            Value::Set(s) => {
                tag(self, 10);
                self.number(s.all().len() as u64);
                // the sum of the hashes of the items, each on its own, is the same in any order
                let hash = |v| {
                    let mut item = Fnv::new();
                    item.value(v);
                    item.done()
                };
                self.number(s.all().iter().map(hash).fold(0, u64::wrapping_add));
            }
            // in the order of their UTF-8, which is the map's
            Value::Dictionary(items) => {
                tag(self, 8);
                self.number(items.len() as u64);
                for (key, v) in items {
                    self.text(key);
                    self.value(v);
                }
            }
            // no constant of a predicate is one
            Value::Opaque(o) => {
                tag(self, 9);
                self.number(o.id as u64);
            }
        }
    }
}
