// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Values one program gives another through its environment.

/// Takes the variable `name` out of this process's environment: the processes it starts from now on do not get it.
/// `None`: it is not set, or not text. Call it first in `main`, while there is one thread.
pub fn take(name: &str) -> Option<String> {
    let value = std::env::var_os(name)?;
    // SAFETY: on Windows the environment may be changed at any time. Elsewhere no other thread may read it meanwhile:
    // callers are at the start of `main`, before they start any.
    unsafe { std::env::remove_var(name) };
    value.into_string().ok()
}

/// Sets the variable `name` for this process and the ones it starts from now on. Call it at the start of `main`, while
/// there is one thread.
pub fn set(name: &str, value: &str) {
    // SAFETY: as in `take`.
    unsafe { std::env::set_var(name, value) };
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn a_taken_value_is_gone() {
        let name = "LUZ_TEST_TAKEN_VALUE";
        assert_eq!(super::take(name), None);
        super::set(name, "secret");
        assert_eq!(super::take(name).as_deref(), Some("secret"));
        assert_eq!(std::env::var_os(name), None);
    }
}
