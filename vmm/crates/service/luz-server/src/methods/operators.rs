// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `network.operators` (1.8): the operator catalog devices take their SIM from (`luz-signals`), by country.

use std::collections::BTreeMap;

use luz_api::protocol::ErrorKind;
use luz_api::types::network::{OperatorCountry, OperatorInfo, OperatorList, OperatorParams};
use luz_config::network::Generation;
use luz_signals::operators::{Operator, RAT_ORDER, operators, public_networks};

use crate::service::{Failure, fail};

/// In the order of `RAT_ORDER`.
const GENERATIONS: [Generation; 4] = [
    Generation::G2,
    Generation::G3,
    Generation::G4,
    Generation::G5,
];

pub(super) fn list(params: &OperatorParams) -> Result<OperatorList, Failure> {
    // Code → name, as the catalog spells them.
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for operator in operators() {
        let name = names.entry(operator.country.to_uppercase()).or_default();
        if name.is_empty() {
            name.clone_from(&operator.country_name);
        }
    }
    if let Some(country) = &params.country {
        let asked = country.to_uppercase();
        names.retain(|code, _| *code == asked);
        if names.is_empty() {
            return Err(
                fail(ErrorKind::NotFound, "the catalog has no operator there").with_detail(country),
            );
        }
    }
    let mut countries: Vec<OperatorCountry> = names
        .into_iter()
        .map(|(code, name)| country(code, name))
        .collect();
    countries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(OperatorList { countries })
}

fn country(code: String, name: String) -> OperatorCountry {
    let operators = public_networks(operators(), &code)
        .into_iter()
        .map(info)
        .collect();
    OperatorCountry {
        name: if name.is_empty() { code.clone() } else { name },
        country: code,
        operators,
    }
}

fn info(operator: &Operator) -> OperatorInfo {
    let numeric = operator.numeric();
    let name = operator.shown_name();
    OperatorInfo {
        name: if name.is_empty() {
            numeric.clone()
        } else {
            name
        },
        numeric,
        technologies: RAT_ORDER
            .iter()
            .zip(GENERATIONS)
            .filter(|(rat, _)| operator.rats.iter().any(|has| has == *rat))
            .map(|(_, generation)| generation)
            .collect(),
    }
}
