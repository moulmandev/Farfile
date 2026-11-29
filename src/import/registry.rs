//! A part of the Windows registry read as a tree, for the clients that keep
//! their connections there (HeidiSQL, Navicat). The same tree is built from
//! the files those clients write elsewhere, so one reader serves both.

/// A key: its values and the keys under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    pub values: Vec<(String, Value)>,
    pub keys: Vec<(String, Tree)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Number(u64),
}

impl Tree {
    fn value(&self, name: &str) -> Option<&Value> {
        self.values
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    pub fn has(&self, name: &str) -> bool {
        self.value(name).is_some()
    }

    /// The value as text, numbers included; empty when absent.
    pub fn text(&self, name: &str) -> String {
        match self.value(name) {
            Some(Value::Text(text)) => text.trim().to_owned(),
            Some(Value::Number(number)) => number.to_string(),
            None => String::new(),
        }
    }

    /// The value as a number, text holding one included.
    pub fn number(&self, name: &str) -> Option<u64> {
        match self.value(name)? {
            Value::Number(number) => Some(*number),
            Value::Text(text) => text.trim().parse().ok(),
        }
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        match self.value(name)? {
            Value::Text(text) if text.trim().eq_ignore_ascii_case("true") => Some(true),
            Value::Text(text) if text.trim().eq_ignore_ascii_case("false") => Some(false),
            _ => self.number(name).map(|number| number != 0),
        }
    }

    pub fn key(&self, name: &str) -> Option<&Tree> {
        self.keys
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, tree)| tree)
    }

    /// The key at `path` (`a\b\c`), made on the way.
    pub fn make(&mut self, path: &[&str]) -> &mut Tree {
        let Some((first, rest)) = path.split_first() else {
            return self;
        };
        let index = match self.keys.iter().position(|(key, _)| key.eq_ignore_ascii_case(first)) {
            Some(index) => index,
            None => {
                self.keys.push(((*first).to_owned(), Tree::default()));
                self.keys.len() - 1
            }
        };
        self.keys[index].1.make(rest)
    }

    pub fn set(&mut self, name: &str, value: Value) {
        match self.values.iter_mut().find(|(key, _)| key.eq_ignore_ascii_case(name)) {
            Some((_, old)) => *old = value,
            None => self.values.push((name.to_owned(), value)),
        }
    }

    /// A JSON object as a tree: objects are keys, the rest values (true and
    /// false as 1 and 0).
    pub fn from_json(json: &serde_json::Value) -> Self {
        let mut tree = Self::default();
        for (name, value) in json.as_object().into_iter().flatten() {
            match value {
                serde_json::Value::Object(_) => tree.keys.push((name.clone(), Self::from_json(value))),
                serde_json::Value::String(text) => tree.values.push((name.clone(), Value::Text(text.clone()))),
                serde_json::Value::Bool(flag) => tree.values.push((name.clone(), Value::Number(u64::from(*flag)))),
                serde_json::Value::Number(number) => {
                    if let Some(number) = number.as_u64() {
                        tree.values.push((name.clone(), Value::Number(number)));
                    }
                }
                _ => {}
            }
        }
        tree
    }
}

/// The key of `HKEY_CURRENT_USER` at `path` (`Software\HeidiSQL`). The keys
/// under a key are read only when `descend` says so for it, given its depth
/// (0 for the key at `path`) and its values. `None` when the key does not
/// exist, and always on other systems.
#[cfg(windows)]
pub fn read(path: &str, descend: &dyn Fn(usize, &Tree) -> bool) -> Option<Tree> {
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW};

    fn open(parent: HKEY, name: &str) -> Option<HKEY> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: `wide` is a NUL-terminated string living through the call,
        // and `key` is written only on success.
        let status = unsafe { RegOpenKeyExW(parent, wide.as_ptr(), 0, KEY_READ, &mut key) };
        (status == 0).then_some(key)
    }

    fn read_key(key: HKEY, depth: usize, descend: &dyn Fn(usize, &Tree) -> bool) -> Tree {
        let mut tree = Tree {
            values: values(key),
            keys: Vec::new(),
        };
        // Folders nest, but never this deep: a loop guard only.
        if depth < 16 && descend(depth, &tree) {
            for name in subkeys(key) {
                if let Some(child) = open(key, &name) {
                    let read = read_key(child, depth + 1, descend);
                    // SAFETY: `child` was opened above and is closed once.
                    unsafe { RegCloseKey(child) };
                    tree.keys.push((name, read));
                }
            }
        }
        tree
    }

    let key = open(HKEY_CURRENT_USER, path)?;
    let tree = read_key(key, 0, descend);
    // SAFETY: `key` was opened above and is closed once.
    unsafe { RegCloseKey(key) };
    Some(tree)
}

#[cfg(not(windows))]
pub fn read(_path: &str, _descend: &dyn Fn(usize, &Tree) -> bool) -> Option<Tree> {
    None
}

#[cfg(windows)]
fn subkeys(key: windows_sys::Win32::System::Registry::HKEY) -> Vec<String> {
    use windows_sys::Win32::System::Registry::RegEnumKeyExW;

    let mut names = Vec::new();
    // Key names are at most 255 characters.
    let mut buffer = [0u16; 256];
    for index in 0.. {
        let mut length = buffer.len() as u32;
        // SAFETY: the buffer and its length describe writable memory; the
        // optional arguments are null.
        let status = unsafe {
            RegEnumKeyExW(
                key,
                index,
                buffer.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status != 0 {
            break;
        }
        names.push(String::from_utf16_lossy(&buffer[..length as usize]));
    }
    names
}

#[cfg(windows)]
fn values(key: windows_sys::Win32::System::Registry::HKEY) -> Vec<(String, Value)> {
    use windows_sys::Win32::System::Registry::{
        REG_DWORD, REG_EXPAND_SZ, REG_QWORD, REG_SZ, RegEnumValueW, RegQueryInfoKeyW,
    };

    let (mut name_length, mut data_length) = (0u32, 0u32);
    // SAFETY: only the two lengths are asked for; the rest is null.
    let status = unsafe {
        RegQueryInfoKeyW(
            key,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut name_length,
            &mut data_length,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    let mut name = vec![0u16; name_length as usize + 1];
    let mut data = vec![0u8; data_length as usize + 2];
    let mut found = Vec::new();
    for index in 0.. {
        let mut name_used = name.len() as u32;
        let mut data_used = data.len() as u32;
        let mut kind = 0u32;
        // SAFETY: both buffers and their lengths describe writable memory.
        let status = unsafe {
            RegEnumValueW(
                key,
                index,
                name.as_mut_ptr(),
                &mut name_used,
                std::ptr::null(),
                &mut kind,
                data.as_mut_ptr(),
                &mut data_used,
            )
        };
        if status != 0 {
            break;
        }
        let bytes = &data[..data_used as usize];
        let value = match kind {
            REG_SZ | REG_EXPAND_SZ => {
                let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
                let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
                Value::Text(String::from_utf16_lossy(&units[..end]))
            }
            REG_DWORD if bytes.len() >= 4 => Value::Number(u64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))),
            REG_QWORD if bytes.len() >= 8 => {
                let mut eight = [0u8; 8];
                eight.copy_from_slice(&bytes[..8]);
                Value::Number(u64::from_le_bytes(eight))
            }
            _ => continue,
        };
        found.push((String::from_utf16_lossy(&name[..name_used as usize]), value));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_are_read_leniently() {
        let mut tree = Tree::default();
        tree.make(&["Servers", "Prod"]).set("Port", Value::Text(" 3307 ".into()));
        tree.make(&["servers", "Prod"]).set("SSL", Value::Number(1));
        let prod = tree.key("SERVERS").and_then(|servers| servers.key("prod")).unwrap();
        assert_eq!((prod.number("port"), prod.text("Port"), prod.flag("ssl")), (Some(3307), "3307".into(), Some(true)));
        assert!(!prod.has("Host") && prod.text("Host").is_empty());

        let json: serde_json::Value = serde_json::from_str(r#"{"Servers":{"a":{"Folder":true,"b":{"Port":"5432","NetType":8}}}}"#).unwrap();
        let tree = Tree::from_json(&json);
        let folder = tree.key("Servers").unwrap().key("a").unwrap();
        assert_eq!(folder.flag("Folder"), Some(true));
        assert_eq!(folder.key("b").unwrap().number("NetType"), Some(8));
    }

    /// Reading the registry itself: a key every Windows has.
    #[cfg(windows)]
    #[test]
    fn the_registry_is_read() {
        let tree = read(r"Control Panel\Desktop", &|depth, _| depth == 0).expect("the key exists");
        assert!(!tree.values.is_empty());
        assert!(read(r"Software\No such key here, surely", &|_, _| true).is_none());
    }
}
