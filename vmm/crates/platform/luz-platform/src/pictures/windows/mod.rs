// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Media Foundation (webcams, videos) and the Windows Imaging Component (still pictures).

mod footage;
mod still;
#[cfg(test)]
mod tests;
mod webcams;

pub use footage::Footage;
pub use still::still;
pub use webcams::webcams;
