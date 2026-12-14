// SPDX-License-Identifier: GPL-2.0-or-later
//! UPC validation (port of src/utils/upcvalidator.cpp — the checksum
//! and formatting parts without the Qt widget glue) and LCCN
//! normalization (port of src/utils/lccnvalidator.cpp).

/// UPC-A / EAN checksum: sum odd positions *3 + even, check digit.
#[allow(dead_code)]
pub fn check_upc(code: &str) -> bool {
    let s: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    match s.len() {
        12 | 13 | 14 => {}
        _ => return false,
    }
    // EAN-13/UPC-A: first (n-1) digits are data, last is the check
    let n = s.len();
    let mut sum = 0u64;
    for (i, b) in s.bytes().take(n - 1).enumerate() {
        let d = (b - b'0') as u64;
        // weights alternate 3,1,3,1 from the right
        sum += d * if (n - 2 - i) % 2 == 0 { 3 } else { 1 };
    }
    let check = (10 - (sum % 10)) % 10;
    let last = (s.as_bytes()[n - 1] - b'0') as u64;
    check == last
}

#[allow(dead_code)]
/// A UPC starting with 978/979 is a book EAN — return the ISBN view.
pub fn as_isbn(upc: &str) -> Option<String> {
    let s: String = upc.chars().filter(|c| c.is_ascii_digit()).collect();
    if s.starts_with("978") || s.starts_with("979") {
        if s.len() >= 13 {
            return Some(super::isbn::fixup13(&s, false));
        }
    }
    None
}

#[allow(dead_code)]
/// LCCN formalization — port of LCCNValidator::formalize.
/// Turns "n78-890351" / "78-890351" into "n78-00890351"-style
/// normalized forms (alpha prefix, year, 6-digit serial).
pub fn formalize_lccn(value: &str) -> String {
    let value: String = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let value = value.replace(' ', "");
    let value = value.split('/').next().unwrap_or("").to_string();

    // split alpha prefix
    let mut alpha = String::new();
    for c in value.chars() {
        if c.is_ascii_digit() {
            break;
        }
        alpha.push(c);
    }
    let after: String = value.chars().skip(alpha.chars().count()).collect();

    let (year, serial) = if let Some(pos) = after.find('-') {
        (
            after[..pos].to_string(),
            after[pos + 1..].to_string(),
        )
    } else if after.starts_with("20") {
        (after[..4].to_string(), after[4..].to_string())
    } else {
        (
            after.chars().take(2).collect(),
            after.chars().skip(2).collect(),
        )
    };

    // suffix after digits in the serial
    let mut serial_digits = String::new();
    let mut suffix = String::new();
    for c in serial.chars() {
        if suffix.is_empty() && c.is_ascii_digit() {
            serial_digits.push(c);
        } else {
            suffix.push(c);
        }
    }
    let serial = format!("{:0>6}", serial_digits);
    format!("{}{}{}{}", alpha, year, serial, suffix)
}
#[allow(dead_code)]

/// Compare LCCN values after formalizing both.
pub fn lccn_equal(a: &str, b: &str) -> bool {
    formalize_lccn(a) == formalize_lccn(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upc_checksum() {
        // 036000291452 is the classic valid UPC-A
        assert!(check_upc("036000291452"));
        assert!(!check_upc("036000291453"));
        // EAN-13
        assert!(check_upc("9780306406157"));
    }

    #[test]
    fn upc_as_isbn() {
        let isbn = as_isbn("9780306406157");
        assert!(isbn.is_some());
        assert!(isbn.unwrap().replace('-', "").starts_with("9780306"));
    }

    #[test]
    fn lccn() {
        // the C++ formalize cuts at '/', removes hyphens and pads the
        // serial to 6 digits
        assert_eq!(formalize_lccn(" 75-425035 ///r75 "), "75425035");
        assert_eq!(formalize_lccn("n78-890351"), "n78890351");
        assert_eq!(formalize_lccn(" 79-425035 "), "79425035");
    }
}
