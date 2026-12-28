//! The data extensions NetLogo bundles: `table`, `array` and `csv`. What
//! each primitive does is the extension's documentation in NetLogo's manual and the values
//! NetLogo 7.0.4 reports with them, recorded in `crates/logos-native-bridge/tests/data.rs`.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::code::Node;
use crate::dump::dump;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result, reporter};
use crate::value::{Agent, Value};

use super::Prim;
use super::agents::fixed_set;
use super::csv_format;
use super::json::{self, Json};

thread_local! {
    /// Set when showing a table or array that holds itself had to stop; the primitives that show
    /// values ask ([`stack_overflow`]) and raise NetLogo's error for it. Of the thread that
    /// showed it: a flag shared by every thread would let one model's overflow become another's error
    /// (the tests of `ext_table`, run side by side).
    static OVERFLOWED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The error NetLogo gives where showing a value overflows its stack, once showing one did.
pub(crate) fn stack_overflow() -> Option<crate::eval::Error> {
    OVERFLOWED
        .with(|f| f.replace(false))
        .then(|| crate::eval::Error::runtime("stack overflow (recursion too deep)"))
}

/// A value of one of these extensions. Tables and arrays change in place, so every variable
/// that holds one sees the change (the manual).
pub enum ExtValue {
    Table(Mutex<Table>),
    Array(Mutex<Vec<Value>>),
    /// A LogoTime of the `time` extension ([`super::logotime`]).
    Time(super::logotime::LogoTime),
    /// A matrix of the `matrix` extension ([`super::matrix`]), which changes in place too.
    Matrix(Mutex<super::matrix::Matrix>),
    /// A picture of the `bitmap` extension ([`super::bitmap`]), equal only to itself.
    Bitmap(Arc<super::bitmap::Bitmap>),
    /// Java's null, which NetLogo's JSON reading puts where the text has `null`; it prints as
    /// `<null>`.
    Null,
}

/// Two values are equal when they are of the same kind with the same contents (a table's in
/// any order).
impl PartialEq for ExtValue {
    fn eq(&self, other: &ExtValue) -> bool {
        if std::ptr::eq(self, other) {
            return true;
        }
        match (self, other) {
            (ExtValue::Table(a), ExtValue::Table(b)) => {
                // Tables that hold themselves are not equal to anything but themselves.
                let (Ok(a), Ok(b)) = (a.try_lock(), b.try_lock()) else {
                    return false;
                };
                a.entries.len() == b.entries.len()
                    && a.entries.iter().all(|(k, v)| b.get(k) == Some(v))
            }
            (ExtValue::Array(a), ExtValue::Array(b)) => {
                let (Ok(a), Ok(b)) = (a.try_lock(), b.try_lock()) else {
                    return false;
                };
                *a == *b
            }
            (ExtValue::Matrix(a), ExtValue::Matrix(b)) => *lock(a) == *lock(b),
            (ExtValue::Null, ExtValue::Null) => true,
            _ => false,
        }
    }
}

impl fmt::Debug for ExtValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind())
    }
}

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The value under `k` in `t`, a table ([`Machine::table_of`]), as `table:get` and
/// `table:get-or-default` find it: a key no table can hold finds nothing.
pub(crate) fn table_find(t: &ExtValue, k: &Value) -> Option<Value> {
    let ExtValue::Table(t) = t else {
        unreachable!("a table")
    };
    lock(t).get(k).cloned()
}

impl ExtValue {
    /// The extension's name for the kind of value.
    pub fn kind(&self) -> &'static str {
        match self {
            ExtValue::Table(_) => "table",
            ExtValue::Array(_) => "array",
            ExtValue::Time(_) => "logotime",
            ExtValue::Matrix(_) => "matrix",
            ExtValue::Bitmap(_) => "bitmap",
            ExtValue::Null => "null",
        }
    }

    /// The value as `print` shows it: `{{table: [[key value] ...]}}`, `{{array: 1 2 3}}`,
    /// `{{time:logotime 2000-01-02}}` (a LogoTime at the tick counter's value `ticks`).
    pub fn display(&self, ticks: f64, item: impl Fn(&Value) -> String) -> String {
        match self {
            ExtValue::Table(t) => {
                // A table that holds itself (NetLogo overflows its stack printing one): the
                // inner one is left unwritten rather than waiting for its own lock.
                let Ok(t) = t.try_lock() else {
                    OVERFLOWED.with(|f| f.set(true));
                    return "{{table: ...}}".to_owned();
                };
                let pairs: Vec<String> = t
                    .entries
                    .iter()
                    .map(|(k, v)| format!("[{} {}]", item(k), item(v)))
                    .collect();
                format!("{{{{table: [{}]}}}}", pairs.join(" "))
            }
            ExtValue::Array(a) => {
                let Ok(a) = a.try_lock() else {
                    OVERFLOWED.with(|f| f.set(true));
                    return "{{array: ...}}".to_owned();
                };
                let items: Vec<String> = a.iter().map(&item).collect();
                format!("{{{{array: {}}}}}", items.join(" "))
            }
            ExtValue::Time(t) => format!("{{{{time:logotime {}}}}}", t.at_ticks(ticks).text()),
            ExtValue::Matrix(m) => lock(m).display(),
            ExtValue::Bitmap(b) => format!("{{{{bitmap: {}x{}}}}}", b.width(), b.height()),
            ExtValue::Null => "<null>".to_string(),
        }
    }
}

/// A table: its entries in the order their keys were first put, with an index by key, and its
/// number since `clear-all`, by which `export-world` writes it (`crate::world::TableIds`).
#[derive(Debug, Default)]
pub struct Table {
    entries: Vec<(Value, Value)>,
    index: HashMap<Key, usize>,
    id: u64,
}

impl Table {
    /// Its number since `clear-all`.
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// Its keys and values, in order.
    pub(crate) fn entries(&self) -> &[(Value, Value)] {
        &self.entries
    }

    fn get(&self, key: &Value) -> Option<&Value> {
        let k = Key::of(key)?;
        self.index.get(&k).map(|&i| &self.entries[i].1)
    }

    fn put(&mut self, key: Value, value: Value, k: Key) {
        match self.index.get(&k) {
            Some(&i) => self.entries[i].1 = value,
            None => {
                self.index.insert(k, self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    fn remove(&mut self, key: &Value) {
        let Some(k) = Key::of(key) else { return };
        if let Some(i) = self.index.remove(&k) {
            self.entries.remove(i);
            for slot in self.index.values_mut() {
                if *slot > i {
                    *slot -= 1;
                }
            }
        }
    }
}

/// A table key, as Java's hash map takes it: a number (0 and -0 are two keys: Java's doubles),
/// a string, true or false, nobody, an agent, a list of keys (equal when their items are), and
/// any other value by identity (an agentset made by a primitive, an anonymous procedure, a table
/// or array of the extensions; the same `turtles`, `patches`, `links` and breeds as the world's).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Number(u64),
    String(Arc<str>),
    Boolean(bool),
    List(Vec<Key>),
    Nobody,
    Turtle(u32),
    Patch(u32),
    Link(crate::value::LinkKey),
    Set(u8, u16),
    Identity(usize),
}

impl Key {
    fn of(v: &Value) -> Option<Key> {
        use crate::value::AgentSet;
        Some(match v {
            Value::Number(n) => Key::Number(n.to_bits()),
            Value::String(s) => Key::String(s.clone()),
            Value::Boolean(b) => Key::Boolean(*b),
            Value::List(items) => Key::List(items.iter().map(Key::of).collect::<Option<_>>()?),
            Value::Nobody => Key::Nobody,
            Value::Turtle(w) => Key::Turtle(w.0),
            Value::Patch(p) => Key::Patch(p.0),
            Value::Link(l) => Key::Link(*l),
            Value::AgentSet(set) => match set {
                AgentSet::Turtles => Key::Set(0, 0),
                AgentSet::Patches => Key::Set(1, 0),
                AgentSet::Links => Key::Set(2, 0),
                AgentSet::TurtleBreed(b) => Key::Set(3, b.0),
                AgentSet::LinkBreed(b) => Key::Set(4, b.0),
                AgentSet::TurtleList(a) => Key::Identity(Arc::as_ptr(a) as *const u8 as usize),
                AgentSet::PatchList(a) => Key::Identity(Arc::as_ptr(a) as *const u8 as usize),
                AgentSet::LinkList(a) => Key::Identity(Arc::as_ptr(a) as *const u8 as usize),
            },
            Value::Anonymous(c) => Key::Identity(Arc::as_ptr(c) as *const u8 as usize),
            Value::Gis(g) => Key::Identity(Arc::as_ptr(g) as *const u8 as usize),
            Value::Ext(e) => Key::Identity(Arc::as_ptr(e) as *const u8 as usize),
        })
    }
}

/// A primitive of these extensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataOp {
    TableMake,
    TableClear,
    TableCounts,
    TableGroupAgents,
    TableGroupItems,
    TableFromList,
    TableGet,
    TableGetOrDefault,
    TableHasKey,
    TableKeys,
    TableLength,
    TablePut,
    TableRemove,
    TableToList,
    TableValues,
    TableFromJson,
    TableFromJsonFile,
    TableToJson,
    ArrayFromList,
    ArrayItem,
    ArraySet,
    ArrayLength,
    ArrayToList,
    CsvFromRow,
    CsvToRow,
    CsvFromString,
    CsvToString,
    CsvFromFile,
    CsvToFile,
}

const NAMES: &[(&str, DataOp)] = &[
    ("table:make", DataOp::TableMake),
    ("table:clear", DataOp::TableClear),
    ("table:counts", DataOp::TableCounts),
    ("table:group-agents", DataOp::TableGroupAgents),
    ("table:group-items", DataOp::TableGroupItems),
    ("table:from-list", DataOp::TableFromList),
    ("table:get", DataOp::TableGet),
    ("table:get-or-default", DataOp::TableGetOrDefault),
    ("table:has-key?", DataOp::TableHasKey),
    ("table:keys", DataOp::TableKeys),
    ("table:length", DataOp::TableLength),
    ("table:put", DataOp::TablePut),
    ("table:remove", DataOp::TableRemove),
    ("table:to-list", DataOp::TableToList),
    ("table:values", DataOp::TableValues),
    ("table:from-json", DataOp::TableFromJson),
    ("table:from-json-file", DataOp::TableFromJsonFile),
    ("table:to-json", DataOp::TableToJson),
    ("array:from-list", DataOp::ArrayFromList),
    ("array:item", DataOp::ArrayItem),
    ("array:set", DataOp::ArraySet),
    ("array:length", DataOp::ArrayLength),
    ("array:to-list", DataOp::ArrayToList),
    ("csv:from-row", DataOp::CsvFromRow),
    ("csv:to-row", DataOp::CsvToRow),
    ("csv:from-string", DataOp::CsvFromString),
    ("csv:to-string", DataOp::CsvToString),
    ("csv:from-file", DataOp::CsvFromFile),
    ("csv:to-file", DataOp::CsvToFile),
];

impl DataOp {
    pub fn from_name(name: &str) -> Option<DataOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    /// The name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> String {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| n.to_ascii_uppercase())
            .unwrap_or_default()
    }
}

/// An error of an extension, which NetLogo shows with this prefix.
fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

impl Machine<'_> {
    fn ext_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<Arc<ExtValue>> {
        let v = self.arg(args, i, env)?;
        self.ext_of(prim, v)
    }

    /// The extension value `v` is, or the error for an input that isn't one.
    fn ext_of(&self, prim: Prim, v: Value) -> Result<Arc<ExtValue>> {
        match v {
            Value::Ext(e) => Ok(e),
            other => Err(failed(format!(
                "not {}: {}",
                match prim {
                    Prim::Data(op) if op.name().starts_with("ARRAY") => "an array",
                    _ => "a table",
                },
                // Text unquoted, also inside lists (NetLogo 7.0.4, probed).
                dump(self.world, &other, false)
            ))),
        }
    }

    fn table_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<Arc<ExtValue>> {
        let v = self.arg(args, i, env)?;
        self.table_of(prim, v)
    }

    /// The table `v` is, or the error for an input that isn't one.
    pub(crate) fn table_of(&self, prim: Prim, v: Value) -> Result<Arc<ExtValue>> {
        let v = self.ext_of(prim, v)?;
        match &*v {
            ExtValue::Table(_) => Ok(v),
            _ => Err(failed("not a table")),
        }
    }

    /// `table:put` once its inputs are worked out, `t` a table ([`Machine::table_of`]): the
    /// key checked, then the value put under it.
    pub(crate) fn table_put(&self, t: &ExtValue, k: Value, v: Value) -> Result<()> {
        let key = self.key_of(&k)?;
        if let ExtValue::Table(t) = t {
            lock(t).put(k, v, key);
        }
        Ok(())
    }

    /// A key for `table:put` and the grouping reporters, which take a number, a string, true or
    /// false, or a list of such, and refuse the rest as NetLogo does.
    fn key_of(&self, v: &Value) -> Result<Key> {
        fn valid(v: &Value) -> bool {
            match v {
                Value::Number(_) | Value::String(_) | Value::Boolean(_) => true,
                Value::List(items) => items.iter().all(valid),
                _ => false,
            }
        }
        Some(v).filter(|v| valid(v)).and_then(Key::of).ok_or_else(|| {
            failed(format!(
                "{} is not a valid table key (a table key may only be a number, a string, true or false, or a list whose items are valid keys)",
                dump(self.world, v, true)
            ))
        })
    }

    /// A new table's value, numbered and noted for `export-world`.
    fn table_value(&self, t: Table) -> Value {
        Value::Ext(
            self.world
                .tables
                .add(|id| Arc::new(ExtValue::Table(Mutex::new(Table { id, ..t })))),
        )
    }

    fn new_table(&self, pairs: Vec<(Value, Value)>) -> Result<Value> {
        let mut t = Table::default();
        for (k, v) in pairs {
            // `table:from-list` takes any value as a key, as a Java map does.
            let key = Key::of(&k).expect("every value is a key");
            t.put(k, v, key);
        }
        Ok(self.table_value(t))
    }

    pub(crate) fn exec_data(&mut self, op: DataOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Data(op);
        match op {
            DataOp::TableClear => {
                let t = self.table_arg(prim, args, 0, env)?;
                if let ExtValue::Table(t) = &*t {
                    let mut t = lock(t);
                    *t = Table {
                        id: t.id,
                        ..Table::default()
                    };
                }
            }
            DataOp::TablePut => {
                let t = self.table_arg(prim, args, 0, env)?;
                let k = self.arg(args, 1, env)?;
                let v = self.arg(args, 2, env)?;
                self.table_put(&t, k, v)?;
            }
            DataOp::TableRemove => {
                let t = self.table_arg(prim, args, 0, env)?;
                let k = self.arg(args, 1, env)?;
                if let ExtValue::Table(t) = &*t {
                    lock(t).remove(&k);
                }
            }
            DataOp::ArraySet => {
                let a = self.ext_arg(prim, args, 0, env)?;
                let i = self.number_arg(prim, args, 1, env)?;
                let v = self.arg(args, 2, env)?;
                let ExtValue::Array(a) = &*a else {
                    return Err(failed("not an array"));
                };
                let mut a = lock(a);
                let at = array_index(i, a.len())?;
                a[at] = v;
            }
            DataOp::CsvToFile => {
                // NetLogo opens (and empties) the file before it looks at the rows, and writes
                // each row as it goes: a row that is no list stops it, the rows before it kept.
                let name = self.string_arg(prim, args, 0, env)?;
                let delimiter = self.delimiter(prim, args, 2, env)?;
                let path = self.path(&name);
                let mut file = std::fs::File::create(&path)
                    .map_err(|_| failed(format!("Couldn't create file: {name}")))?;
                let rows = self.list_arg(prim, args, 1, env)?;
                let mut result = Ok(());
                for r in rows.iter() {
                    match self.csv_line(r, delimiter) {
                        Ok(mut line) => {
                            line.push_str(LINE_SEPARATOR);
                            if std::io::Write::write_all(&mut file, line.as_bytes()).is_err() {
                                result = Err(failed(format!("Couldn't create file: {name}")));
                                break;
                            }
                        }
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                }
                result?;
            }
            _ => {
                return Err(failed(format!(
                    "{} is a reporter, not a command",
                    op.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    /// `table:from-json`: a JSON object as a table, the objects in it as tables and its
    /// arrays as lists; or, as NetLogo 7.0.4 also reads, an array of two-item arrays as the
    /// table's keys and values (`tests/data.rs` in the native bridge). `null` is `nobody`:
    /// NetLogo keeps Java's null there, which no NetLogo value is (a known difference).
    fn table_from_json(&self, text: &str) -> Result<Value> {
        let invalid = |detail: String| {
            failed(format!(
                "The string given to FROM-JSON was not valid. {detail}"
            ))
        };
        // Gson reads no value from empty text, and the extension then fails on its null.
        const NULL_MAP: &str = "java.lang.NullPointerException: Cannot invoke \"java.util.Map.entrySet()\" because \"map\" is null";
        if text.trim().is_empty() {
            return Err(Error::runtime(NULL_MAP));
        }
        // The path NetLogo names, as it named it for an error inside an object; elsewhere not
        // recorded.
        let path = if text.trim_start().starts_with('{') {
            "$."
        } else {
            "$"
        };
        let read = json::read(text).map_err(|e| {
            invalid(if e.starts_with("End of input") {
                format!("java.io.EOFException: {e} path {path}")
            } else if e.starts_with("Use JsonReader.setLenient") {
                format!("com.google.gson.stream.MalformedJsonException: {e} path $")
            } else {
                format!("com.google.gson.stream.MalformedJsonException: {e} path {path}")
            })
        })?;
        match read.value {
            Json::Array(items) => {
                let mut pairs = Vec::with_capacity(items.len());
                for (i, item) in items.into_iter().enumerate() {
                    match item {
                        Json::Array(mut pair) if pair.len() >= 2 => {
                            let value = pair.swap_remove(1);
                            let key = pair.swap_remove(0);
                            pairs.push((self.json_value(key)?, self.json_value(value)?));
                        }
                        other => {
                            let (line, column) = read.items[i];
                            return Err(invalid(format!(
                                "java.lang.IllegalStateException: Expected BEGIN_ARRAY but was {} \
                                 at line {line} column {} path $[{i}]",
                                other.kind(),
                                column + 1
                            )));
                        }
                    }
                }
                self.new_table(pairs)
            }
            Json::Object(_) => self.json_value(read.value),
            Json::Null => Err(Error::runtime(NULL_MAP)),
            other => Err(invalid(format!(
                "java.lang.IllegalStateException: Expected BEGIN_OBJECT but was {} at line {} \
                 column {} path $",
                other.kind(),
                read.line,
                read.column + 1
            ))),
        }
    }

    /// A JSON value as a NetLogo value, an object as a table (a name given twice is an error,
    /// as in NetLogo).
    fn json_value(&self, j: Json) -> Result<Value> {
        Ok(match j {
            Json::Null => Value::Ext(Arc::new(ExtValue::Null)),
            Json::Bool(b) => Value::Boolean(b),
            Json::Number(n) => Value::Number(n),
            Json::String(s) => Value::string(&s),
            Json::Array(items) => Value::list(
                items
                    .into_iter()
                    .map(|i| self.json_value(i))
                    .collect::<Result<Vec<_>>>()?,
            ),
            Json::Object(members) => {
                let mut t = Table::default();
                for (name, v) in members {
                    let key = Value::string(&name);
                    if t.get(&key).is_some() {
                        return Err(failed(format!(
                            "The string given to FROM-JSON was not valid. duplicate key: {name}"
                        )));
                    }
                    let k = self.key_of(&key)?;
                    t.put(key, self.json_value(v)?, k);
                }
                self.table_value(t)
            }
        })
    }

    /// `table:to-json`: a value as NetLogo 7.0.4 writes it in JSON (`tests/data.rs` in the
    /// native bridge): a table as an object, its keys as text (a number as Java writes a
    /// double), a list as an array, `nobody` as an empty object. NetLogo fails with an
    /// error of Java's own for an agent or another extension's value; here the message says
    /// which value it can't write.
    fn write_json(&self, v: &Value, out: &mut String) -> Result<()> {
        thread_local!(static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
        if DEPTH.with(|d| d.get()) > 256 {
            return Err(Error::runtime("stack overflow (recursion too deep)"));
        }
        DEPTH.with(|d| d.set(d.get() + 1));
        let result = self.write_json_inner(v, out);
        DEPTH.with(|d| d.set(d.get() - 1));
        result
    }

    fn write_json_inner(&self, v: &Value, out: &mut String) -> Result<()> {
        match v {
            Value::Number(n) => out.push_str(&json::number(*n)),
            Value::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::String(s) => out.push_str(&json::quoted(s)),
            Value::List(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    self.write_json(item, out)?;
                }
                out.push(']');
            }
            Value::Nobody => out.push_str("{}"),
            Value::Ext(e) if matches!(&**e, ExtValue::Array(_)) => {
                let ExtValue::Array(a) = &**e else {
                    unreachable!("an array")
                };
                let items = lock(a).clone();
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    self.write_json(item, out)?;
                }
                out.push(']');
            }
            Value::Ext(e) if matches!(&**e, ExtValue::Table(_)) => {
                let ExtValue::Table(t) = &**e else {
                    unreachable!("a table")
                };
                // A copy, so a table inside itself doesn't wait for its own lock.
                let entries = lock(t).entries.clone();
                out.push('{');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let name = match k {
                        Value::String(s) => s.to_string(),
                        Value::Number(n) => json::number(*n),
                        Value::List(_) => java_text(self.world, k),
                        other => dump(self.world, other, false),
                    };
                    out.push_str(&json::quoted(&name));
                    out.push(':');
                    self.write_json(v, out)?;
                }
                out.push('}');
            }
            other => {
                return Err(failed(format!(
                    "TABLE:TO-JSON can't write {} in JSON",
                    dump(self.world, other, false)
                )));
            }
        }
        Ok(())
    }

    pub(crate) fn eval_data(&mut self, op: DataOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Data(op);
        Ok(match op {
            DataOp::TableMake => self.new_table(Vec::new())?,
            DataOp::TableFromList => {
                let items = self.list_arg(prim, args, 0, env)?;
                let mut pairs = Vec::with_capacity(items.len());
                for item in items.iter() {
                    match item {
                        // An item past the second is ignored, as NetLogo does.
                        Value::List(p) if p.len() >= 2 => pairs.push((p[0].clone(), p[1].clone())),
                        other => {
                            return Err(failed(format!(
                                "expected a two-element list: {}",
                                dump(self.world, other, false)
                            )));
                        }
                    }
                }
                self.new_table(pairs)?
            }
            DataOp::TableCounts => {
                let items = self.list_arg(prim, args, 0, env)?;
                let mut t = Table::default();
                for item in items.iter() {
                    let item = &match item {
                        Value::Link(k) => Value::Link(self.world.current_link(*k)),
                        other => other.clone(),
                    };
                    let key = Key::of(item).expect("every value is a key");
                    let n = match t.get(item) {
                        Some(Value::Number(n)) => n + 1.0,
                        _ => 1.0,
                    };
                    t.put(item.clone(), Value::Number(n), key);
                }
                self.table_value(t)
            }
            DataOp::TableGroupItems => {
                let items = self.list_arg(prim, args, 0, env)?;
                let closure = self.closure_arg(prim, args, 1, env)?;
                let mut groups: Vec<(Value, Vec<Value>)> = Vec::new();
                let mut index: HashMap<Key, usize> = HashMap::new();
                for item in items.iter() {
                    let k = self.report_closure(&closure, std::slice::from_ref(item), env)?;
                    let key = self.key_of(&k)?;
                    match index.get(&key) {
                        Some(&i) => groups[i].1.push(item.clone()),
                        None => {
                            index.insert(key, groups.len());
                            groups.push((k, vec![item.clone()]));
                        }
                    }
                }
                let pairs = groups
                    .into_iter()
                    .map(|(k, g)| (k, Value::list(g)))
                    .collect();
                self.new_table(pairs)?
            }
            DataOp::TableGroupAgents => {
                let set = self.agentset_arg(prim, args, 0, env)?;
                let key_node = reporter(args, 1)?;
                // In the shuffled order `ask` uses, so the keys come in that order (research
                // into the extension's source).
                let mut walk = self.world.walk(&set);
                let mut groups: Vec<(Value, Vec<Agent>)> = Vec::new();
                let mut index: HashMap<Key, usize> = HashMap::new();
                while let Some(agent) = self.world.walk_next(&mut walk) {
                    let k = self.eval_as(agent, key_node, env)?;
                    let key = self.key_of(&k)?;
                    match index.get(&key) {
                        Some(&i) => groups[i].1.push(agent),
                        None => {
                            index.insert(key, groups.len());
                            groups.push((k, vec![agent]));
                        }
                    }
                }
                let kind = set.kind();
                let pairs = groups
                    .into_iter()
                    .map(|(k, g)| (k, Value::AgentSet(fixed_set(kind, g))))
                    .collect();
                self.new_table(pairs)?
            }
            DataOp::TableGet | DataOp::TableGetOrDefault | DataOp::TableHasKey => {
                let t = self.table_arg(prim, args, 0, env)?;
                let k = self.arg(args, 1, env)?;
                let found = table_find(&t, &k);
                match op {
                    DataOp::TableHasKey => Value::Boolean(found.is_some()),
                    DataOp::TableGetOrDefault => match found {
                        Some(v) => v,
                        None => self.arg(args, 2, env)?,
                    },
                    _ => found.ok_or_else(|| {
                        failed(format!(
                            "No value for {} in table.",
                            dump(self.world, &k, false)
                        ))
                    })?,
                }
            }
            DataOp::TableKeys | DataOp::TableValues | DataOp::TableToList | DataOp::TableLength => {
                let t = self.table_arg(prim, args, 0, env)?;
                let ExtValue::Table(t) = &*t else {
                    unreachable!("a table")
                };
                let t = lock(t);
                match op {
                    DataOp::TableKeys => {
                        Value::list(t.entries.iter().map(|e| e.0.clone()).collect())
                    }
                    DataOp::TableValues => {
                        Value::list(t.entries.iter().map(|e| e.1.clone()).collect())
                    }
                    DataOp::TableLength => Value::Number(t.entries.len() as f64),
                    _ => Value::list(
                        t.entries
                            .iter()
                            .map(|(k, v)| Value::list(vec![k.clone(), v.clone()]))
                            .collect(),
                    ),
                }
            }
            DataOp::TableFromJson => {
                let text = self.string_arg(prim, args, 0, env)?;
                self.table_from_json(&text)?
            }
            DataOp::TableFromJsonFile => {
                let name = self.string_arg(prim, args, 0, env)?;
                let text = logos_platform_fs::read_to_string(self.path(&name))
                    .map_err(|_| failed(format!("{name} does not exist.")))?;
                self.table_from_json(&text)?
            }
            DataOp::TableToJson => {
                let t = self.table_arg(prim, args, 0, env)?;
                let mut out = String::new();
                self.write_json(&Value::Ext(t), &mut out)?;
                Value::string(&out)
            }
            DataOp::ArrayFromList => {
                let items = self.list_arg(prim, args, 0, env)?;
                let array = Arc::new(ExtValue::Array(Mutex::new(items.to_vec())));
                self.world.arrays.add(&array);
                Value::Ext(array)
            }
            DataOp::ArrayItem | DataOp::ArrayLength | DataOp::ArrayToList => {
                let a = self.ext_arg(prim, args, 0, env)?;
                let ExtValue::Array(a) = &*a else {
                    return Err(failed("not an array"));
                };
                let a = lock(a);
                match op {
                    DataOp::ArrayLength => Value::Number(a.len() as f64),
                    DataOp::ArrayToList => Value::list(a.clone()),
                    _ => {
                        let i = self.number_arg(prim, args, 1, env)?;
                        a[array_index(i, a.len())?].clone()
                    }
                }
            }
            DataOp::CsvFromRow => {
                let text = self.string_arg(prim, args, 0, env)?;
                let delimiter = self.delimiter(prim, args, 1, env)?;
                let rows = csv_format::records(&text, delimiter, true).map_err(Error::runtime)?;
                Value::list(rows.into_iter().next().unwrap_or_default())
            }
            DataOp::CsvFromString | DataOp::CsvFromFile => {
                let text = if op == DataOp::CsvFromFile {
                    let name = self.string_arg(prim, args, 0, env)?;
                    let path = self.path(&name);
                    // Read as Java reads a file: text that is not UTF-8 gets replacement
                    // characters.
                    match logos_platform_fs::read(&path) {
                        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                        Err(_) => return Err(failed(format!("Couldn't find file: {name}"))),
                    }
                } else {
                    self.string_arg(prim, args, 0, env)?.to_string()
                };
                let delimiter = self.delimiter(prim, args, 1, env)?;
                Value::list(
                    csv_format::records(&text, delimiter, false)
                        .map_err(Error::runtime)?
                        .into_iter()
                        .map(Value::list)
                        .collect(),
                )
            }
            DataOp::CsvToRow => {
                let row = self.list_arg(prim, args, 0, env)?;
                let delimiter = self.delimiter(prim, args, 1, env)?;
                Value::string(&self.csv_row(&row.to_vec(), delimiter))
            }
            DataOp::CsvToString => {
                let rows = self.list_arg(prim, args, 0, env)?;
                let delimiter = self.delimiter(prim, args, 1, env)?;
                Value::string(&self.csv_text(&rows.to_vec(), delimiter)?)
            }
            _ => {
                return Err(failed(format!(
                    "{} is a command, not a reporter",
                    op.name()
                )));
            }
        })
    }

    /// The optional delimiter, a comma unless given.
    fn delimiter(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<char> {
        if args.len() <= i {
            return Ok(',');
        }
        let d = self.string_arg(prim, args, i, env)?;
        csv_format::delimiter_of(&d).map_err(Error::runtime)
    }

    /// One row of CSV: each value as NetLogo shows it (strings as they are), quoted where
    /// Commons CSV's minimal quoting does ([`csv_format::print_value`]).
    fn csv_row(&self, row: &[Value], delimiter: char) -> String {
        let mut out = String::new();
        for (i, v) in row.iter().enumerate() {
            if i > 0 {
                out.push(delimiter);
            }
            csv_format::print_value(&dump(self.world, v, false), delimiter, i == 0, &mut out);
        }
        out
    }

    /// A row of `csv:to-string` and `csv:to-file`: the list's values written, or NetLogo's error
    /// for a row that is not a list.
    fn csv_line(&self, row: &Value, delimiter: char) -> Result<String> {
        match row {
            Value::List(items) => Ok(self.csv_row(&items.to_vec(), delimiter)),
            other => Err(failed(format!(
                "Expected a list of lists, but {} was one of the elements.",
                dump(self.world, other, false)
            ))),
        }
    }

    /// `csv:to-string`: the rows joined by a line feed, with none after the last.
    fn csv_text(&self, rows: &[Value], delimiter: char) -> Result<String> {
        let lines = rows
            .iter()
            .map(|r| self.csv_line(r, delimiter))
            .collect::<Result<Vec<_>>>()?;
        Ok(lines.join("\n"))
    }
}

/// What Java's `System.lineSeparator()` is on the platform NetLogo runs on, which its `csv`
/// extension ends each row of a file with.
#[cfg(windows)]
const LINE_SEPARATOR: &str = "\r\n";
#[cfg(not(windows))]
const LINE_SEPARATOR: &str = "\n";

fn array_index(i: f64, len: usize) -> Result<usize> {
    // NetLogo makes the index a Java int first (saturating).
    let at = i.trunc().clamp(f64::from(i32::MIN), f64::from(i32::MAX));
    if at < 0.0 || at >= len as f64 {
        return Err(failed(format!(
            "{} is not a valid index into an array of length {len}",
            crate::dump::number(at)
        )));
    }
    Ok(at as usize)
}

/// A value as Java's `toString` shows it, which is how NetLogo names a table key that is a
/// list in JSON: `[1.0, a, [2.0]]`.
fn java_text(world: &crate::world::World, v: &Value) -> String {
    match v {
        Value::Number(n) => crate::dump::java_double(*n),
        Value::List(items) => format!(
            "[{}]",
            items
                .iter()
                .map(|i| java_text(world, i))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => dump(world, other, false),
    }
}
