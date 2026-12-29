// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The words and options of one command.

/// Positional words and `--name [value]` options of one command.
pub(crate) struct Words {
    positional: Vec<String>,
    options: Vec<(String, Option<String>)>,
}

/// Options that take no value.
const FLAGS: [&str; 17] = [
    "--force",
    "--refresh",
    "--wait",
    "--cold",
    "--stop-devices",
    "--keep-on",
    "--json",
    "--no-boot-check",
    "--again",
    "--cancel",
    "--delete",
    "--plain-image",
    "--no-root",
    "--tls",
    "--sound",
    "--all",
    "--detach",
];

impl Words {
    pub(crate) fn split(args: &[String]) -> Result<Words, String> {
        let mut words = Words {
            positional: Vec::new(),
            options: Vec::new(),
        };
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if !arg.starts_with("--") {
                words.positional.push(arg.clone());
            } else if FLAGS.contains(&arg.as_str()) {
                words.options.push((arg.clone(), None));
            } else {
                let value = iter.next().ok_or_else(|| format!("{arg} needs a value"))?;
                words.options.push((arg.clone(), Some(value.clone())));
            }
        }
        Ok(words)
    }

    pub(crate) fn flag(&mut self, name: &str) -> bool {
        let before = self.options.len();
        self.options.retain(|(option, _)| option != name);
        before != self.options.len()
    }

    pub(crate) fn value(&mut self, name: &str) -> Option<String> {
        let at = self.options.iter().position(|(option, _)| option == name)?;
        self.options.remove(at).1
    }

    pub(crate) fn values(&mut self, name: &str) -> Vec<String> {
        let mut found = Vec::new();
        while let Some(value) = self.value(name) {
            found.push(value);
        }
        found
    }

    pub(crate) fn number(&mut self, name: &str) -> Result<Option<u64>, String> {
        self.value(name)
            .map(|v| v.parse().map_err(|_| format!("{name} takes a number")))
            .transpose()
    }

    /// One to `max` positional words, and no option left unread.
    pub(crate) fn positional_up_to(self, max: usize, usage: &str) -> Result<Vec<String>, String> {
        if let Some((option, _)) = self.options.first() {
            return Err(format!("unknown option {option} (usage: {usage})"));
        }
        if self.positional.is_empty() || self.positional.len() > max {
            return Err(format!("usage: luzctl {usage}"));
        }
        Ok(self.positional)
    }

    /// The positional words, exactly `count` of them, and no option left unread.
    pub(crate) fn finish(self, count: usize, usage: &str) -> Result<Vec<String>, String> {
        if let Some((option, _)) = self.options.first() {
            return Err(format!("unknown option {option} (usage: {usage})"));
        }
        if self.positional.len() != count {
            return Err(format!("usage: luzctl {usage}"));
        }
        Ok(self.positional)
    }
}
