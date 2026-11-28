//! MongoDB documents as text, both ways, in the order of their fields
//! (which a command needs: its name comes first).
//!
//! [`parse`] reads Extended JSON (`{"_id": {"$oid": "…"}}`) and the shell's
//! style as people type it: bare and single-quoted keys, single-quoted
//! strings, `ObjectId("…")`, `ISODate("…")`, `new Date("…")`,
//! `NumberLong(…)`, `NumberInt(…)`, `NumberDecimal("…")`, trailing commas.
//!
//! [`render`] writes the shell's style back, which [`parse`] reads: numbers
//! keep their BSON type through an edit (`NumberLong(5)` stays a long, `5.0`
//! a double), `ObjectId("…")` and `ISODate("…")` are readable; anything
//! else is relaxed Extended JSON.

use mongodb::bson::{self, Bson, Document};

/// Reads a document.
pub fn parse(text: &str) -> Result<Document, String> {
    match parse_value(text)? {
        Bson::Document(document) => Ok(document),
        other => Err(format!("a document {{…}} was expected, not {}", kind(&other))),
    }
}

/// Reads any value (an array for `aggregate`, say).
pub fn parse_value(text: &str) -> Result<Bson, String> {
    let mut parser = Parser {
        chars: text.chars().collect(),
        at: 0,
    };
    parser.space();
    let value = parser.value()?;
    parser.space();
    if parser.at < parser.chars.len() {
        return Err(parser.error("nothing more was expected"));
    }
    Ok(value)
}

fn kind(value: &Bson) -> &'static str {
    match value {
        Bson::Array(_) => "an array",
        Bson::String(_) => "a string",
        Bson::Document(_) => "a document",
        _ => "a value",
    }
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

/// The keys of Extended JSON's wrappers: an object made of them is a value.
const WRAPPERS: &[&str] = &[
    "$oid",
    "$date",
    "$numberLong",
    "$numberInt",
    "$numberDouble",
    "$numberDecimal",
    "$binary",
    "$uuid",
    "$regularExpression",
    "$timestamp",
    "$symbol",
    "$code",
    "$minKey",
    "$maxKey",
    "$undefined",
    "$dbPointer",
];

impl Parser {
    fn error(&self, what: &str) -> String {
        let line = self.chars[..self.at.min(self.chars.len())].iter().filter(|c| **c == '\n').count() + 1;
        format!("{what} (line {line}, character {})", self.at + 1)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn space(&mut self) {
        loop {
            while self.peek().is_some_and(char::is_whitespace) {
                self.at += 1;
            }
            // Comments, as in the shell.
            if self.peek() == Some('/') && self.chars.get(self.at + 1) == Some(&'/') {
                while self.peek().is_some_and(|c| c != '\n') {
                    self.at += 1;
                }
                continue;
            }
            break;
        }
    }

    fn eat(&mut self, wanted: char) -> Result<(), String> {
        self.space();
        if self.peek() == Some(wanted) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.error(&format!("`{wanted}` was expected")))
        }
    }

    fn value(&mut self) -> Result<Bson, String> {
        self.space();
        match self.peek() {
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"' | '\'') => Ok(Bson::String(self.string()?)),
            Some(c) if c == '-' || c == '+' || c.is_ascii_digit() || c == '.' => self.number(),
            Some(c) if c.is_alphabetic() || c == '_' || c == '$' => self.word(),
            Some(c) => Err(self.error(&format!("unexpected `{c}`"))),
            None => Err(self.error("the text ends too soon")),
        }
    }

    fn object(&mut self) -> Result<Bson, String> {
        self.eat('{')?;
        let mut document = Document::new();
        loop {
            self.space();
            if self.peek() == Some('}') {
                self.at += 1;
                break;
            }
            let key = match self.peek() {
                Some('"' | '\'') => self.string()?,
                _ => self.bare()?,
            };
            self.eat(':')?;
            let value = self.value()?;
            document.insert(key, value);
            self.space();
            match self.peek() {
                Some(',') => self.at += 1,
                Some('}') => {}
                _ => return Err(self.error("`,` or `}` was expected")),
            }
        }
        // An Extended JSON wrapper is a value of its own.
        if !document.is_empty() && document.keys().all(|key| WRAPPERS.contains(&key.as_str())) {
            let json = Bson::Document(document.clone()).into_relaxed_extjson();
            return Bson::try_from(json).map_err(|error| self.error(&format!("Extended JSON: {error}")));
        }
        Ok(Bson::Document(document))
    }

    fn array(&mut self) -> Result<Bson, String> {
        self.eat('[')?;
        let mut items = Vec::new();
        loop {
            self.space();
            if self.peek() == Some(']') {
                self.at += 1;
                break;
            }
            items.push(self.value()?);
            self.space();
            match self.peek() {
                Some(',') => self.at += 1,
                Some(']') => {}
                _ => return Err(self.error("`,` or `]` was expected")),
            }
        }
        Ok(Bson::Array(items))
    }

    fn string(&mut self) -> Result<String, String> {
        let quote = self.peek().ok_or_else(|| self.error("a string was expected"))?;
        self.at += 1;
        let mut out = String::new();
        loop {
            let c = self.peek().ok_or_else(|| self.error("a string is not closed"))?;
            self.at += 1;
            match c {
                c if c == quote => return Ok(out),
                '\\' => {
                    let escaped = self.peek().ok_or_else(|| self.error("a string is not closed"))?;
                    self.at += 1;
                    match escaped {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        '0' => out.push('\0'),
                        'u' => {
                            let hex: String = self.chars.get(self.at..self.at + 4).unwrap_or_default().iter().collect();
                            let code = u32::from_str_radix(&hex, 16).map_err(|_| self.error("bad \\u escape"))?;
                            self.at += 4;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        other => out.push(other),
                    }
                }
                c => out.push(c),
            }
        }
    }

    fn bare(&mut self) -> Result<String, String> {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$' || c == '.')
        {
            self.at += 1;
        }
        if start == self.at {
            return Err(self.error("a key was expected"));
        }
        Ok(self.chars[start..self.at].iter().collect())
    }

    fn number(&mut self) -> Result<Bson, String> {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
        {
            self.at += 1;
        }
        let text: String = self.chars[start..self.at].iter().collect();
        number(&text).ok_or_else(|| self.error(&format!("not a number: {text}")))
    }

    /// `true`, `null`, `ObjectId("…")`, `new Date(…)`…
    fn word(&mut self) -> Result<Bson, String> {
        let mut word = self.bare()?;
        if word == "new" {
            self.space();
            word = self.bare()?;
        }
        match word.as_str() {
            "true" => return Ok(Bson::Boolean(true)),
            "false" => return Ok(Bson::Boolean(false)),
            "null" => return Ok(Bson::Null),
            "undefined" => return Ok(Bson::Undefined),
            "Infinity" => return Ok(Bson::Double(f64::INFINITY)),
            "NaN" => return Ok(Bson::Double(f64::NAN)),
            _ => {}
        }
        self.eat('(')?;
        self.space();
        let argument = if self.peek() == Some(')') { None } else { Some(self.value()?) };
        self.eat(')')?;
        let text = |value: &Option<Bson>| -> Option<String> {
            match value {
                Some(Bson::String(text)) => Some(text.clone()),
                Some(Bson::Int32(n)) => Some(n.to_string()),
                Some(Bson::Int64(n)) => Some(n.to_string()),
                Some(Bson::Double(n)) => Some(n.to_string()),
                _ => None,
            }
        };
        let bad = |this: &Self| this.error(&format!("{word}(…) has a bad argument"));
        match word.as_str() {
            "ObjectId" => match &argument {
                None => Ok(Bson::ObjectId(bson::oid::ObjectId::new())),
                Some(_) => {
                    let hex = text(&argument).ok_or_else(|| bad(self))?;
                    bson::oid::ObjectId::parse_str(hex.trim()).map(Bson::ObjectId).map_err(|_| bad(self))
                }
            },
            "ISODate" | "Date" => match &argument {
                None => Ok(Bson::DateTime(bson::DateTime::now())),
                Some(Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_)) => {
                    let millis: f64 = text(&argument).and_then(|t| t.parse().ok()).ok_or_else(|| bad(self))?;
                    Ok(Bson::DateTime(bson::DateTime::from_millis(millis as i64)))
                }
                Some(_) => {
                    let when = text(&argument).ok_or_else(|| bad(self))?;
                    bson::DateTime::parse_rfc3339_str(when.trim())
                        .map(Bson::DateTime)
                        .map_err(|_| bad(self))
                }
            },
            "NumberLong" => text(&argument)
                .and_then(|t| t.trim().parse::<i64>().ok())
                .map(Bson::Int64)
                .ok_or_else(|| bad(self)),
            "NumberInt" => text(&argument)
                .and_then(|t| t.trim().parse::<i32>().ok())
                .map(Bson::Int32)
                .ok_or_else(|| bad(self)),
            "NumberDecimal" => text(&argument)
                .and_then(|t| t.trim().parse::<bson::Decimal128>().ok())
                .map(Bson::Decimal128)
                .ok_or_else(|| bad(self)),
            other => Err(self.error(&format!("unknown {other}(…)"))),
        }
    }
}

/// An integer becomes a 32-bit int when it fits, else a 64-bit one; a
/// number with a point or an exponent, a double.
fn number(text: &str) -> Option<Bson> {
    if !text.contains(['.', 'e', 'E']) {
        let value: i64 = text.trim_start_matches('+').parse().ok()?;
        return Some(match i32::try_from(value) {
            Ok(small) => Bson::Int32(small),
            Err(_) => Bson::Int64(value),
        });
    }
    text.parse::<f64>().ok().map(Bson::Double)
}

/// Writes a value in the shell's style, on one line or indented.
pub fn render(value: &Bson, pretty: bool) -> String {
    let mut out = String::new();
    write(value, pretty, 0, &mut out);
    out
}

/// A document, indented: how documents are shown and edited.
pub fn render_document(document: &Document) -> String {
    render(&Bson::Document(document.clone()), true)
}

fn write(value: &Bson, pretty: bool, depth: usize, out: &mut String) {
    let indent = |depth: usize| "  ".repeat(depth);
    match value {
        Bson::Document(document) => {
            if document.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (index, (key, value)) in document.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    out.push_str(&indent(depth + 1));
                } else if index > 0 {
                    out.push(' ');
                }
                out.push_str(&serde_json::Value::String(key.clone()).to_string());
                out.push_str(": ");
                write(value, pretty, depth + 1, out);
            }
            if pretty {
                out.push('\n');
                out.push_str(&indent(depth));
            }
            out.push('}');
        }
        Bson::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            // Short arrays of plain values stay on one line.
            let flat = !pretty || items.iter().all(|item| !matches!(item, Bson::Document(_) | Bson::Array(_)));
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                if flat {
                    if index > 0 {
                        out.push(' ');
                    }
                } else {
                    out.push('\n');
                    out.push_str(&indent(depth + 1));
                }
                write(item, pretty, depth + 1, out);
            }
            if !flat {
                out.push('\n');
                out.push_str(&indent(depth));
            }
            out.push(']');
        }
        Bson::ObjectId(id) => out.push_str(&format!("ObjectId(\"{id}\")")),
        Bson::DateTime(when) => match when.try_to_rfc3339_string() {
            Ok(text) => out.push_str(&format!("ISODate(\"{text}\")")),
            Err(_) => out.push_str(&format!("new Date({})", when.timestamp_millis())),
        },
        Bson::Int64(value) => out.push_str(&format!("NumberLong({value})")),
        Bson::Decimal128(value) => out.push_str(&format!("NumberDecimal(\"{value}\")")),
        Bson::Double(value) if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 => {
            out.push_str(&format!("{value:.1}"));
        }
        other => out.push_str(&other.clone().into_relaxed_extjson().to_string()),
    }
}

/// A value for a cell of a grid: strings as they are, the rest rendered.
pub fn cell(value: &Bson) -> String {
    match value {
        Bson::String(text) => text.clone(),
        other => render(other, false),
    }
}

/// A value's BSON type, as `$type` names it.
pub fn type_name(value: &Bson) -> &'static str {
    match value {
        Bson::Double(_) => "double",
        Bson::String(_) => "string",
        Bson::Document(_) => "object",
        Bson::Array(_) => "array",
        Bson::Binary(_) => "binData",
        Bson::Undefined => "undefined",
        Bson::ObjectId(_) => "objectId",
        Bson::Boolean(_) => "bool",
        Bson::DateTime(_) => "date",
        Bson::Null => "null",
        Bson::RegularExpression(_) => "regex",
        Bson::JavaScriptCode(_) | Bson::JavaScriptCodeWithScope(_) => "javascript",
        Bson::Int32(_) => "int",
        Bson::Timestamp(_) => "timestamp",
        Bson::Int64(_) => "long",
        Bson::Decimal128(_) => "decimal",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_style_reads_in_order() {
        let document = parse(
            "{ createIndexes: 'orders', indexes: [{key: {client: 1, at: -1}, name: \"by_client\", unique: true,},], }",
        )
        .unwrap();
        let keys: Vec<&String> = document.keys().collect();
        assert_eq!(keys, vec!["createIndexes", "indexes"], "the command's name first");
        let index = document.get_array("indexes").unwrap()[0].as_document().unwrap();
        let fields: Vec<&String> = index.get_document("key").unwrap().keys().collect();
        assert_eq!(fields, vec!["client", "at"]);
        assert_eq!(index.get_document("key").unwrap().get_i32("at").unwrap(), -1);
    }

    #[test]
    fn helpers_and_extended_json() {
        let document = parse(
            r#"{_id: ObjectId("65a1b2c3d4e5f60718293a4b"), at: ISODate("2024-01-31T10:00:00Z"),
               n: NumberLong(5), big: 3000000000, f: 1.5, d: NumberDecimal("1.10"),
               ej: {"$oid": "65a1b2c3d4e5f60718293a4b"}, when: {"$date": "2024-01-31T10:00:00Z"},
               q: {age: {$gt: 30}}, s: 'it\'s', nothing: null}"#,
        )
        .unwrap();
        assert!(matches!(document.get("_id"), Some(Bson::ObjectId(_))));
        assert!(matches!(document.get("at"), Some(Bson::DateTime(_))));
        assert_eq!(document.get("n"), Some(&Bson::Int64(5)));
        assert_eq!(document.get("big"), Some(&Bson::Int64(3_000_000_000)));
        assert_eq!(document.get("f"), Some(&Bson::Double(1.5)));
        assert!(matches!(document.get("d"), Some(Bson::Decimal128(_))));
        assert_eq!(document.get("ej"), document.get("_id"), "Extended JSON reads the same");
        assert_eq!(document.get("when"), document.get("at"));
        assert_eq!(
            document.get_document("q").unwrap().get_document("age").unwrap().get_i32("$gt").unwrap(),
            30,
            "operators are not wrappers"
        );
        assert_eq!(document.get_str("s").unwrap(), "it's");
        assert_eq!(document.get("nothing"), Some(&Bson::Null));
    }

    #[test]
    fn rendering_reads_back_the_same() {
        let original = parse(
            r#"{_id: ObjectId("65a1b2c3d4e5f60718293a4b"), n: NumberLong(5), i: 5, f: 5.0, at: ISODate("2024-01-31T10:00:00Z"),
               tags: ["a", "b"], nested: {x: [{y: 1}]}, d: NumberDecimal("1.10"), bin: {"$binary": {"base64": "AQI=", "subType": "00"}}}"#,
        )
        .unwrap();
        for pretty in [true, false] {
            let text = render(&Bson::Document(original.clone()), pretty);
            assert_eq!(parse(&text).unwrap(), original, "{text}");
        }
        assert_eq!(cell(&Bson::String("plain".to_owned())), "plain");
        assert_eq!(cell(&Bson::Int64(5)), "NumberLong(5)");
        assert_eq!(render(&Bson::Double(5.0), false), "5.0");
    }

    #[test]
    fn mistakes_say_where() {
        let error = parse("{a: 1,\n b: }").unwrap_err();
        assert!(error.contains("line 2"), "{error}");
        assert!(parse("[1, 2]").is_err(), "not a document");
        assert!(parse("{a: ObjectId('nothex')}").is_err());
        assert!(parse("{a: 1} trailing").is_err());
        assert!(parse_value("[{$match: {}}, {$limit: 5}]").unwrap().as_array().unwrap().len() == 2);
    }
}
