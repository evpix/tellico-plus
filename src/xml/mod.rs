// SPDX-License-Identifier: GPL-2.0-or-later
//! XML I/O: reading and writing the tellico XML v11 format, the
//! `.tc` zip container, and the Tellico+ `.tp` multi-collection
//! format (этап 34).

pub mod read;
pub mod tp;
pub mod write;
pub mod zip;
