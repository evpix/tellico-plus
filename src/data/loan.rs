// SPDX-License-Identifier: GPL-2.0-or-later
//! Borrowers and loans — port of src/borrower.h/cpp.

use super::entry::EntryId;

#[derive(Debug, Clone)]
pub struct Loan {
    /// unique loan id (uid in the XML)
    pub uid: String,
    pub entry_id: EntryId,
    pub loan_date: String,
    pub due_date: String,
}

impl Loan {
    pub fn new(entry_id: EntryId) -> Loan {
        Loan {
            uid: new_uid(),
            entry_id,
            loan_date: super::entry::today(),
            due_date: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Borrower {
    pub name: String,
    pub uid: String,
    pub loans: Vec<Loan>,
}

impl Borrower {
    pub fn new(name: &str) -> Borrower {
        Borrower {
            name: name.to_string(),
            uid: new_uid(),
            loans: Vec::new(),
        }
    }

    pub fn has_entry(&self, entry_id: EntryId) -> bool {
        self.loans.iter().any(|l| l.entry_id == entry_id)
    }

    pub fn remove_loan(&mut self, entry_id: EntryId) {
        self.loans.retain(|l| l.entry_id != entry_id);
    }
}

/// Generate a unique id like Tellico's `Tellico` + random string.
pub fn new_uid() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let salt: u64 = (t as u64) ^ (std::process::id() as u64) << 17;
    // simple xorshift to make it look random
    let mut x = salt | 1;
    let mut out = String::new();
    for _ in 0..6 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push((b'a' + (x % 26) as u8) as char);
    }
    format!("Tellico{}", out)
}
