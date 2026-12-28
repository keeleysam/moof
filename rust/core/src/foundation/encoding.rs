/*!
The encoding of a compiled predicate (spec/foundation/wire.md, "Compiled predicates"): JSON with the tree as a flat array of nodes, for a caller to keep and send back. What makes two predicates equal is said in terms of it, so that is here too.

The text a caller sends back can be anything, so decoding refuses whatever this library couldn't have made. It never recurses on what it hasn't measured: how deep the JSON nests is counted before it is parsed, and how high a node is before the node is built, by the parser's own count.
*/

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as J;
use std::collections::BTreeMap;
use std::fmt::{self, Display};
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::sync::Arc;

use crate::foundation::behavior::{BOOLEANS_APART, NUMBERS_EXACT, STRING_ESCAPES, WRITTEN_NIL};
use crate::foundation::cache::Id;
use crate::foundation::compiled::{has_nulls, unconfirmed, NSPredicate, PredicateSource, RULES_VERSION, UNCONFIRMED};
use crate::foundation::error::{PredicateCompileError, Warning};
use crate::foundation::eval::{before_evaluating, chain, ignored_predicates, may_read_otherwise, Variables, BARE_WORD};
use crate::foundation::gofmt::format_real;
use crate::foundation::lexer::{is_ident, is_position_word, is_reserved, is_value_word, POSITION_WORDS};
use crate::foundation::messages::render;
use crate::foundation::parser::{
    check_call, comp_op, hold_lists, is_self, later_key_read, Comparison, Expr, IndexKey, Pred, PredicateArgument, Span, Subquery, Ternary, ARITHMETIC, ASSIGN, MAX_PREDICATE_NESTING, UTI_EQUALS,
};
use crate::foundation::release::{may_be_release, releases, resolve_release, Release, ReleaseRequest};
use crate::foundation::set::Apart;
use crate::foundation::value::{cut, members, num, object, tagged, Value};
use crate::foundation::view::{check_constructors, drop_options, SUBSCRIPT};

/// ENCODING_VERSION is the version of the layout.
const ENCODING_VERSION: u32 = 1;

/// MAX_BYTES is how long an encoding may be.
pub(crate) const MAX_BYTES: usize = 16 << 20;

/// MAX_LEVELS is how many JSON levels an encoding may nest. The nodes take a few and don't nest, so this is for constants: one that fits the 128 levels of a request fits here.
pub(crate) const MAX_LEVELS: usize = 160;

// The levels of MAX_PREDICATE_NESTING (parser.rs) that a minus sign, an item of a list, a call's argument and a SUBQUERY take, and the predicate of a TERNARY what a SUBQUERY does. A NOT, a key, a subscript and an operator take one.
pub(crate) const MINUS_LEVELS: usize = 2;
pub(crate) const ITEM_LEVELS: usize = 2;
pub(crate) const ARGUMENT_LEVELS: usize = 3;
pub(crate) const SUBQUERY_LEVELS: usize = 4;
pub(crate) const ASSIGN_LEVELS: usize = 2;

/// NOWHERE is the span of a decoded node: the encoding doesn't say where in the format a node is.
const NOWHERE: Span = Span { start: 0, end: 0 };

// With apart, a field that can be null is one that can't be left out.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Encoded {
    version: u64,
    rules: u64,
    release: String,
    #[serde(deserialize_with = "apart")]
    requested: Option<String>,
    #[serde(deserialize_with = "apart")]
    source: Option<Object<EncodedSource>>,
    #[serde(deserialize_with = "apart")]
    nodes: Vec<Node>,
    root: u32,
    /// Derived, which written adds and nothing reads: a text can claim anything
    #[allow(dead_code)]
    #[serde(default, skip_serializing, deserialize_with = "unread")]
    derived: (),
}

// apart reads a field in a function of its own, or the reader of an Encoded has all of its fields' in it.
#[inline(never)]
fn apart<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    T::deserialize(d)
}

#[derive(Serialize)]
struct Derived {
    canonical: EncodedCanonical,
    key: String,
    tree_key: String,
    apple_key: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    apple_numbers: Vec<Option<String>>,
    /// the content_id
    id: String,
    /// the class of its view: comparison, compound, or constant for a plain NSPredicate
    kind: &'static str,
}

/// Written is a predicate as text.
pub(crate) struct Written {
    /// the encoding
    pub(crate) text: String,
    /// its derived member alone, as it is written in it
    pub(crate) derived: String,
    pub(crate) id: Id,
    /// how long the encoding is without its derived member
    pub(crate) length: usize,
}

// EncodedCanonical is the predicate's canonical format (canonical.rs).
#[derive(Serialize)]
struct EncodedCanonical {
    format: String,
    arguments: Vec<EncodedArgument>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<EncodedWarning>,
}

#[derive(Serialize)]
struct EncodedWarning {
    code: &'static str,
    message: String,
}

fn unread<'de, D: Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    de::IgnoredAny::deserialize(d).map(drop)
}

/// Strict is what of the encoding is identity: all of it but `requested` and `derived`.
#[derive(Serialize)]
struct Strict<'a> {
    version: u32,
    rules: u32,
    release: &'a str,
    source: Option<&'a Object<EncodedSource>>,
    nodes: &'a [Node],
    root: u32,
}

/// Rooted is the part of the encoding that says what a predicate does.
#[derive(Serialize)]
struct Rooted<'a> {
    nodes: &'a [Node],
    root: u32,
}

impl<'a> Rooted<'a> {
    fn new(nodes: &'a [Node]) -> Rooted<'a> {
        Rooted { nodes, root: nodes.len() as u32 - 1 }
    }
}

/// Versions is what every version of the layout has.
#[derive(Deserialize)]
struct Versions {
    version: u64,
    #[serde(default = "rules_version")]
    rules: u64,
}

fn rules_version() -> u64 {
    RULES_VERSION.into()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EncodedSource {
    format: String,
    arguments: Vec<EncodedArgument>,
    #[serde(deserialize_with = "variables")]
    variables: Option<BTreeMap<String, Wire>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum EncodedArgument {
    KeyPath(String),
    Value(Wire),
}

/// Wire is a value as spec/foundation/wire.md encodes it.
struct Wire(Value);

impl Serialize for Wire {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.to_wire().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Wire {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Wire, D::Error> {
        Value::from_wire(&Unique::deserialize(d)?.0).map(Wire).map_err(de::Error::custom)
    }
}

// variables reads names and their values. A derived map would take a name twice.
fn variables<'de, D: Deserializer<'de>>(d: D) -> Result<Option<BTreeMap<String, Wire>>, D::Error> {
    match Unique::deserialize(d)?.0 {
        J::Null => Ok(None),
        J::Object(m) => m
            .iter()
            .map(|(k, v)| Ok((k.clone(), Wire(Value::from_wire(v).map_err(de::Error::custom)?))))
            .collect::<Result<_, _>>()
            .map(Some),
        _ => Err(de::Error::custom("the variables are neither an object nor null")),
    }
}

/// Unique is a JSON value without a key twice in an object, where serde_json's own keeps the last.
pub(crate) struct Unique(pub(crate) J);

impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Unique, D::Error> {
        d.deserialize_any(UniqueVisitor)
    }
}

struct UniqueVisitor;

impl<'de> de::Visitor<'de> for UniqueVisitor {
    type Value = Unique;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Unique, E> {
        Ok(Unique(J::Null))
    }

    fn visit_bool<E>(self, v: bool) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }

    fn visit_f64<E>(self, v: f64) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }

    fn visit_str<E>(self, v: &str) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Unique, A::Error> {
        let mut a = Vec::new();
        while let Some(v) = seq.next_element::<Unique>()? {
            a.push(v.0);
        }
        Ok(Unique(J::Array(a)))
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Unique, A::Error> {
        let mut o = serde_json::Map::new();
        while let Some((k, v)) = map.next_entry::<String, Unique>()? {
            if o.contains_key(&k) {
                return Err(de::Error::custom(format_args!("the key {:?} is written twice", cut(&k, 40))));
            }
            o.insert(k, v.0);
        }
        Ok(Unique(J::Object(o)))
    }
}

/// Object is a struct read from an object alone: a derived struct also reads an array of its fields in order, which would be a second layout.
#[derive(Serialize)]
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    // one for each type, or the reader of a Node has them all in it
    #[inline(never)]
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Object<T>, D::Error> {
        d.deserialize_map(ObjectVisitor(PhantomData))
    }
}

struct ObjectVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> de::Visitor<'de> for ObjectVisitor<T> {
    type Value = Object<T>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<Object<T>, A::Error> {
        T::deserialize(de::value::MapAccessDeserializer::new(map)).map(Object)
    }
}

/// Node is a node of the tree, with its children by their index in the array. Children come right before their parent, each with its own before it (post-order), so the root is last.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Node {
    Compound(Object<CompoundNode>),
    Comparison(Object<ComparisonNode>),
    /// TRUEPREDICATE or FALSEPREDICATE
    Truth(bool),
    Literal(Wire),
    Variable(String),
    /// the key a key path starts with
    Path(String),
    Key(Object<KeyNode>),
    Read(Object<ReadNode>),
    Index(Object<IndexNode>),
    Array(Vec<u32>),
    Subquery(Object<SubqueryNode>),
    /// the predicate, and the expressions for true and for false
    Ternary(Vec<u32>),
    Arithmetic(Object<ArithmeticNode>),
    Negation(u32),
    Call(Object<CallNode>),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CompoundNode {
    op: String,
    subs: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ComparisonNode {
    qualifier: String,
    left: u32,
    op: String,
    modifier: String,
    right: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyNode {
    base: u32,
    key: String,
    quoted: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadNode {
    base: u32,
    path: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndexNode {
    base: u32,
    key: Subscript,
    keys: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SubqueryNode {
    collection: u32,
    variable: String,
    predicate: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ArithmeticNode {
    left: u32,
    op: String,
    right: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CallNode {
    name: String,
    arguments: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Subscript {
    /// one of POSITION_WORDS is the position, and not the key of a dictionary
    String(String),
    /// one of POSITION_WORDS that is a key, as in x['SIZE']
    Quoted(String),
    Integer(i64),
    Path(String),
    /// any other one
    Expression(u32),
}

impl NSPredicate {
    /// encode writes the predicate as text that decode reads back, and that this library's bindings hold (spec/foundation/wire.md). The same predicate always gives the same text. decode refuses a text longer than 16 MiB, or with a constant nested more than 155 levels deep.
    pub fn encode(&self) -> String {
        self.written().text
    }

    // encoded is the encoding without its derived member.
    fn encoded(&self) -> Encoded {
        let nodes = flatten(&self.tree);
        Encoded {
            version: ENCODING_VERSION.into(),
            rules: self.rules_version.into(),
            release: self.release.name(),
            requested: self.requested.clone(),
            source: self.encoded_source(),
            root: Rooted::new(&nodes).root,
            nodes,
            derived: (),
        }
    }

    /// content_id is what the predicate is remembered by (cache.rs), and the length of the text it is the SHA-256 of: the encoding without `derived`. That text has all that a predicate read from it depends on.
    pub(crate) fn content_id(&self) -> (Id, usize) {
        let text = json(&self.encoded());
        (sha(&text), text.len())
    }

    fn written(&self) -> Written {
        let encoded = self.encoded();
        let mut text = json(&encoded);
        let (id, length) = (sha(&text), text.len());
        let canonical = self.canonical_format();
        let view = self.view();
        let (equality, apple_numbers) = self.equality(&view);
        let derived = Derived {
            canonical: EncodedCanonical {
                arguments: encoded_arguments(&canonical.arguments),
                format: canonical.format,
                warnings: canonical.warnings.into_iter().map(|w| EncodedWarning { code: w.code, message: w.message }).collect(),
            },
            key: sha_hex(&self.strict(&encoded.release, encoded.source.as_ref(), &encoded.nodes)),
            tree_key: sha_hex(&json(&Rooted::new(&encoded.nodes))),
            apple_key: sha_hex(&equality),
            apple_numbers,
            id: hex(&id),
            kind: view.kind(),
        };
        let derived = json(&derived);
        // it is the last member
        text.pop();
        text += &format!(r#","derived":{derived}}}"#);
        Written { text, derived, id, length }
    }

    fn encoded_source(&self) -> Option<Object<EncodedSource>> {
        self.source.as_ref().map(|s| Object(encoded_source(s)))
    }

    // strict is the strict encoding, of parts of this predicate.
    fn strict(&self, release: &str, source: Option<&Object<EncodedSource>>, nodes: &[Node]) -> String {
        let Rooted { nodes, root } = Rooted::new(nodes);
        json(&Strict {
            version: ENCODING_VERSION,
            rules: self.rules_version,
            release,
            source,
            nodes,
            root,
        })
    }

    // identity is the text that two predicates have the same of exactly when they are equal.
    fn identity(&self) -> String {
        self.strict(&self.release.name(), self.encoded_source().as_ref(), &flatten(&self.tree))
    }

    /// strict_key is the SHA-256, in hex, of what == compares: the encoding without `requested` and `derived`. So the release, the source and every constant's type and bits count, but for a NaN's bits.
    pub fn strict_key(&self) -> String {
        sha_hex(&self.identity())
    }

    /// strict_hash is the first 8 bytes of the strict_key, big-endian: the same in every process and every binding.
    pub fn strict_hash(&self) -> u64 {
        sha(&self.identity()).iter().take(8).fold(0, |h, b| h << 8 | u64::from(*b))
    }

    /// tree_key is the SHA-256, in hex, of the tree alone.
    pub fn tree_key(&self) -> String {
        sha_hex(&json(&Rooted::new(&flatten(&self.tree))))
    }

    /// same_tree says whether two predicates have the same tree, whatever their releases and sources.
    pub fn same_tree(&self, other: &Self) -> bool {
        self.tree_key() == other.tree_key()
    }

    /// apple_key is the SHA-256, in hex, of the predicate's view as text (spec/foundation/wire.md), with each number among its constants written by its value alone and without the collections of its SUBQUERYs. Equal predicates have the same one, and those that have the same one are equal unless they have different numbers past 2^53 in one place (is_equal).
    pub fn apple_key(&self) -> String {
        sha_hex(&self.equality(&self.view()).0)
    }

    /// is_equal is NSPredicate's isEqual, which is looser than ==: 1, 1.0 and YES are one constant, a NaN equals a NaN, formats its parser makes one tree of are equal, and releases and sources count only for the shape they give it.
    pub fn is_equal(&self, other: &Self) -> bool {
        let ((a, numbers), (b, others)) = (self.equality(&self.view()), other.equality(&other.view()));
        a == b && numbers.iter().zip(&others).all(|(a, b)| a.is_none() || b.is_none() || a == b)
    }

    // check_length fails with compiled-too-large where the encoding is longer than decode reads.
    pub(crate) fn check_length(&self) -> Result<(), PredicateCompileError> {
        self.written_within_limit().map(drop)
    }

    // written_within_limit is written, or check_length's failure, so that a caller who wants the text encodes once.
    pub(crate) fn written_within_limit(&self) -> Result<Written, PredicateCompileError> {
        let written = self.written();
        let length = written.text.len();
        if length > MAX_BYTES {
            return Err(PredicateCompileError {
                // those of creation: one about what is left in the result doesn't apply where there is none
                warnings: self.warnings.iter().filter(|w| w.code != UNCONFIRMED).cloned().collect(),
                ..too_large(length.to_string())
            });
        }
        Ok(written)
    }

    /// as_read is the predicate with the warnings that reading its encoding gives: where there is no source, nothing in it says that a substitution wrote a null.
    pub(crate) fn as_read(mut self: Arc<Self>) -> Arc<Self> {
        // one that is shared is remembered already, and so is as read
        if let Some(p) = Arc::get_mut(&mut self).filter(|p| p.source.is_none()) {
            p.warnings.retain(|w| w.code != UNCONFIRMED);
        }
        self
    }

    /// decode reads what encode wrote. The text may come from anywhere: it fails for one this library can't have made, for one a newer version made, and for one whose tree isn't what its source compiles to.
    pub fn decode(text: &str) -> Result<NSPredicate, PredicateCompileError> {
        let p = NSPredicate::decode_structure(text)?;
        p.check_source()?;
        Ok(p)
    }

    // check_source fails where the source, if there is one, doesn't give the tree for the release, or records a variable it has no use for.
    pub(crate) fn check_source(&self) -> Result<(), PredicateCompileError> {
        self.source.as_ref().map_or(Ok(()), |s| self.compiled_from(s).map(drop))
    }

    // compiled_from is what the predicate's source compiles to, which has to be the same tree.
    fn compiled_from(&self, source: &PredicateSource) -> Result<NSPredicate, PredicateCompileError> {
        let again = NSPredicate::recompile(source, &ReleaseRequest::Named(self.release.name()))?;
        // substituting records only the variables that are there
        let recorded = |s: &PredicateSource| s.variables.as_ref().map(BTreeMap::len);
        if again.source.as_ref().and_then(recorded) != recorded(source) || json(&flatten(&again.tree)) != json(&flatten(&self.tree)) {
            return Err(refused("compiled-source-mismatch", &[]));
        }
        Ok(again)
    }

    /// decode_structure is decode without comparing the tree to its source, which takes parsing it again. The tree is then only one the parser could have made for the release, so it is safe to evaluate, but a forged text can have another source.
    pub(crate) fn decode_structure(text: &str) -> Result<NSPredicate, PredicateCompileError> {
        NSPredicate::decode_nested(text, levels(text))
    }

    // decode_nested is decode_structure of a text that is known to nest that many levels.
    pub(crate) fn decode_nested(text: &str, levels: usize) -> Result<NSPredicate, PredicateCompileError> {
        let e = read(text, levels)?;
        let release = *releases()
            .iter()
            .find(|r| e.release.strip_prefix(r.macos).and_then(|s| s.strip_prefix('-')) == Some(r.build))
            .ok_or_else(|| unknown_release(&e.release))?;
        if e.nodes.len().checked_sub(1) != Some(e.root as usize) {
            return Err(invalid(format_args!("the root is node {} of {}, and must be the last", e.root, e.nodes.len())));
        }
        let mut warnings = match &e.requested {
            None => Vec::new(),
            Some(s) => match resolve_release(&ReleaseRequest::Named(s.clone())) {
                Ok((r, warnings)) if r == release => warnings,
                // since it was made, a release nearer to the one requested was recorded
                Ok(_) => Vec::new(),
                Err(e) => return Err(invalid(e.message)),
            },
        };
        let mut tree = build(e.nodes, release, e.source.is_none())?;
        if e.source.is_none() {
            drop_options(&mut tree, release);
        }
        if e.source.is_none() {
            ignored_predicates(&tree, &mut warnings);
        }
        refuse(&tree, release, &mut warnings)?;
        if e.source.is_none() {
            check_constructors(&tree, release)?;
        }
        hold_lists(&mut tree);
        let source = e.source.map(|Object(s)| source_of(s));
        // only the format shows which literals the release reads otherwise, so the warnings about them take compiling it again
        if let Some(s) = source.as_ref().filter(|s| may_read_otherwise(&s.format, release)) {
            let again = NSPredicate::predicate_with_format(&s.format, &s.arguments, &ReleaseRequest::Named(release.name()))?;
            warnings.extend(again.warnings.into_iter().filter(|w| w.code != BARE_WORD));
        }
        if WRITTEN_NIL.on(release.version()) && has_nulls(source.as_ref()) {
            warnings.push(unconfirmed());
        }
        let mut p = NSPredicate {
            tree,
            release,
            requested: e.requested,
            source,
            // no higher than RULES_VERSION, as read checks
            rules_version: e.rules as u32,
            warnings,
            nulls: Vec::new(),
        };
        // only the format shows which nulls were passed in
        if let Some(s) = p.source.as_ref().filter(|s| s.arguments.contains(&PredicateArgument::Value(Value::Null))) {
            if let Ok(again) = p.compiled_from(s) {
                (p.tree, p.nulls) = (again.tree, again.nulls);
            }
        }
        Ok(p)
    }

    /// validate checks that the tree is one the parser could have made for the release, as decoding does.
    pub(crate) fn validate(&self) -> Result<(), PredicateCompileError> {
        let warned = |e: PredicateCompileError| PredicateCompileError { warnings: self.warnings.clone(), ..e };
        let built = self.source.is_none();
        let tree = build(flatten(&self.tree), self.release, built).map_err(warned)?;
        if built {
            check_constructors(&tree, self.release).map_err(warned)?;
        }
        refuse(&tree, self.release, &mut self.warnings.clone())
    }
}

// Equality is that of the strict encoding. Reals compare by their bits, but for NaNs, which are all written alike.
impl PartialEq for NSPredicate {
    fn eq(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }
}

impl Eq for NSPredicate {}

impl Hash for NSPredicate {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.strict_hash().hash(state);
    }
}

#[cfg(target_arch = "wasm32")]
fn sha(text: &str) -> Id {
    crate::foundation::sha256::digest(text.as_bytes())
}

#[cfg(not(target_arch = "wasm32"))]
fn sha(text: &str) -> Id {
    use sha2::Digest;
    sha2::Sha256::digest(text).into()
}

/// hex is a SHA-256 as the wire format writes it.
pub(crate) fn hex(sha: &Id) -> String {
    // making a predicate writes four of these, so not with a formatter
    let digit = |d: u8| char::from(b"0123456789abcdef"[usize::from(d)]);
    let mut text = String::with_capacity(2 * sha.len());
    for b in sha {
        text.push(digit(b >> 4));
        text.push(digit(b & 15));
    }
    text
}

fn sha_hex(text: &str) -> String {
    hex(&sha(text))
}

/// by_value is a number with one form for those of one mathematical value: whole ones an i64 holds, booleans among them, as integers, and the others as reals. -0.0 is 0, or stays what it is where they are apart.
pub(crate) fn by_value(v: &Value, zeros_apart: bool) -> Value {
    // 2^63, the first whole real past i64
    const PAST: f64 = -(i64::MIN as f64);
    match v {
        Value::Bool(b) => Value::Int((*b).into()),
        Value::Real(f) if zeros_apart && *f == 0.0 && f.is_sign_negative() => v.clone(),
        Value::Real(f) if f.fract() == 0.0 && (-PAST..PAST).contains(f) => Value::Int(*f as i64),
        Value::Decimal(_) | Value::Char(_) => by_value(&v.clone().plain(Apart::NEWEST), zeros_apart),
        other => other.clone(),
    }
}

/**
Compared writes constants as isEqual: compares them on a release, so that two are equal only if they are written alike.

A few numbers are equal to two others that aren't equal to each other, and no text can say that. NSNumber compares an integer with a real as reals, so the real 2^53 is equal to 2^53 and to 2^53 + 1. So all of those are written alike, and `between` has for each of them, in the order written, what it is, or None for the one that is equal to all of the others.
*/
pub(crate) struct Compared {
    booleans_apart: bool,
    exact: bool,
    sets: Apart,
    pub(crate) between: Vec<Option<String>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Alone,
    List,
    Set,
}

impl Compared {
    pub(crate) fn on(release: Release) -> Compared {
        let version = release.version();
        Compared {
            booleans_apart: BOOLEANS_APART.on(version),
            exact: NUMBERS_EXACT.on(version),
            sets: Apart::of(version),
            between: Vec::new(),
        }
    }

    pub(crate) fn constant(&mut self, v: &Value) -> J {
        self.write(v, Place::Alone)
    }

    fn write(&mut self, v: &Value, place: Place) -> J {
        let deeper = if place == Place::Set { place } else { Place::List };
        match v {
            Value::Array(items) => J::Array(items.iter().map(|v| self.write(v, deeper)).collect()),
            Value::Dictionary(items) => tagged("dictionary", object(items.iter().map(|(k, v)| (k.clone(), self.write(v, deeper))))),
            Value::Set(s) => tagged("set", J::Array(s.sorted(self.sets).iter().map(|v| self.write(v, Place::Set)).collect())),
            _ => match num(v) {
                Some((f, _)) => self.number(v, f, place),
                None => v.to_wire(),
            },
        }
    }

    fn number(&mut self, v: &Value, f: f64, place: Place) -> J {
        let (booleans_apart, exact) = match place {
            Place::Alone => (false, false),
            Place::List => (self.booleans_apart, self.exact),
            Place::Set => (self.sets.integers, self.sets.exact),
        };
        if booleans_apart && matches!(v, Value::Bool(_)) {
            return v.to_wire();
        }
        // from 2^53 to 2^63, which is what the largest integers round to
        if !exact && (9_007_199_254_740_992.0..=9_223_372_036_854_775_808.0).contains(&f.abs()) {
            self.between.push(if let Value::Int(i) = v { Some(i.to_string()) } else { None });
            return Value::Real(f).to_wire();
        }
        let booleans = self.sets.reals && !self.sets.integers;
        if place == Place::Set && (f == 0.0 && self.sets.zeros || f == 1.0 && booleans) {
            self.between.push(match v {
                Value::Bool(b) => Some(b.to_string()),
                Value::Real(f) => Some(format_real(*f)),
                _ => None,
            });
            return J::from(f as i64);
        }
        by_value(v, exact && place == Place::List).to_wire()
    }
}

fn json(v: &impl Serialize) -> String {
    serde_json::to_string(v).expect("strings, numbers and maps with string keys are JSON")
}

pub(crate) fn refused(code: &'static str, args: &[(&'static str, String)]) -> PredicateCompileError {
    PredicateCompileError {
        code,
        message: render(code, args),
        phase: "request",
        position: None,
        args: args.to_vec(),
        warnings: Vec::new(),
    }
}

fn invalid(detail: impl Display) -> PredicateCompileError {
    refused("compiled-invalid", &[("detail", cut(&detail.to_string(), 200))])
}

fn encoded_source(s: &PredicateSource) -> EncodedSource {
    // one by one, for the reason that value.rs has with members
    let variables = s.variables.as_ref().map(|all| {
        let mut encoded = BTreeMap::new();
        all.iter().for_each(|(name, value)| _ = encoded.insert(name.clone(), Wire(value.clone())));
        encoded
    });
    EncodedSource {
        format: s.format.clone(),
        arguments: encoded_arguments(&s.arguments),
        variables,
    }
}

fn encoded_arguments(arguments: &[PredicateArgument]) -> Vec<EncodedArgument> {
    arguments
        .iter()
        .map(|a| match a {
            PredicateArgument::KeyPath(k) => EncodedArgument::KeyPath(k.clone()),
            PredicateArgument::Value(v) => EncodedArgument::Value(Wire(v.clone())),
        })
        .collect()
}

// LITERAL_NODE is what a literal's node takes besides its value.
const LITERAL_NODE: usize = r#"{"literal":}"#.len();

/*
check_bound fails with compiled-too-large where the values that a substitution writes into a tree, each used the number of times uses says, would alone make an encoding longer than decode reads. That is found before anything is built, since a value used in many places can be far larger than what names it.

It counts no more than the encoding will take, so it refuses nothing that fits. check_length, on the predicate built, says whether the rest does.
*/
pub(crate) fn check_bound(values: &Variables, uses: &BTreeMap<String, u64>) -> Result<(), PredicateCompileError> {
    let bound = added(uses.iter().map(|(name, times)| ((LITERAL_NODE + json(&values[name].to_wire()).len()) as u64, *times)));
    if bound > MAX_BYTES as u64 {
        return Err(too_large(format!("at least {bound}")));
    }
    Ok(())
}

// added sums bytes taken a number of times each, stopping at the largest u64: a usize of 32 bits would wrap.
fn added(uses: impl IntoIterator<Item = (u64, u64)>) -> u64 {
    uses.into_iter().fold(0, |sum, (bytes, times)| sum.saturating_add(bytes.saturating_mul(times)))
}

pub(crate) fn too_large(got: String) -> PredicateCompileError {
    refused("compiled-too-large", &[("got", got), ("max", MAX_BYTES.to_string())])
}

// read parses the text, once it is known to be short and flat enough.
#[inline(never)]
fn read(text: &str, levels: usize) -> Result<Encoded, PredicateCompileError> {
    if text.len() > MAX_BYTES {
        return Err(too_large(text.len().to_string()));
    }
    if levels > MAX_LEVELS {
        return Err(invalid(format_args!("it nests more than {MAX_LEVELS} JSON levels")));
    }
    match parse::<Encoded>(text) {
        Ok(e) => check_versions(e.version, e.rules).map(|()| e),
        // another version has another layout, so its version is the error to report rather than what is different
        Err(e) => {
            if let Ok(v) = parse::<Versions>(text) {
                check_versions(v.version, v.rules)?;
            }
            Err(invalid(e))
        }
    }
}

// source_of is the source that an encoding has.
#[inline(never)]
fn source_of(s: EncodedSource) -> PredicateSource {
    PredicateSource {
        format: s.format,
        arguments: s
            .arguments
            .into_iter()
            .map(|a| match a {
                EncodedArgument::KeyPath(k) => PredicateArgument::KeyPath(k),
                EncodedArgument::Value(v) => PredicateArgument::Value(v.0),
            })
            .collect(),
        variables: s.variables.map(|m| members(m.into_iter().map(|(k, v)| (k, v.0)).collect())),
    }
}

// parse reads an object as serde_json's from_str does, without its own limit of 128 levels.
fn parse<'a, T: Deserialize<'a>>(text: &'a str) -> serde_json::Result<T> {
    let mut d = serde_json::Deserializer::from_str(text);
    d.disable_recursion_limit();
    let Object(v) = Object::<T>::deserialize(&mut d)?;
    d.end()?;
    Ok(v)
}

// unknown_release is the error for a release that has no recording here. A newer library has more recordings, so a name that a release can have is taken for one of those.
fn unknown_release(name: &str) -> PredicateCompileError {
    if may_be_release(name) {
        too_new(format_args!("it is for macOS {name}, and this library has no recording of that release"))
    } else {
        invalid(format_args!("{} isn't a recorded release", cut(name, 40)))
    }
}

fn too_new(detail: impl Display) -> PredicateCompileError {
    refused("compiled-too-new", &[("detail", detail.to_string())])
}

fn check_versions(version: u64, rules: u64) -> Result<(), PredicateCompileError> {
    for (what, got, max) in [("encoding", version, ENCODING_VERSION), ("rules", rules, RULES_VERSION)].map(|(what, got, max)| (what, got, u64::from(max))) {
        if got > max {
            return Err(too_new(format_args!("its {what} version is {got}, and this library reads up to {max}")));
        }
        if got == 0 {
            return Err(invalid(format_args!("there is no {what} version 0")));
        }
    }
    Ok(())
}

// levels is how deep arrays and objects nest in a JSON text. In a text that isn't JSON it is at least as deep as a parser gets before it notices.
fn levels(text: &str) -> usize {
    let (mut depth, mut deepest) = (0usize, 0);
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'[' | b'{' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            b'"' => {
                while let Some(b) = bytes.next() {
                    match b {
                        b'"' => break,
                        b'\\' => drop(bytes.next()),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    deepest
}

// refuse fails where the release doesn't parse what the tree says, as compiling does. Without the format it finds no literals to read otherwise: the tree has them as the release reads them.
fn refuse(tree: &Pred, release: Release, warnings: &mut Vec<Warning>) -> Result<(), PredicateCompileError> {
    match before_evaluating(tree, "", release, warnings) {
        Ok(_) => Ok(()),
        Err(e) => Err(PredicateCompileError {
            code: e.code,
            message: e.message,
            phase: "parse",
            position: None,
            args: e.args,
            warnings: std::mem::take(warnings),
        }),
    }
}

// flatten lists a tree's nodes in post-order.
fn flatten(tree: &Pred) -> Vec<Node> {
    let mut nodes = Vec::new();
    flatten_pred(tree, &mut nodes);
    nodes
}

fn push(nodes: &mut Vec<Node>, n: Node) -> u32 {
    nodes.push(n);
    nodes.len() as u32 - 1
}

fn flatten_pred(p: &Pred, nodes: &mut Vec<Node>) -> u32 {
    let n = match p {
        Pred::Compound { op, subs, .. } => Node::Compound(Object(CompoundNode {
            subs: subs.iter().map(|s| flatten_pred(s, nodes)).collect(),
            op: op.to_string(),
        })),
        Pred::Comparison(c) => Node::Comparison(Object(ComparisonNode {
            left: flatten_expr(&c.left, nodes),
            right: flatten_expr(&c.right, nodes),
            qualifier: c.qual.clone(),
            op: c.op.clone(),
            modifier: c.modifier.clone(),
        })),
        Pred::Const { val, .. } => Node::Truth(*val),
    };
    push(nodes, n)
}

fn flatten_expr(e: &Expr, nodes: &mut Vec<Node>) -> u32 {
    let n = match e {
        Expr::Lit { val, .. } => Node::Literal(Wire(val.clone())),
        Expr::Var { name, .. } => Node::Variable(name.clone()),
        Expr::Bare { name, .. } => Node::Path(name.clone()),
        Expr::Key { base, key, quoted, .. } => Node::Key(Object(KeyNode {
            base: flatten_expr(base, nodes),
            key: key.clone(),
            quoted: *quoted,
        })),
        Expr::Read { base, path, .. } => Node::Read(Object(ReadNode {
            base: flatten_expr(base, nodes),
            path: flatten_expr(path, nodes),
        })),
        Expr::Index { base, key, keys, .. } => Node::Index(Object(IndexNode {
            base: flatten_expr(base, nodes),
            key: match key {
                IndexKey::Position(word) => Subscript::String(word.to_string()),
                IndexKey::Str(s) if POSITION_WORDS.contains(&s.as_str()) => Subscript::Quoted(s.clone()),
                IndexKey::Str(s) => Subscript::String(s.clone()),
                IndexKey::Int(i) => Subscript::Integer(*i),
                IndexKey::Bare { name, .. } => Subscript::Path(name.clone()),
                IndexKey::Expr(e) => Subscript::Expression(flatten_expr(e, nodes)),
            },
            keys: *keys as u32,
        })),
        Expr::Array { elems, .. } => Node::Array(elems.iter().map(|x| flatten_expr(x, nodes)).collect()),
        Expr::Subquery(s) => Node::Subquery(Object(SubqueryNode {
            collection: flatten_expr(&s.coll, nodes),
            predicate: flatten_pred(&s.pred, nodes),
            variable: s.var.clone(),
        })),
        Expr::Ternary(t) => {
            let mut parts = vec![flatten_pred(&t.cond, nodes)];
            parts.extend(t.of.iter().map(|x| flatten_expr(x, nodes)));
            Node::Ternary(parts)
        }
        Expr::Arith { op, left, right, .. } => Node::Arithmetic(Object(ArithmeticNode {
            left: flatten_expr(left, nodes),
            right: flatten_expr(right, nodes),
            op: op.clone(),
        })),
        Expr::Neg { x, .. } => Node::Negation(flatten_expr(x, nodes)),
        Expr::Call { name, args, .. } => Node::Call(Object(CallNode {
            arguments: args.iter().map(|x| flatten_expr(x, nodes)).collect(),
            name: name.clone(),
        })),
    };
    push(nodes, n)
}

/// Part is a subtree already built, waiting for its parent.
struct Part {
    index: u32,
    /// how many levels of MAX_PREDICATE_NESTING it takes: those the parser takes for the shortest format that gives it
    height: usize,
    tree: Tree,
}

enum Tree {
    Pred(Pred),
    Expr(Expr),
}

/// Parts are the subtrees without a parent yet. In post-order a node's children are always the last of them.
struct Parts(Vec<Part>);

impl Parts {
    fn take(&mut self, index: u32) -> Result<(Tree, usize), PredicateCompileError> {
        match self.0.pop() {
            Some(p) if p.index == index => Ok((p.tree, p.height)),
            _ => Err(invalid(format_args!("node {index} isn't where a child of the node that names it must be"))),
        }
    }

    fn pred(&mut self, index: u32) -> Result<(Pred, usize), PredicateCompileError> {
        match self.take(index)? {
            (Tree::Pred(p), height) => Ok((p, height)),
            _ => Err(invalid(format_args!("node {index} is an expression where a predicate must be"))),
        }
    }

    fn expr(&mut self, index: u32) -> Result<(Expr, usize), PredicateCompileError> {
        match self.take(index)? {
            (Tree::Expr(e), height) => Ok((e, height)),
            _ => Err(invalid(format_args!("node {index} is a predicate where an expression must be"))),
        }
    }

    // exprs takes a list of expressions, and the height of the highest with cost levels for each, or 0 for none.
    fn exprs(&mut self, indexes: &[u32], cost: usize) -> Result<(Vec<Expr>, usize), PredicateCompileError> {
        let mut out = Vec::new();
        let mut height = 0;
        // the last one is on top
        for i in indexes.iter().rev() {
            let (e, h) = self.expr(*i)?;
            out.push(e);
            height = height.max(h + cost);
        }
        out.reverse();
        Ok((out, height))
    }
}

/*
build makes the tree of nodes, checking each against what the parser makes for the release before it builds it: its kind of children and their number, its words, and its height.

A tree that no format made, which is built, can have what NSCompoundPredicate can and the parser never makes: an AND or OR of fewer than two.

The height is the parser's: a node takes the levels parser.rs takes for it (MAX_PREDICATE_NESTING), and a part that has to be in parentheses takes those of the parentheses. So a tree passes exactly when some format the parser accepts gives it. Parentheses a format has beyond those aren't in its tree, and don't count here.
*/
fn build(nodes: Vec<Node>, release: Release, built: bool) -> Result<Pred, PredicateCompileError> {
    let mut parts = Parts(Vec::new());
    for (i, n) in nodes.into_iter().enumerate() {
        let (tree, height) = build_node(n, &mut parts, release, built)?;
        if height > MAX_PREDICATE_NESTING {
            return Err(PredicateCompileError {
                phase: "parse",
                ..refused("nesting-too-deep", &[("max", MAX_PREDICATE_NESTING.to_string())])
            });
        }
        parts.0.push(Part { index: i as u32, height, tree });
    }
    match (parts.0.pop(), parts.0.is_empty()) {
        (Some(Part { tree: Tree::Pred(p), .. }), true) => Ok(p),
        (_, true) => Err(invalid("the root isn't a predicate")),
        _ => Err(invalid("a node before the root has no parent")),
    }
}

// is_word refuses what can't follow a $, or stand alone in a subscript.
fn is_word(s: &str) -> Result<(), PredicateCompileError> {
    if is_ident(s) {
        Ok(())
    } else {
        Err(invalid(format_args!("{s:?} isn't a name")))
    }
}

// no_nul refuses a NUL in a quoted key: NSPredicate reads the format as a C string, and a quoted string too.
fn no_nul(s: &str) -> Result<(), PredicateCompileError> {
    if s.contains('\0') {
        Err(invalid("a quoted key has a NUL"))
    } else {
        Ok(())
    }
}

#[inline(never)]
fn build_node(n: Node, parts: &mut Parts, release: Release, built: bool) -> Result<(Tree, usize), PredicateCompileError> {
    let span = NOWHERE;
    // a dot would make it two keys
    let no_dot = |s: &str| if s.contains('.') { Err(invalid(format_args!("the key {s:?} has a dot"))) } else { Ok(()) };
    let (expr, height) = match n {
        Node::Compound(Object(n)) => return build_compound(n, parts, built).map(|(p, height)| (Tree::Pred(p), height)),
        Node::Comparison(Object(n)) => return build_comparison(n, parts).map(|(p, height)| (Tree::Pred(p), height)),
        Node::Truth(val) => return Ok((Tree::Pred(Pred::Const { span, val }), 0)),
        // any value can be a %@
        Node::Literal(v) => (Expr::Lit { span, val: v.0 }, 0),
        Node::Variable(name) => {
            is_word(&name)?;
            (Expr::Var { span, name }, 0)
        }
        Node::Path(name) => {
            no_dot(&name)?;
            // the empty key is "" and the key # is ##
            if name == "#" {
                return Err(invalid("the key # has nothing after it"));
            }
            (Expr::Bare { span, name }, 0)
        }
        Node::Key(Object(KeyNode { base, key, quoted })) => {
            if quoted {
                no_nul(&key)?;
            } else {
                no_dot(&key)?;
            }
            let (base, h) = parts.expr(base)?;
            let height = h + looser_than(ARITHMETIC.len(), &base) + 1;
            (
                Expr::Key {
                    span,
                    base: Box::new(base),
                    key,
                    quoted,
                },
                height,
            )
        }
        Node::Read(Object(n)) => build_read(n, parts)?,
        Node::Index(Object(n)) => build_index(n, parts)?,
        Node::Array(indexes) => {
            let (elems, height) = parts.exprs(&indexes, ITEM_LEVELS)?;
            (Expr::Array { span, elems, held: None }, height)
        }
        Node::Subquery(Object(SubqueryNode { collection, variable, predicate })) => {
            is_word(&variable)?;
            let (pred, p) = parts.pred(predicate)?;
            let (coll, c) = parts.expr(collection)?;
            let s = Subquery { span, coll, var: variable, pred };
            (Expr::Subquery(Box::new(s)), c.max(p) + SUBQUERY_LEVELS)
        }
        Node::Ternary(indexes) => {
            if indexes.len() != 3 {
                return Err(invalid("a ternary has a predicate and two expressions"));
            }
            let (of, height) = parts.exprs(&indexes[1..], ARGUMENT_LEVELS)?;
            let (cond, c) = parts.pred(indexes[0])?;
            (Expr::Ternary(Box::new(Ternary { span, cond, of })), height.max(c + SUBQUERY_LEVELS))
        }
        Node::Arithmetic(Object(n)) => build_arithmetic(n, parts)?,
        Node::Negation(x) => {
            let (x, h) = parts.expr(x)?;
            if let Expr::Lit {
                val: Value::Int(_) | Value::Real(_), ..
            } = x
            {
                return Err(invalid("a number is negated, which the parser does itself"));
            }
            let height = h + whole_parentheses(&x) + MINUS_LEVELS;
            (Expr::Neg { span, x: Box::new(x) }, height)
        }
        Node::Call(Object(n)) => build_call(n, parts, release)?,
    };
    Ok((Tree::Expr(expr), height))
}

// build_compound is build_node for AND, OR and NOT.
#[inline(never)]
fn build_compound(CompoundNode { op, subs }: CompoundNode, parts: &mut Parts, built: bool) -> Result<(Pred, usize), PredicateCompileError> {
    let op = match (op.as_str(), subs.len()) {
        ("AND", n) if n >= 2 || built => "AND",
        ("OR", n) if n >= 2 || built => "OR",
        ("NOT", n) if n == 1 || n > 1 && built => "NOT",
        (_, n) => return Err(invalid(format_args!("a compound {op:?} of {n} predicates"))),
    };
    let mut out = Vec::new();
    let mut height = 0;
    for i in subs.iter().rev() {
        let (p, h) = parts.pred(*i)?;
        height = height.max(h + parentheses(op, &p));
        out.push(p);
    }
    out.reverse();
    let compound = Pred::Compound { span: NOWHERE, op, subs: out };
    Ok((compound, height + usize::from(op == "NOT")))
}

// build_comparison is build_node for a comparison.
#[inline(never)]
fn build_comparison(ComparisonNode { qualifier, left, op, modifier, right }: ComparisonNode, parts: &mut Parts) -> Result<(Pred, usize), PredicateCompileError> {
    if !matches!(qualifier.as_str(), "" | "ANY" | "ALL" | "NONE") {
        return Err(invalid(format_args!("{qualifier:?} isn't a qualifier")));
    }
    if comp_op(&op) != Some(op.as_str()) {
        return Err(invalid(format_args!("{op:?} isn't a comparison operator")));
    }
    let lowercase = is_ident(&modifier) && !modifier.contains(|c: char| c.is_ascii_uppercase());
    if !modifier.is_empty() && (op == "BETWEEN" || op == UTI_EQUALS || !lowercase || is_reserved(&modifier)) {
        return Err(invalid(format_args!("{op} can't have the modifier {modifier:?}")));
    }
    let (right, r) = parts.expr(right)?;
    let (left, l) = parts.expr(left)?;
    let c = Comparison {
        span: NOWHERE,
        qual: qualifier,
        left,
        op,
        modifier,
        right,
    };
    Ok((Pred::Comparison(Box::new(c)), l.max(r)))
}

// build_arithmetic is build_node for an operator between two expressions, and for an assignment.
#[inline(never)]
fn build_arithmetic(ArithmeticNode { left, op, right }: ArithmeticNode, parts: &mut Parts) -> Result<(Expr, usize), PredicateCompileError> {
    if op == ASSIGN {
        let (right, r) = parts.expr(right)?;
        let (left, _) = parts.expr(left)?;
        if !matches!(left, Expr::Var { .. }) {
            return Err(invalid("only a variable can be assigned"));
        }
        let (left, right) = (Box::new(left), Box::new(right));
        return Ok((Expr::Arith { span: NOWHERE, op, left, right }, r + ASSIGN_LEVELS));
    }
    let Some(level) = level(&op) else {
        return Err(invalid(format_args!("{op:?} isn't an arithmetic operator")));
    };
    let (right, r) = parts.expr(right)?;
    let (left, l) = parts.expr(left)?;
    // a chain of operators that bind alike goes on from its left
    let height = (l + looser_than(level, &left)).max(r + looser_than(level + 1, &right)) + 1;
    let (left, right) = (Box::new(left), Box::new(right));
    Ok((Expr::Arith { span: NOWHERE, op, left, right }, height))
}

// build_call is build_node for a function.
#[inline(never)]
fn build_call(CallNode { name, arguments }: CallNode, parts: &mut Parts, release: Release) -> Result<(Expr, usize), PredicateCompileError> {
    let (args, height) = parts.exprs(&arguments, ARGUMENT_LEVELS)?;
    if name == SUBSCRIPT {
        return Err(invalid("a subscript is a call"));
    }
    // where \u and \U in a string are read otherwise, a selector the parser accepts can become any other in the tree, but for one with a NUL, which ends a string that is read
    let selector_changes = name == "FUNCTION" && STRING_ESCAPES.on(release.version()) && matches!(args.get(1), Some(Expr::Lit { val: Value::String(s), .. }) if !s.contains('\0'));
    let any_key = name == "ANYKEY" && args.is_empty();
    if !(selector_changes || any_key) {
        check_call(&name, &args, 0).map_err(|e| invalid(e.message))?;
    }
    Ok((Expr::Call { span: NOWHERE, name, args }, height))
}

// build_read is build_node for an expression after a dot.
#[inline(never)]
fn build_read(ReadNode { base, path }: ReadNode, parts: &mut Parts) -> Result<(Expr, usize), PredicateCompileError> {
    let (path, p) = parts.expr(path)?;
    let (base, h) = parts.expr(base)?;
    if !chain(&path).1.is_empty() {
        return Err(invalid("a path that is read ends with keys, which are keys of what it is read from"));
    }
    let height = (h + looser_than(ARITHMETIC.len(), &base)).max(p + path_parentheses(&path)) + 1;
    let (base, path) = (Box::new(base), Box::new(path));
    Ok((Expr::Read { span: NOWHERE, base, path }, height))
}

// build_index is build_node for a subscript.
#[inline(never)]
fn build_index(IndexNode { base, key, keys }: IndexNode, parts: &mut Parts) -> Result<(Expr, usize), PredicateCompileError> {
    let mut least = 0;
    let key = match key {
        Subscript::Expression(e) => {
            let (e, height) = parts.expr(e)?;
            least = height + ARGUMENT_LEVELS;
            match IndexKey::of(e) {
                key @ IndexKey::Expr(_) => key,
                _ => return Err(invalid("a subscript has a kind of its own")),
            }
        }
        Subscript::String(s) => {
            no_nul(&s)?;
            POSITION_WORDS.iter().find(|word| **word == s).map_or(IndexKey::Str(s), |word| IndexKey::Position(word))
        }
        Subscript::Quoted(s) if !POSITION_WORDS.contains(&s.as_str()) => return Err(invalid(format_args!("the subscript {s} is a string"))),
        Subscript::Quoted(s) => IndexKey::Str(s),
        Subscript::Integer(i) if i < 0 => return Err(invalid(format_args!("the subscript {i} is negative"))),
        Subscript::Integer(i) => IndexKey::Int(i),
        Subscript::Path(name) => {
            is_word(later_key_read(&name))?;
            // the key first has a # and the position is a string
            if is_position_word(&name) {
                return Err(invalid(format_args!("the subscript {name} is a string")));
            }
            IndexKey::Bare { span: NOWHERE, name }
        }
    };
    let (base, h) = parts.expr(base)?;
    let keys = keys as usize;
    if !subscript_is_of(&base, keys) {
        return Err(invalid(format_args!("a subscript of {keys} keys is on what doesn't end with them")));
    }
    let height = least.max(h + subscripted_parentheses(&base, keys) + 1);
    let index = Expr::Index {
        span: NOWHERE,
        base: Box::new(base),
        key,
        keys,
    };
    Ok((index, height))
}

// parentheses is the levels of the parentheses a predicate needs as a part of a compound: AND binds tighter than OR, and either in its own kind is a group.
pub(crate) fn parentheses(op: &str, part: &Pred) -> usize {
    match part {
        Pred::Compound { op: inner, .. } if *inner != "NOT" && !(op == "OR" && *inner == "AND") => 1,
        _ => 0,
    }
}

// looser_than is the levels of the parentheses an expression needs where only operators of a level of ARITHMETIC or tighter can stand without.
pub(crate) fn looser_than(least: usize, e: &Expr) -> usize {
    match e {
        Expr::Arith { op, .. } if level(op) < Some(least) => 2,
        _ => 0,
    }
}

// path_parentheses is the levels of the parentheses an expression needs, or is better read with, after a dot.
pub(crate) fn path_parentheses(e: &Expr) -> usize {
    match e {
        Expr::Var { .. } | Expr::Array { .. } | Expr::Subquery(_) | Expr::Ternary(_) => 0,
        // nothing else is without parentheses in a format
        Expr::Call { name, .. } if name != "ANYKEY" => 0,
        _ => ITEM_LEVELS,
    }
}

// subscript_is_of says whether a subscript can be of that many keys at the end of base: one key of any kind, several that a %K has, or what the subscript before it is of.
fn subscript_is_of(base: &Expr, keys: usize) -> bool {
    let mut e = base;
    match base {
        Expr::Index { keys: before @ 1.., .. } if keys > 0 => *before == keys,
        _ => (0..keys).all(|_| match e {
            Expr::Key { base, key, quoted, .. } if keys == 1 || !quoted && !is_value_word(key) => {
                e = base;
                true
            }
            _ => false,
        }),
    }
}

// subscripted_parentheses is the levels of the parentheses an expression needs before a subscript of that many of its keys. Without them it would be of the last key alone.
pub(crate) fn subscripted_parentheses(base: &Expr, keys: usize) -> usize {
    match base {
        Expr::Index { keys: 0, .. } => 0,
        _ if keys > 0 => 0,
        _ => whole_parentheses(base),
    }
}

// whole_parentheses is the levels of the parentheses an expression needs where a key or a subscript at its end would otherwise not be part of it: after a minus sign, which binds tighter, and before a subscript. A key path needs none, since one %K gives it whole.
pub(crate) fn whole_parentheses(x: &Expr) -> usize {
    match x {
        Expr::Key { .. } | Expr::Read { .. } | Expr::Index { .. } | Expr::Arith { .. } if key_path(x).is_none() => ITEM_LEVELS,
        _ => 0,
    }
}

// key_path is the keys of an expression that a %K can give: a path and unquoted keys on it, without a word such as SELF, nil or first, which is a key in a %K.
pub(crate) fn key_path(e: &Expr) -> Option<Vec<&str>> {
    let mut keys = Vec::new();
    let mut e = e;
    loop {
        match e {
            Expr::Key { base, key, quoted: false, .. } if !is_value_word(key) => {
                keys.push(later_key_read(key));
                e = base;
            }
            Expr::Bare { name, .. } if !is_self(name) && !is_position_word(name) => {
                keys.push(name.strip_prefix('#').unwrap_or(name));
                keys.reverse();
                return Some(keys);
            }
            _ => return None,
        }
    }
}

// level is where ARITHMETIC has an operator.
pub(crate) fn level(op: &str) -> Option<usize> {
    ARITHMETIC.iter().position(|ops| ops.contains(&op))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(format: &str, release: &str) -> NSPredicate {
        NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::Named(release.into())).unwrap()
    }

    // An evaluation reads the structure alone, and it has the warnings of what an old release reads otherwise all the same.
    #[test]
    fn structure_alone_has_the_warnings() {
        for (format, release) in [
            (r"a == '\u0061'", "10.4.11"),
            ("a == 0x1ffffffffffffffff", "10.9"),
            (r"a MATCHES '\\d' AND b == 0x1f", "10.5.7"),
            ("a == 1", "15.5"),
        ] {
            let p = compile(format, release);
            assert_eq!(NSPredicate::decode_structure(&p.encode()).unwrap().warnings, p.warnings, "{format} on {release}");
        }
    }

    // The structure doesn't say whether the source is the tree's.
    #[test]
    fn only_decode_compares_the_source() {
        let text = compile("a == 1", "27").encode().replace(r#""format":"a == 1""#, r#""format":"a == 2""#);
        let p = NSPredicate::decode_structure(&text).unwrap();
        assert_eq!(p.source.unwrap().format, "a == 2");
        assert_eq!(NSPredicate::decode(&text).unwrap_err().code, "compiled-source-mismatch");
    }

    // The count is in u64 and stops at its largest, so it says the same where a usize is 32 bits.
    #[test]
    fn the_count_of_what_values_add_does_not_wrap() {
        assert_eq!(added([(1 << 20, 1 << 13)]), 1 << 33);
        assert_eq!(added([(4097, 1 << 20), (1, 1)]), (4097 << 20) + 1);
        assert_eq!(added([(u64::MAX / 2, 3), (1, 1)]), u64::MAX);
    }

    #[test]
    fn validate_checks_the_tree_for_the_release() {
        let mut p = compile("uppercase:(a) == 'A'", "27");
        assert_eq!(p.validate(), Ok(()));
        p.release = resolve_release(&ReleaseRequest::Named("10.4.11".into())).unwrap().0;
        assert_eq!(p.validate().unwrap_err().code, "release-doesnt-parse");
        p.tree = Pred::Compound {
            span: NOWHERE,
            op: "NOT",
            subs: Vec::new(),
        };
        assert_eq!(p.validate().unwrap_err().code, "compiled-invalid");
    }
}
