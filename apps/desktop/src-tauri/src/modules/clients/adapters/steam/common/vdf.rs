//! Steam's text KeyValues (VDF/ACF). [`parse`] and [`write`] keep the whole
//! structure; [`field`], [`number`] and [`library_folder_paths`] are flat
//! scans for single values of appmanifests and `libraryfolders.vdf`.
use std::path::PathBuf;

/// At most this many library folders are read from one `libraryfolders.vdf`.
const LIBRARY_FOLDER_LIMIT: usize = 16;

/// The value of the first `"key" "value"` pair for `key`.
pub fn field(content: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut rest = content;
    while let Some(at) = rest.find(&needle) {
        rest = &rest[at + needle.len()..];
        let value = rest.trim_start();
        if value.len() == rest.len() {
            continue;
        }
        if let Some(value) = value.strip_prefix('"') {
            return value.find('"').map(|end| value[..end].to_string());
        }
    }
    None
}

/// [`field`] as a number; 0 when missing or not a number.
pub fn number(content: &str, key: &str) -> u64 {
    field(content, key)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

/// The `"path"` of each library in a `libraryfolders.vdf` (at most 16).
pub fn library_folder_paths(content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut rest = content;
    while let Some(start) = rest.find("\"path\"") {
        rest = &rest[start + "\"path\"".len()..];
        let Some(open) = rest.find('"') else {
            break;
        };
        rest = &rest[open + 1..];
        let Some(close) = rest.find('"') else {
            break;
        };
        let path = rest[..close].replace("\\\\", "\\");
        if !path.is_empty() && path.len() <= 4096 && !path.contains('\0') {
            paths.push(PathBuf::from(path));
        }
        rest = &rest[close + 1..];
        if paths.len() >= LIBRARY_FOLDER_LIMIT {
            break;
        }
    }
    paths
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Object(Vec<(String, Value)>),
}

pub fn parse(input: &str) -> Result<Vec<(String, Value)>, String> {
    if input.len() > 262144 {
        return Err("Steam library configuration is too large".into());
    }
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        let token = match c {
            c if c.is_whitespace() => continue,
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
                continue;
            }
            '{' | '}' => (c, String::new()),
            '"' => {
                let mut text = String::new();
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('\\' | '"')) => text.push(c),
                            _ => return Err("Invalid Steam library escape".into()),
                        },
                        Some(c) if !c.is_control() => text.push(c),
                        _ => return Err("Invalid Steam library string".into()),
                    }
                }
                ('s', text)
            }
            _ => return Err("Invalid Steam library configuration".into()),
        };
        tokens.push(token);
        if tokens.len() > 16384 {
            return Err("Too many Steam library fields".into());
        }
    }
    fn object(
        tokens: &[(char, String)],
        at: &mut usize,
        depth: usize,
    ) -> Result<Vec<(String, Value)>, String> {
        if depth > 8 {
            return Err("Steam library configuration is too deeply nested".into());
        }
        let mut fields = Vec::new();
        while *at < tokens.len() {
            if tokens[*at].0 == '}' {
                if depth == 0 {
                    return Err("Unexpected Steam library closing brace".into());
                }
                *at += 1;
                return Ok(fields);
            }
            let (kind, key) = &tokens[*at];
            if *kind != 's' {
                return Err("Missing Steam library field name".into());
            }
            *at += 1;
            let value = match tokens.get(*at) {
                Some(('s', value)) => {
                    *at += 1;
                    Value::Text(value.clone())
                }
                Some(('{', _)) => {
                    *at += 1;
                    Value::Object(object(tokens, at, depth + 1)?)
                }
                _ => return Err("Missing Steam library field value".into()),
            };
            fields.push((key.clone(), value));
        }
        if depth > 0 {
            return Err("Unclosed Steam library configuration".into());
        }
        Ok(fields)
    }
    object(&tokens, &mut 0, 0)
}

pub fn write(fields: &[(String, Value)]) -> String {
    fn quoted(value: &str) -> String {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    }
    let mut output = String::new();
    for (key, value) in fields {
        output.push_str(&quoted(key));
        match value {
            Value::Text(text) => {
                output.push(' ');
                output.push_str(&quoted(text));
                output.push('\n');
            }
            Value::Object(fields) => {
                output.push_str("\n{\n");
                output.push_str(&write(fields));
                output.push_str("}\n");
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"570\"\n\t\"name\"\t\t\"Dota 2\"\n\t\"BytesToDownload\"\t\t\"0\"\n\t\"SizeOnDisk\"\t\t\"25000\"\n}\n";

    #[test]
    fn reads_flat_fields_and_numbers() {
        assert_eq!(field(MANIFEST, "appid").as_deref(), Some("570"));
        assert_eq!(field(MANIFEST, "name").as_deref(), Some("Dota 2"));
        assert!(field(MANIFEST, "missing").is_none());
        assert!(field(MANIFEST, "AppState").is_none());
        assert_eq!(number(MANIFEST, "SizeOnDisk"), 25000);
        assert_eq!(number(MANIFEST, "name"), 0);
    }

    #[test]
    fn reads_library_folder_paths_with_escapes_and_a_cap() {
        let vdf =
            r#""libraryfolders" { "0" { "path" "C:\\Steam" } "1" { "path" "/Volumes/Games" } }"#;
        assert_eq!(
            library_folder_paths(vdf),
            vec![PathBuf::from("C:\\Steam"), PathBuf::from("/Volumes/Games")]
        );
        let many = "\"path\" \"/x\" ".repeat(40);
        assert_eq!(library_folder_paths(&many).len(), LIBRARY_FOLDER_LIMIT);
    }

    #[test]
    fn roundtrips_escaped_paths_and_keeps_unknown_fields() {
        let input = r#""libraryfolders" { "0" { "path" "C:\\Steam" "unknown" "keep" } }"#;
        let parsed = parse(input).unwrap();
        assert_eq!(parse(&write(&parsed)), Ok(parsed));
        for bad in [r#""a" { "b" "c""#, r#""a" "bad\q""#, r#""a" }"#] {
            assert!(parse(bad).is_err());
        }
        assert!(parse(&"x".repeat(262145)).is_err());
    }
}
