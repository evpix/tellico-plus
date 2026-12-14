// SPDX-License-Identifier: GPL-2.0-or-later
//! Utils — ports of src/utils/: ISBN/UPC/LCCN validators, bibtex
//! handler, JSON/objValue helpers.

pub mod bibtex;
pub mod isbn;
pub mod isbn_bands;
pub mod json_utils;
pub mod upc_lccn;

// the ported Tellico utility API (bibtex/upc/lccn helpers); kept for
// C++ parity even where the current UI calls the modules directly
#[allow(unused_imports)]
pub use bibtex::{bibtex_key_from, export_text, import_text, QuoteStyle};
#[allow(unused_imports)]
pub use upc_lccn::{check_upc, formalize_lccn};
