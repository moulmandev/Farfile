//! Apple's property lists, as macOS applications save their settings (and
//! TablePlus on Windows too): the XML form and the binary one (`bplist00`).

#[derive(Clone, Debug, PartialEq)]
pub enum Plist {
    Dict(Vec<(String, Plist)>),
    Array(Vec<Plist>),
    Text(String),
    Integer(i64),
    Real(f64),
    Bool(bool),
    /// Dates, data and the rest: nothing a connection needs.
    Other,
}

impl Plist {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"bplist00") {
            return Binary::new(bytes)?.top();
        }
        let text = String::from_utf8_lossy(bytes);
        let text = text.trim_start_matches('\u{feff}');
        // Property lists start with their DOCTYPE.
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let document = roxmltree::Document::parse_with_options(text, options).ok()?;
        let root = document.root_element();
        let top = if root.has_tag_name("plist") {
            root.children().find(roxmltree::Node::is_element)?
        } else {
            root
        };
        Some(xml(top, 0))
    }

    pub fn get(&self, key: &str) -> Option<&Plist> {
        match self {
            Self::Dict(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The value as text: numbers and booleans included (`1`, `0`).
    pub fn text(&self, key: &str) -> String {
        match self.get(key) {
            Some(Self::Text(text)) => text.trim().to_owned(),
            Some(Self::Integer(number)) => number.to_string(),
            Some(Self::Real(number)) => number.to_string(),
            Some(Self::Bool(flag)) => u8::from(*flag).to_string(),
            _ => String::new(),
        }
    }

    /// True, 1, or "1"/"true".
    pub fn flag(&self, key: &str) -> bool {
        matches!(self.text(key).to_ascii_lowercase().as_str(), "1" | "true" | "yes")
    }

    pub fn items(&self) -> &[Plist] {
        match self {
            Self::Array(items) => items,
            _ => &[],
        }
    }
}

fn xml(node: roxmltree::Node<'_, '_>, depth: usize) -> Plist {
    if depth > 64 {
        return Plist::Other;
    }
    let text = || node.text().unwrap_or("").to_owned();
    match node.tag_name().name() {
        "dict" => {
            let mut entries = Vec::new();
            let mut children = node.children().filter(roxmltree::Node::is_element);
            while let (Some(key), Some(value)) = (children.next(), children.next()) {
                entries.push((key.text().unwrap_or("").to_owned(), xml(value, depth + 1)));
            }
            Plist::Dict(entries)
        }
        "array" => Plist::Array(
            node.children()
                .filter(roxmltree::Node::is_element)
                .map(|child| xml(child, depth + 1))
                .collect(),
        ),
        "string" => Plist::Text(text()),
        "integer" => text().trim().parse().map_or(Plist::Other, Plist::Integer),
        "real" => text().trim().parse().map_or(Plist::Other, Plist::Real),
        "true" => Plist::Bool(true),
        "false" => Plist::Bool(false),
        _ => Plist::Other,
    }
}

/// A binary property list: objects reached through a table of offsets,
/// described by the 32 bytes at the end.
struct Binary<'a> {
    bytes: &'a [u8],
    offsets: Vec<usize>,
    reference_size: usize,
    top: usize,
}

impl<'a> Binary<'a> {
    fn new(bytes: &'a [u8]) -> Option<Self> {
        let trailer = bytes.get(bytes.len().checked_sub(32)?..)?;
        let offset_size = usize::from(trailer[6]);
        let reference_size = usize::from(trailer[7]);
        let count = usize::try_from(be(&trailer[8..16])).ok()?;
        let top = usize::try_from(be(&trailer[16..24])).ok()?;
        let table = usize::try_from(be(&trailer[24..32])).ok()?;
        if offset_size == 0 || reference_size == 0 || count > bytes.len() {
            return None;
        }
        let offsets = (0..count)
            .map(|index| {
                let at = table.checked_add(index.checked_mul(offset_size)?)?;
                usize::try_from(be(bytes.get(at..at + offset_size)?)).ok()
            })
            .collect::<Option<Vec<usize>>>()?;
        Some(Self {
            bytes,
            offsets,
            reference_size,
            top,
        })
    }

    fn top(&self) -> Option<Plist> {
        self.object(self.top, 0)
    }

    fn object(&self, index: usize, depth: usize) -> Option<Plist> {
        if depth > 64 {
            return None;
        }
        let at = *self.offsets.get(index)?;
        let marker = *self.bytes.get(at)?;
        let (kind, info) = (marker >> 4, marker & 0x0f);
        // A count of 15 means the count follows, as an integer object.
        let (count, start) = if info == 0x0f && matches!(kind, 0x4 | 0x5 | 0x6 | 0xa | 0xd) {
            let size_marker = *self.bytes.get(at + 1)?;
            let size = 1usize << (size_marker & 0x0f);
            (usize::try_from(be(self.bytes.get(at + 2..at + 2 + size)?)).ok()?, at + 2 + size)
        } else {
            (usize::from(info), at + 1)
        };
        let slice = |length: usize| self.bytes.get(start..start.checked_add(length)?);
        Some(match kind {
            0x0 => match info {
                0x08 => Plist::Bool(false),
                0x09 => Plist::Bool(true),
                _ => Plist::Other,
            },
            0x1 => {
                let bytes = slice(1 << info)?;
                // 16-byte integers: the low eight bytes.
                Plist::Integer(be(&bytes[bytes.len().saturating_sub(8)..]) as i64)
            }
            0x2 => match info {
                2 => Plist::Real(f64::from(f32::from_be_bytes(slice(4)?.try_into().ok()?))),
                3 => Plist::Real(f64::from_be_bytes(slice(8)?.try_into().ok()?)),
                _ => Plist::Other,
            },
            0x5 => Plist::Text(slice(count)?.iter().map(|&byte| char::from(byte)).collect()),
            0x6 => {
                let units: Vec<u16> = slice(count.checked_mul(2)?)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_be_bytes(*pair))
                    .collect();
                Plist::Text(String::from_utf16_lossy(&units))
            }
            0xa => Plist::Array(
                (0..count)
                    .map(|item| self.object(self.reference(start, item)?, depth + 1))
                    .collect::<Option<Vec<_>>>()?,
            ),
            0xd => {
                let mut entries = Vec::with_capacity(count);
                for item in 0..count {
                    let key = match self.object(self.reference(start, item)?, depth + 1)? {
                        Plist::Text(key) => key,
                        _ => continue,
                    };
                    let value = self.object(self.reference(start, count + item)?, depth + 1)?;
                    entries.push((key, value));
                }
                Plist::Dict(entries)
            }
            _ => Plist::Other,
        })
    }

    /// The object the `item`-th reference from `start` points to.
    fn reference(&self, start: usize, item: usize) -> Option<usize> {
        let at = start.checked_add(item.checked_mul(self.reference_size)?)?;
        usize::try_from(be(self.bytes.get(at..at + self.reference_size)?)).ok()
    }
}

/// Big-endian, up to eight bytes.
fn be(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |value, byte| (value << 8) | u64::from(*byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `plistlib.dumps(…, fmt=FMT_BINARY)` of Python.
    const BINARY: &str = "62706c6973743030a101d802030405060708090a0b0c0d0e0f101354426c6f625e436f6e6e656374696f6e4e616d655c4461746162617365506f7274524944544c6f6e6755526174696f54546167735969734f7665725353484278796600500072006f0064002000e91115385263315f10147878787878787878787878787878787878787878233ff8000000000000a211125161516209080a1b202f3c3f444a4f595c696c6f868f9294960000000000000101000000000000001400000000000000000000000000000097";

    #[test]
    fn binary_lists_are_read() {
        let plist = Plist::parse(&crate::import::crypto::hex(BINARY).unwrap()).unwrap();
        let first = &plist.items()[0];
        assert_eq!(first.text("ConnectionName"), "Prod é");
        assert_eq!(first.text("DatabasePort"), "5432");
        assert!(first.flag("isOverSSH"));
        assert_eq!(first.text("Long"), "x".repeat(20));
        assert_eq!(first.get("Ratio"), Some(&Plist::Real(1.5)));
        assert_eq!(first.get("Tags").map(|tags| tags.items().len()), Some(2));
        assert_eq!(first.get("Blob"), Some(&Plist::Other));
        assert!(Plist::parse(b"bplist00 too short").is_none());
    }

    #[test]
    fn xml_lists_are_read() {
        let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><array><dict>
  <key>ID</key><string>c1</string><key>DatabasePort</key><integer>3306</integer>
  <key>isOverSSH</key><false/><key>When</key><date>2026-01-01T00:00:00Z</date>
</dict></array></plist>"#;
        let plist = Plist::parse(text.as_bytes()).unwrap();
        let first = &plist.items()[0];
        assert_eq!((first.text("ID"), first.text("DatabasePort")), ("c1".to_owned(), "3306".to_owned()));
        assert!(!first.flag("isOverSSH"));
        assert_eq!(first.get("When"), Some(&Plist::Other));
    }
}
