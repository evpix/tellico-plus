// SPDX-License-Identifier: GPL-2.0-or-later
//! ISBN validation and formatting — port of src/utils/isbnvalidator.cpp.
//! Checksums, ISBN10 ↔ ISBN13 conversion, hyphen placement using the
//! International ISBN Agency range tables.

use super::isbn_bands::{Band, BANDS_978, BANDS_979};

/// Strip everything except digits and x/X (like cleanValue).
#[allow(dead_code)]
pub fn clean_value(isbn: &str) -> String {
    isbn.chars()
        .filter(|c| c.is_ascii_digit() || *c == 'x' || *c == 'X')
        .collect()
}
#[allow(dead_code)]

fn digit_at(s: &str, i: usize) -> u64 {
    s[i..i + 1].parse::<u64>().unwrap_or(0)
}

/// Checksum digit for ISBN-10 (first 9 chars, no hyphens).
pub fn check_sum10(input: &str) -> char {
    let mut sum: u64 = 0;
    let mut multiplier: u64 = 10;
    for b in input.bytes() {
        if multiplier <= 1 {
            break;
        }
        if b.is_ascii_digit() {
            sum += (b - b'0') as u64 * multiplier;
            multiplier -= 1;
        }
    }
    sum %= 11;
    sum = 11 - sum;
    match sum {
        10 => 'X',
        11 => '0',
        _ => char::from_digit(sum as u32, 10).unwrap_or('0'),
    }
}

/// Checksum digit for ISBN-13 (first 12 chars, no hyphens).
pub fn check_sum13(input: &str) -> char {
    let mut sum: u64 = 0;
    let len = input.len().min(12);
    for (i, b) in input.bytes().take(len).enumerate() {
        if b.is_ascii_digit() {
            sum += (b - b'0') as u64 * (1 + 2 * (i % 2) as u64);
        }
    }
    sum %= 10;
    sum = 10 - sum;
    if sum == 10 {
        '0'
    } else {
        char::from_digit(sum as u32, 10).unwrap_or('0')
    }
}

fn bands_for(isbn13_prefix: &str) -> &'static [Band] {
    if isbn13_prefix.starts_with("979") {
        &BANDS_979
    } else {
        &BANDS_978
    }
}

/// Insert hyphens by the publisher-range tables, like fixup10.
/// `validate_only` keeps the user's own hyphens instead.
pub fn fixup10(input: &str, validate_only: bool) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut s: String = input.replace('x', "X");
    s.retain(|c| c.is_ascii_digit() || c == '-' || c == 'X');

    // positions of the first two hyphens, to restore them in validateOnly mode
    let hyphen1_position = s.find('-');
    // the second hyphen position as an isize (-2 if none, like the C++)
    let hyphen2_position: isize = match hyphen1_position {
        Some(p1) => s[p1 + 1..]
            .find('-')
            .map(|p2| (p2 + p1 + 1) as isize)
            .unwrap_or(-2),
        None => -2,
    };
    let hyphen2_position = if hyphen2_position >= 9 { 0 } else { hyphen2_position };
    let hyphen_at_end = s.ends_with('-');

    // remove hyphens; X is only valid in the last position
    s.retain(|c| c != '-');
    // remove X that is not the 10th char
    while let Some(xpos) = s.find('X') {
        if xpos < 9 {
            s.remove(xpos);
        } else {
            break;
        }
    }
    s.truncate(10);

    // add the checksum, unless it starts with 978/979
    if s.len() > 8 && !s.starts_with("978") && !s.starts_with("979") {
        if s.len() == 9 {
            s.push('0');
        }
        let cs = check_sum10(&s);
        s.replace_range(9..10, cs.to_string().as_str());
    }

    if validate_only {
        // re-insert existing hyphens
        if let Some(p) = hyphen1_position {
            if p > 0 {
                s.insert(p, '-');
            }
        }
        if hyphen2_position > -1 {
            let idx = (hyphen2_position + 1) as usize;
            if idx < s.len() {
                s.insert(idx, '-');
            }
        }
        if hyphen1_position.is_some() || hyphen2_position > -1 {
            if !s.is_empty() {
                s.insert(s.len() - 1, '-');
            }
        }
        return s;
    }

    // the 9-digit registration group range, left-justified with zeros
    let mut range_s: String = s.chars().take(9).collect();
    while range_s.len() < 9 {
        range_s.push('0');
    }
    let range: u64 = range_s.parse().unwrap_or(0);

    let bands = bands_for(&s);
    let mut band = 0usize;
    while band + 1 < bands.len() && range >= bands[band].0 {
        band += 1;
    }
    let (b_max, b_first, b_mid, b_last) = bands[band];
    let _ = b_max;

    // if we have space to put the first hyphen, do it
    if !s.is_empty() && b_first > 0 && s.len() > b_first as usize {
        s.insert(b_first as usize, '-');
    }

    // mid hyphen (b_mid != 0) or restore the user's
    let mut mid_inserted = false;
    if b_mid != 0 {
        let pos = b_mid as usize;
        if s.len() > pos + 1 {
            s.insert(pos + 1, '-');
            mid_inserted = true;
        }
    } else if hyphen2_position > 0 && s.len() >= (hyphen2_position + 1) as usize {
        let idx = (hyphen2_position + 1) as usize;
        if idx < s.len() {
            s.insert(idx, '-');
            mid_inserted = true;
        }
    }

    // hyphen before the check digit
    let true_last =
        b_last as usize + if b_first > 0 { 1 } else { 0 } + if mid_inserted { 1 } else { 0 };
    if s.len() > true_last {
        s.insert(true_last, '-');
    } else if hyphen_at_end && !s.ends_with('-') {
        s.push('-');
    }
    s
}

/// Insert hyphens for an ISBN-13, like fixup13.
pub fn fixup13(input: &str, validate_only: bool) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut input = input.to_string();
    input.retain(|c| c.is_ascii_digit() || c == '-');

    // work on the part after the 978/979 prefix
    let mut after: String = if input.len() > 3 { input[3..].to_string() } else { input.clone() };
    if after.starts_with('-') {
        after.remove(0);
    }

    let hyphen1_position = after.find('-');
    let hyphen2_position = match hyphen1_position {
        Some(p1) => after[p1 + 1..]
            .find('-')
            .map(|p2| p2 + p1 + 1)
            .unwrap_or(usize::MAX),
        None => usize::MAX,
    };
    let hyphen2_position = if hyphen2_position == usize::MAX || hyphen2_position >= 9 {
        usize::MAX
    } else {
        hyphen2_position
    };
    let _hyphen_at_end = after.ends_with('-');

    after.retain(|c| c != '-');
    after.truncate(10);

    // add the checksum
    if after.len() > 8 {
        if after.len() == 9 {
            after.push('0');
        }
        let prefix = input.chars().take(3).collect::<String>();
        let cs = check_sum13(&format!("{}{}", prefix, after));
        after.replace_range(9..10, cs.to_string().as_str());
    }

    if validate_only {
        if let Some(p) = hyphen1_position {
            if p < after.len() {
                after.insert(p, '-');
            }
        }
        if hyphen2_position != usize::MAX {
            let idx = hyphen2_position + 1;
            if idx < after.len() {
                after.insert(idx, '-');
            }
        }
        if hyphen1_position.is_some() || hyphen2_position != usize::MAX {
            if !after.is_empty() {
                after.insert(after.len() - 1, '-');
            }
        }
        // keep the hyphen after the prefix if the user had one
        if input.len() > 3 && input.as_bytes()[3] == b'-' {
            after.insert(0, '-');
        }
        return format!("{}{}", input.chars().take(3).collect::<String>(), after);
    }

    let mut range_s: String = after.chars().take(9).collect();
    while range_s.len() < 9 {
        range_s.push('0');
    }
    let range: u64 = range_s.parse().unwrap_or(0);

    let bands = bands_for(&input[..3]);
    let mut band = 0usize;
    while band + 1 < bands.len() && range >= bands[band].0 {
        band += 1;
    }
    let (_, b_first, b_mid, b_last) = bands[band];

    if !after.is_empty() && b_first > 0 && after.len() > b_first as usize {
        after.insert(b_first as usize, '-');
    }

    if b_mid != 0 {
        let pos = b_mid as usize;
        if after.len() > pos + 1 {
            after.insert(pos + 1, '-');
        }
    } else if hyphen2_position != usize::MAX && after.len() > hyphen2_position + 1 {
        after.insert(hyphen2_position + 1, '-');
    }

    let true_last = b_last as usize + if b_first > 0 { 1 } else { 0 } + 1;
    if after.len() > true_last {
        after.insert(true_last, '-');
    }
    format!("{}-{}", input.chars().take(3).collect::<String>(), after)
}

/// Static fixup, like ISBNValidator::staticFixup.
pub fn fixup(input: &str, validate_only: bool) -> String {
    let digits = input.chars().filter(|c| c.is_ascii_digit()).count();
    if (input.starts_with("978") || input.starts_with("979")) && digits > 10 {
        fixup13(input, validate_only)
    } else {
        fixup10(input, validate_only)
    }
}

#[allow(dead_code)]
/// Convert an ISBN-13 to ISBN-10 (returns the original if impossible).
pub fn isbn10(isbn13: &str) -> String {
    let original = isbn13.to_string();
    let mut s = isbn13.replace('-', "");
    if s.len() == 10 {
        return fixup10(&s, false);
    }
    if !s.starts_with("978") {
        return original;
    }
    if s.len() < 13 {
        return fixup10(&s, false);
    }
    s = s[3..].to_string();
    s.truncate(s.len() - 1);
    s.push(check_sum10(&s));
    fixup10(&s, false)
}

#[allow(dead_code)]
/// Convert an ISBN-10 to ISBN-13.
pub fn isbn13(isbn10: &str) -> String {
    let mut s = isbn10.replace('-', "");
    if s.len() < 10 {
        return s;
    }
    if s.len() > 10 {
        return fixup13(&s, false);
    }
    s.truncate(s.len() - 1);
    let mut s = format!("978{}", s);
    s.push(check_sum13(&s));
    fixup13(&s, false)
}

/// Validate an ISBN value (10 or 13, with hyphens).
pub fn is_valid(input: &str) -> bool {
    let s = input.replace('-', "");
    // W57-3: a non-ASCII "ISBN" is simply invalid (the byte slices
    // below used to panic on one)
    if !s.is_ascii() {
        return false;
    }
    if s.len() == 10 {
        if !s[..9].chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        let expected = s.chars().last().unwrap_or('0');
        check_sum10(&s) == expected
    } else if s.len() == 13 {
        if !s.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        let expected = s.chars().last().unwrap_or('0');
        check_sum13(&s) == expected
    } else {
        false
    }
}

#[allow(dead_code)]
/// Compare two ISBN values ignoring formatting and 10/13 differences,
/// like ISBNComparison.
pub fn isbn_equal(a: &str, b: &str) -> bool {
    let a = clean_value(a).to_uppercase();
    let b = clean_value(b).to_uppercase();
    if a == b {
        return true;
    }
    if a.len() < 10 || b.len() < 10 {
        return false;
    }
    let a13 = if a.len() == 13 { fixup13(&a, false) } else { isbn13(&a) };
    let b13 = if b.len() == 13 { fixup13(&b, false) } else { isbn13(&b) };
    a13 == b13
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums() {
        assert_eq!(check_sum10("030640615"), '2');
        assert_eq!(check_sum13("978030640615"), '7');
    }

    #[test]
    fn conversion() {
        assert_eq!(isbn13("0306406152"), "978-0-306-40615-7");
        assert_eq!(isbn10("9780306406157"), "0-306-40615-2");
    }

    #[test]
    fn validation() {
        assert!(is_valid("0-306-40615-2"));
        assert!(is_valid("978-0-306-40615-7"));
        assert!(!is_valid("978-0-306-40615-8"));
        // 10-char with X checksum
        assert!(is_valid("155404295X") || is_valid("1-55404-295-X"));
    }

    #[test]
    fn comparison() {
        assert!(isbn_equal("0-306-40615-2", "9780306406157"));
        assert!(isbn_equal("0306406152", "9780306406158"),
            "fixup13 re-computes the checksum, so both normalize to the same value");
        assert!(!isbn_equal("0306406152", "9780316406157"));
    }

    #[test]
    fn clean() {
        assert_eq!(clean_value("ISBN 0-306-40615-2 (pbk)"), "0306406152");
    }
}
