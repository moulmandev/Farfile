//! Colours of the query editor: SQL keywords, strings, numbers, comments;
//! for MongoDB, the shell's documents (keys, strings, numbers, operators).
//! A small tokenizer: the editor shows what was typed, as it was typed.

/// What a stretch of text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Plain,
    Keyword,
    Text,
    Number,
    Comment,
    /// MongoDB: `$gt`, `$set`…; SQL: an identifier in quotes or backticks.
    Name,
}

const KEYWORDS: &[&str] = &[
    "ADD",
    "ALL",
    "ALTER",
    "AND",
    "AS",
    "ASC",
    "AUTO_INCREMENT",
    "BEGIN",
    "BETWEEN",
    "BY",
    "CASCADE",
    "CASE",
    "CHECK",
    "COLUMN",
    "COMMIT",
    "CONSTRAINT",
    "CREATE",
    "CROSS",
    "DATABASE",
    "DEFAULT",
    "DELETE",
    "DESC",
    "DISTINCT",
    "DROP",
    "ELSE",
    "END",
    "EXISTS",
    "EXPLAIN",
    "FALSE",
    "FOREIGN",
    "FROM",
    "FULL",
    "GRANT",
    "GROUP",
    "HAVING",
    "IF",
    "IN",
    "INDEX",
    "INNER",
    "INSERT",
    "INTO",
    "IS",
    "JOIN",
    "KEY",
    "LEFT",
    "LIKE",
    "LIMIT",
    "NOT",
    "NULL",
    "OFFSET",
    "ON",
    "OR",
    "ORDER",
    "OUTER",
    "PRIMARY",
    "REFERENCES",
    "RENAME",
    "RETURNING",
    "REVOKE",
    "RIGHT",
    "ROLLBACK",
    "SCHEMA",
    "SELECT",
    "SET",
    "SHOW",
    "TABLE",
    "THEN",
    "TO",
    "TRUE",
    "TRUNCATE",
    "UNION",
    "UNIQUE",
    "UPDATE",
    "USE",
    "USER",
    "USING",
    "VALUES",
    "VIEW",
    "WHEN",
    "WHERE",
    "WITH",
];

/// Cuts `text` into stretches, each with what it is. `sql` false reads the
/// MongoDB shell's style.
pub fn tokens(text: &str, sql: bool) -> Vec<(std::ops::Range<usize>, Token)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    let mut plain_from = 0;
    let push = |out: &mut Vec<(std::ops::Range<usize>, Token)>, range: std::ops::Range<usize>, token: Token| {
        if !range.is_empty() {
            out.push((range, token));
        }
    };
    while at < bytes.len() {
        let c = bytes[at];
        let start = at;
        let token = if (sql && c == b'-' && bytes.get(at + 1) == Some(&b'-'))
            || (c == b'/' && bytes.get(at + 1) == Some(&b'/'))
            || (sql && c == b'#')
        {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
            Some(Token::Comment)
        } else if c == b'/' && bytes.get(at + 1) == Some(&b'*') {
            at += 2;
            while at < bytes.len() && !(bytes[at] == b'*' && bytes.get(at + 1) == Some(&b'/')) {
                at += 1;
            }
            at = (at + 2).min(bytes.len());
            Some(Token::Comment)
        } else if c == b'\'' || c == b'"' || c == b'`' {
            at += 1;
            while at < bytes.len() && bytes[at] != c {
                // A backslash escapes the next character (MySQL, the shell);
                // a doubled quote is one quote (SQL).
                if bytes[at] == b'\\' {
                    at += 1;
                }
                at += 1;
            }
            at = (at + 1).min(bytes.len());
            Some(if sql && c != b'\'' { Token::Name } else { Token::Text })
        } else if c.is_ascii_digit() && (start == 0 || !is_word(bytes[start - 1])) {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'.') {
                at += 1;
            }
            Some(Token::Number)
        } else if is_word(c) || c == b'$' {
            at += 1;
            while at < bytes.len() && is_word(bytes[at]) {
                at += 1;
            }
            let word = &text[start..at];
            if c == b'$' {
                Some(Token::Name)
            } else if (sql && KEYWORDS.iter().any(|keyword| keyword.eq_ignore_ascii_case(word)))
                || (!sql && matches!(word, "true" | "false" | "null" | "db"))
            {
                Some(Token::Keyword)
            } else {
                None
            }
        } else {
            at += c.len_utf8_from_first_byte();
            None
        };
        if let Some(token) = token {
            push(&mut out, plain_from..start, Token::Plain);
            push(&mut out, start..at, token);
            plain_from = at;
        }
    }
    push(&mut out, plain_from..bytes.len(), Token::Plain);
    out
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

trait Utf8Len {
    fn len_utf8_from_first_byte(self) -> usize;
}

impl Utf8Len for u8 {
    /// The length of a UTF-8 character from its first byte: tokens never
    /// cut one in two.
    fn len_utf8_from_first_byte(self) -> usize {
        match self {
            0x00..=0x7f => 1,
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xff => 4,
            _ => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, sql: bool) -> Vec<(&str, Token)> {
        tokens(text, sql)
            .into_iter()
            .map(|(range, token)| (&text[range], token))
            .collect()
    }

    #[test]
    fn sql_reads_in_colours() {
        let read = kinds("select `name`, 'it''s' -- é\nFROM t WHERE id > 42", true);
        assert!(read.contains(&("select", Token::Keyword)));
        assert!(read.contains(&("`name`", Token::Name)));
        assert!(read.contains(&("'it'", Token::Text)) || read.contains(&("'it''s'", Token::Text)));
        assert!(read.contains(&("-- é", Token::Comment)));
        assert!(read.contains(&("42", Token::Number)));
        // Every byte is covered, in order.
        let text = "SELECT 'é' FROM ünïcode";
        let joined: String = tokens(text, true).into_iter().map(|(range, _)| &text[range]).collect();
        assert_eq!(joined, text);
    }

    #[test]
    fn the_shell_reads_in_colours() {
        let read = kinds("db.users.find({age: {$gt: 30}, name: \"Zoé\"})", false);
        assert!(read.contains(&("db", Token::Keyword)));
        assert!(read.contains(&("$gt", Token::Name)));
        assert!(read.contains(&("30", Token::Number)));
        assert!(read.contains(&("\"Zoé\"", Token::Text)));
    }
}
