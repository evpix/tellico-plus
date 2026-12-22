// SPDX-License-Identifier: GPL-2.0-or-later
//! Small utilities shared across the app — ports of
//! src/utils/string_utils.cpp, objvalue.cpp, tellico_utils.cpp.

/// objValue() — render a JSON value as a Tellico field value string:
/// strings as-is, numbers without trailing .0, arrays joined with "; ",
/// like Tellico::objValue.
#[allow(dead_code)]
pub fn obj_value(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(f) = n.as_f64() {
                // integers without a fraction print without ".0"
                if f.fract() == 0.0 && f.abs() < 1e15 {
                    format!("{}", f as i64)
                } else {
                    format!("{}", f)
                }
            } else {
                String::new()
            }
        }
        serde_json::Value::Array(arr) => {
            let l: Vec<String> = arr
                .iter()
                .map(obj_value)
                .filter(|s| !s.is_empty())
                .collect();
            l.join("; ")
        }
        _ => String::new(),
    }
}

#[allow(dead_code)]
/// Walk a JSON object path like objValue(obj, "a", "b") in the C++ code.
pub fn obj_path(v: &serde_json::Value, path: &[&str]) -> String {
    let mut cur = v;
    for key in path {
        match cur.get(key) {
            Some(next) => cur = next,
            None => return String::new(),
        }
    }
    obj_value(cur)
}

#[allow(dead_code)]
/// Simplified whitespace, like QString::simplified.
pub fn simplify(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
#[allow(dead_code)]

/// Capitalize the first letter of each word (used by fetch results).
pub fn capitalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut up = true;
    for c in s.chars() {
        if c.is_whitespace() {
            up = true;
            out.push(c);
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn obj_values() {
        assert_eq!(obj_value(&json!("hello")), "hello");
        assert_eq!(obj_value(&json!(42)), "42");
        assert_eq!(obj_value(&json!(3.5)), "3.5");
        assert_eq!(obj_value(&json!(3.0)), "3");
        assert_eq!(obj_value(&json!(["a", "b"])), "a; b");
        assert_eq!(obj_value(&json!(null)), "");
    }

    #[test]
    fn obj_paths() {
        let v = json!({"a": {"b": ["x", "y"]}});
        assert_eq!(obj_path(&v, &["a", "b"]), "x; y");
        assert_eq!(obj_path(&v, &["a", "z"]), "");
    }
}
