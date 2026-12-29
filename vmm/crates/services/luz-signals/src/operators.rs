// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The mobile operator catalog (`data/operators.json`, MIT, `data/NOTICE.operators`) with the curated
//! corrections of `data/nationwide.json`, and the choice of an operator by code or country.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::random::Rng;

const OPERATORS_JSON: &str = include_str!("../data/operators.json");
const NATIONWIDE_JSON: &str = include_str!("../data/nationwide.json");
/// The notice of the operator catalog, shipped with the programs.
pub const NOTICE: &str = include_str!("../data/NOTICE.operators");

/// Radio generations in order (`gsm` 2G … `nr` 5G).
pub const RAT_ORDER: [&str; 4] = ["gsm", "umts", "lte", "nr"];

/// One network of the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operator {
    pub mcc: String,
    pub mnc: String,
    pub country: String,
    #[serde(default)]
    pub country_name: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub operator: String,
    pub rats: Vec<String>,
}

impl Operator {
    /// MCC + MNC.
    pub fn numeric(&self) -> String {
        format!("{}{}", self.mcc, self.mnc)
    }

    /// The first brand, else the company.
    pub fn short_name(&self) -> String {
        let name = if self.brand.is_empty() {
            &self.operator
        } else {
            &self.brand
        };
        name.split(',').next().unwrap_or("").trim().to_string()
    }

    /// The name a phone shows: the network's, not the company's legal name.
    pub fn shown_name(&self) -> String {
        nationwide()
            .names
            .get(&self.numeric())
            .filter(|name| !name.is_empty())
            .cloned()
            .unwrap_or_else(|| self.short_name())
    }
}

/// The curated part: nationwide networks per country, generation corrections, APNs, shown names.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Nationwide {
    #[serde(default)]
    pub countries: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub rats: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub apns: BTreeMap<String, String>,
    #[serde(default)]
    pub names: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Catalog {
    operators: Vec<Operator>,
}

/// The curated data (parsed once).
pub fn nationwide() -> &'static Nationwide {
    static DATA: OnceLock<Nationwide> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(NATIONWIDE_JSON).unwrap_or_default())
}

/// The catalog with the generation corrections applied (parsed once).
pub fn operators() -> &'static [Operator] {
    static DATA: OnceLock<Vec<Operator>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut list = serde_json::from_str::<Catalog>(OPERATORS_JSON)
            .map(|c| c.operators)
            .unwrap_or_default();
        let corrections = &nationwide().rats;
        for operator in &mut list {
            if let Some(rats) = corrections.get(&operator.numeric()) {
                operator.rats = rats.clone();
            }
        }
        list
    })
}

/// By `code` (MCC+MNC) or a random operator of `country` (ISO 3166 alpha-2): one of the curated
/// nationwide networks where the country has them, else of the catalog heuristic.
pub fn find_operator(country: Option<&str>, code: Option<&str>) -> Result<Operator, Error> {
    find_in(operators(), country, code, &mut Rng::from_os())
}

/// [`find_operator`] over a given list.
pub fn find_in(
    list: &[Operator],
    country: Option<&str>,
    code: Option<&str>,
    rng: &mut Rng,
) -> Result<Operator, Error> {
    let country = country.unwrap_or("").to_uppercase();
    if let Some(code) = code.filter(|c| !c.is_empty()) {
        let matching: Vec<&Operator> = list.iter().filter(|o| o.numeric() == code).collect();
        if matching.is_empty() {
            return Err(Error::invalid(format!("no operator {code} in the catalog")));
        }
        return Ok(home_entry(&matching, list, &country).clone());
    }
    let pool: Vec<&Operator> = if country.is_empty() {
        major(&list.iter().collect::<Vec<_>>())
    } else {
        let public = public_networks(list, &country);
        if public.is_empty() {
            return Err(Error::invalid(format!("no operator for country {country}")));
        }
        public
    };
    rng.choose(&pool)
        .map(|o| (*o).clone())
        .ok_or_else(|| Error::invalid("the operator catalog is empty"))
}

/// The networks of `list` a device in `country` (ISO 3166 alpha-2, upper case) gets one of: the curated nationwide
/// ones where the country has them, else those of the catalog heuristic.
pub fn public_networks<'a>(list: &'a [Operator], country: &str) -> Vec<&'a Operator> {
    let matching: Vec<&Operator> = list
        .iter()
        .filter(|o| o.country.to_uppercase() == country)
        .collect();
    match nationwide().countries.get(country) {
        Some(curated) => {
            let chosen: Vec<&Operator> = matching
                .iter()
                .copied()
                .filter(|o| curated.contains(&o.numeric()))
                .collect();
            if chosen.is_empty() { matching } else { chosen }
        }
        None => major(&matching),
    }
}

/// One code listed for several territories (310260: US, PR, VI): the asked country's entry, else the one
/// of the country that uses the MCC most.
fn home_entry<'a>(matching: &[&'a Operator], list: &[Operator], country: &str) -> &'a Operator {
    if let Some(found) = matching
        .iter()
        .find(|o| o.country.to_uppercase() == country)
    {
        return found;
    }
    let mcc = &matching[0].mcc;
    let users = |c: &str| {
        list.iter()
            .filter(|o| &o.mcc == mcc && o.country == c)
            .count()
    };
    let mut best = matching[0];
    for candidate in matching {
        if users(&candidate.country) > users(&best.country) {
            best = candidate;
        }
    }
    best
}

/// Nationwide public networks: LTE and (nearly) the most generations in the list — leaves out railway
/// GSM-R, utility LTE-450 and other niche networks; those stay available by code.
fn major<'a>(list: &[&'a Operator]) -> Vec<&'a Operator> {
    let with_lte: Vec<&Operator> = list
        .iter()
        .copied()
        .filter(|o| o.rats.iter().any(|r| r == "lte"))
        .collect();
    let public = if with_lte.is_empty() {
        list.to_vec()
    } else {
        with_lte
    };
    let widest = public.iter().map(|o| o.rats.len()).max().unwrap_or(0);
    let floor = widest.saturating_sub(1).max(1);
    public
        .into_iter()
        .filter(|o| o.rats.len() >= floor)
        .collect()
}

/// The internet APN of an operator (`internet` when not curated).
pub fn apn(numeric: &str) -> String {
    nationwide()
        .apns
        .get(numeric)
        .cloned()
        .unwrap_or_else(|| "internet".to_string())
}
