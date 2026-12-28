/*!
A view as text (spec/foundation/wire.md, "Views"): its nodes in an array, each after the ones it has, so that nothing that reads or writes one nests with it.

The text can come from anywhere. The nodes are read one at a time, and each takes the nodes it names off the end of those that have no parent yet, so that one can't have two parents, and can't name itself or a later one. How high a node is, is known before it is made.
*/

use std::fmt::{self, Write};

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value as J};

use super::types::{read, NSExpression, NSPredicate};
use super::{invalid, too_deep, MAX_HEIGHT};
use crate::foundation::encoding::{too_large, Compared, Unique, MAX_BYTES, MAX_LEVELS};
use crate::foundation::error::PredicateCompileError;
use crate::foundation::value::{cut, Value};

/// Writer writes nodes, one after the other. What writes each kind is in types.rs.
#[derive(Default)]
pub(super) struct Writer {
    out: String,
    nodes: u32,
    /// what writes the constants as isEqual: compares them, if it is for that
    compared: Option<Compared>,
}

impl Writer {
    pub(super) fn open(&mut self, kind: &str) {
        if self.nodes > 0 {
            self.out.push(',');
        }
        _ = write!(self.out, "{{\"{kind}\":{{");
    }

    // close ends the node that open began, and gives its index.
    pub(super) fn close(&mut self) -> u32 {
        self.out.push_str("}}");
        self.nodes += 1;
        self.nodes - 1
    }

    fn field(&mut self, name: &str, value: impl fmt::Display) {
        let comma = if self.out.ends_with('{') { "" } else { "," };
        _ = write!(self.out, "{comma}\"{name}\":{value}");
    }

    pub(super) fn index(&mut self, name: &str, node: u32) {
        self.field(name, node);
    }

    pub(super) fn index_or_none(&mut self, name: &str, node: Option<u32>) {
        match node {
            Some(node) => self.field(name, node),
            None => self.field(name, "null"),
        }
    }

    pub(super) fn indexes(&mut self, name: &str, nodes: &[u32]) {
        self.field(name, J::from(nodes));
    }

    pub(super) fn number(&mut self, name: &str, number: u64) {
        self.field(name, number);
    }

    pub(super) fn flag(&mut self, name: &str, flag: &bool) {
        self.field(name, flag);
    }

    pub(super) fn text(&mut self, name: &str, text: &str) {
        self.field(name, J::from(text));
    }

    // text_if_any writes nothing where there is no text, and nothing for the text of equality, which goes without it.
    pub(super) fn text_if_any(&mut self, name: &str, text: &Option<String>) {
        if let Some(text) = text.as_ref().filter(|_| self.compared.is_none()) {
            self.text(name, text);
        }
    }

    pub(super) fn value(&mut self, name: &str, value: &Value) {
        let value = match &mut self.compared {
            Some(compared) => compared.constant(value),
            None => value.to_wire(),
        };
        self.field(name, value);
    }
}

/// text is a view as text, of the root that write writes. With compared, equal ones are those that isEqual: has as equal, but for the numbers that it is returned with.
pub(super) fn text(compared: Option<Compared>, write: impl FnOnce(&mut Writer) -> u32) -> (String, Vec<Option<String>>) {
    let mut w = Writer {
        out: r#"{"nodes":["#.to_string(),
        compared,
        ..Writer::default()
    };
    let root = write(&mut w);
    _ = write!(w.out, r#"],"root":{root}}}"#);
    let mut between = w.compared.map(|c| c.between).unwrap_or_default();
    // those that equal all others say nothing
    if between.iter().all(Option::is_none) {
        between.clear();
    }
    (w.out, between)
}

pub(crate) enum Node {
    Predicate(NSPredicate),
    Expression(NSExpression),
}

/// Part is a node without a parent yet.
struct Part {
    index: u32,
    height: usize,
    node: Node,
}

/// Reader has the fields of the node being read, and the nodes before it that have no parent yet. What reads each kind is in types.rs: it takes the fields from the last to the first, as the last node a field names is the last there is.
#[derive(Default)]
pub(super) struct Reader {
    fields: Map<String, J>,
    parts: Vec<Part>,
    /// how high the highest node is that the one being read has
    height: usize,
}

type R<T> = Result<T, String>;

impl Reader {
    fn field(&mut self, name: &str) -> R<J> {
        self.fields.remove(name).ok_or_else(|| format!("it has no {name}"))
    }

    fn take(&mut self, index: &J) -> R<Node> {
        let part = self.parts.pop().filter(|p| index.as_u64() == Some(p.index.into()));
        let part = part.ok_or_else(|| format!("{} isn't the node that has to come right before it", cut(&index.to_string(), 40)))?;
        self.height = self.height.max(part.height);
        Ok(part.node)
    }

    fn predicate_at(&mut self, index: &J) -> R<NSPredicate> {
        match self.take(index)? {
            Node::Predicate(p) => Ok(p),
            Node::Expression(_) => Err(format!("{index} is an expression where a predicate must be")),
        }
    }

    fn expression_at(&mut self, index: &J) -> R<NSExpression> {
        match self.take(index)? {
            Node::Expression(e) => Ok(e),
            Node::Predicate(_) => Err(format!("{index} is a predicate where an expression must be")),
        }
    }

    fn each<T>(&mut self, name: &str, one: fn(&mut Reader, &J) -> R<T>) -> R<Vec<T>> {
        let J::Array(indexes) = self.field(name)? else {
            return Err(format!("{name} isn't an array"));
        };
        let mut nodes = indexes.iter().rev().map(|i| one(self, i)).collect::<R<Vec<T>>>()?;
        nodes.reverse();
        Ok(nodes)
    }

    pub(super) fn predicate(&mut self, name: &str) -> R<Box<NSPredicate>> {
        let index = self.field(name)?;
        self.predicate_at(&index).map(Box::new)
    }

    pub(super) fn predicates(&mut self, name: &str) -> R<Vec<NSPredicate>> {
        self.each(name, Reader::predicate_at)
    }

    pub(super) fn expression(&mut self, name: &str) -> R<Box<NSExpression>> {
        let index = self.field(name)?;
        self.expression_at(&index).map(Box::new)
    }

    pub(super) fn expression_or_none(&mut self, name: &str) -> R<Option<Box<NSExpression>>> {
        match self.field(name)? {
            J::Null => Ok(None),
            index => self.expression_at(&index).map(Box::new).map(Some),
        }
    }

    pub(super) fn expressions(&mut self, name: &str) -> R<Vec<NSExpression>> {
        self.each(name, Reader::expression_at)
    }

    pub(super) fn number(&mut self, name: &str) -> R<u64> {
        self.field(name)?.as_u64().ok_or_else(|| format!("{name} isn't a whole number from 0"))
    }

    pub(super) fn flag(&mut self, name: &str) -> R<bool> {
        self.field(name)?.as_bool().ok_or_else(|| format!("{name} isn't true or false"))
    }

    pub(super) fn text(&mut self, name: &str) -> R<String> {
        match self.field(name)? {
            J::String(s) => Ok(s),
            _ => Err(format!("{name} isn't a string")),
        }
    }

    pub(super) fn text_if_any(&mut self, name: &str) -> R<Option<String>> {
        if !self.fields.contains_key(name) {
            return Ok(None);
        }
        self.text(name).map(Some)
    }

    pub(super) fn value(&mut self, name: &str) -> R<Value> {
        Value::from_wire(&self.field(name)?).map_err(|e| format!("{name}: {e}"))
    }

    // node reads one node, which is an object with its kind as its one member.
    fn node(&mut self, index: u32, node: J) -> Result<(), PredicateCompileError> {
        let J::Object(node) = node else {
            return Err(invalid(format_args!("node {index} isn't an object")));
        };
        let mut members = node.into_iter();
        let (Some((kind, J::Object(fields))), None) = (members.next(), members.next()) else {
            return Err(invalid(format_args!("node {index} isn't one kind of node with its fields")));
        };
        self.fields = fields;
        self.height = 0;
        let wrong = |detail: &str| invalid(format_args!("node {index}, a {}: {detail}", cut(&kind, 40)));
        let made = match read(&kind, self) {
            Ok(Some(made)) => made,
            Ok(None) => return Err(wrong("there is no such kind")),
            Err(detail) => return Err(wrong(&detail)),
        };
        if let Some(name) = self.fields.keys().next() {
            return Err(wrong(&format!("it can't have {}", cut(name, 40))));
        }
        let height = self.height + 1;
        if height > MAX_HEIGHT {
            return Err(too_deep());
        }
        self.parts.push(Part { index, height, node: made });
        Ok(())
    }
}

/// Nodes reads a view, or its array of nodes, into a Reader, and keeps what is wrong with one, which serde_json's error can't hold.
struct Nodes<'r> {
    reader: &'r mut Reader,
    count: u32,
    wrong: Option<PredicateCompileError>,
}

impl<'de> DeserializeSeed<'de> for &mut Nodes<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for &mut Nodes<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object with nodes, an array, and root")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(Unique(node)) = seq.next_element()? {
            if let Err(e) = self.reader.node(self.count, node) {
                self.wrong = Some(e);
                return Err(A::Error::custom("a node"));
            }
            self.count += 1;
        }
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let (mut nodes, mut root) = (false, None);
        while let Some(name) = map.next_key::<String>()? {
            match name.as_str() {
                "nodes" if !nodes => {
                    map.next_value_seed(&mut *self)?;
                    nodes = true;
                }
                "root" if root.is_none() => root = Some(map.next_value::<u32>()?),
                _ => return Err(A::Error::custom(format_args!("{} is there twice, or can't be there", cut(&name, 40)))),
            }
        }
        if !nodes || root.is_none() || root != self.count.checked_sub(1) {
            return Err(A::Error::custom("there must be nodes, and root must be the last of them"));
        }
        Ok(())
    }
}

/// view reads the root of what text wrote, from a text that nests that many levels.
pub(crate) fn view(text: &str, levels: usize) -> Result<Node, PredicateCompileError> {
    if text.len() > MAX_BYTES {
        return Err(too_large(text.len().to_string()));
    }
    // a constant is a level deeper here than in an encoding
    if levels > MAX_LEVELS + 1 {
        return Err(invalid(format_args!("it nests more than {} JSON levels", MAX_LEVELS + 1)));
    }
    let mut reader = Reader::default();
    let mut nodes = Nodes {
        reader: &mut reader,
        count: 0,
        wrong: None,
    };
    let mut d = serde_json::Deserializer::from_str(text);
    d.disable_recursion_limit();
    let read = d.deserialize_map(&mut nodes).and_then(|()| d.end());
    if let Err(e) = read {
        return Err(nodes.wrong.unwrap_or_else(|| invalid(e)));
    }
    match (reader.parts.pop().map(|p| p.node), reader.parts.is_empty()) {
        (Some(root), true) => Ok(root),
        _ => Err(invalid("a node before the root has no parent")),
    }
}
