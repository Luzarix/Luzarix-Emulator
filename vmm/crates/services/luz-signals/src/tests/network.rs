// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use super::Scratch;
use crate::network::{agent_params, phone_number, resolve, valid_ssid};
use crate::operators::{Operator, find_operator, nationwide, operators};
use crate::subscriber::{IMEI_TAC, Subscriber, luhn};

fn operator(mcc: &str, mnc: &str, country: &str, brand: &str, rats: &[&str]) -> Operator {
    Operator {
        mcc: mcc.into(),
        mnc: mnc.into(),
        country: country.into(),
        country_name: String::new(),
        brand: brand.into(),
        operator: "Old, Inc.".into(),
        rats: rats.iter().map(|r| r.to_string()).collect(),
    }
}

fn megafon() -> Operator {
    operator("250", "02", "RU", "MegaFon", &["gsm", "umts", "lte", "nr"])
}

fn old_network() -> Operator {
    operator("999", "123", "XX", "", &["gsm", "umts"])
}

fn check_digit_ok(text: &str) -> bool {
    luhn(&text[..text.len() - 1]) == text.chars().last().unwrap()
}

#[test]
fn catalog_codes_are_digits_and_rats_known() {
    let list = operators();
    assert!(list.len() > 1000);
    for o in list {
        assert!(o.mcc.len() == 3 && o.mcc.chars().all(|c| c.is_ascii_digit()));
        assert!((2..=3).contains(&o.mnc.len()) && o.mnc.chars().all(|c| c.is_ascii_digit()));
        assert!(
            o.rats
                .iter()
                .all(|r| ["gsm", "umts", "lte", "nr"].contains(&r.as_str()))
        );
    }
}

#[test]
fn find_operator_by_code_and_country() {
    assert!(
        find_operator(None, Some("25002"))
            .unwrap()
            .operator
            .starts_with("MegaFon")
    );
    assert_eq!(find_operator(None, Some("310260")).unwrap().country, "US");
    assert_eq!(
        find_operator(Some("PR"), Some("310260")).unwrap().country,
        "PR"
    );
    for _ in 0..30 {
        let ru = find_operator(Some("ru"), None).unwrap().numeric();
        assert!(["25001", "25002", "25020", "25099"].contains(&ru.as_str()));
        let nl = find_operator(Some("NL"), None).unwrap();
        assert!(nl.country == "NL" && nl.rats.iter().any(|r| r == "lte"));
    }
    assert!(find_operator(None, Some("99999")).is_err());
    assert!(find_operator(Some("XX"), None).is_err());
}

#[test]
fn curated_networks_are_in_the_catalog() {
    for (country, codes) in &nationwide().countries {
        for code in codes {
            assert!(
                operators()
                    .iter()
                    .any(|o| &o.numeric() == code && &o.country == country),
                "{code}"
            );
        }
    }
    assert_eq!(
        find_operator(None, Some("25701")).unwrap().rats,
        ["gsm", "umts", "lte"]
    );
    let beeline = Subscriber::create(&find_operator(None, Some("25099")).unwrap(), None);
    assert_eq!(beeline.long_name, "Beeline");
    let telekom = Subscriber::create(&find_operator(None, Some("26201")).unwrap(), None);
    assert_eq!(telekom.long_name, "Telekom");
}

#[test]
fn subscriber_ids_stay_inside_the_operator_codes() {
    let sub = Subscriber::create(&megafon(), Some("4g"));
    assert!(sub.rat == "lte" && sub.numeric() == "25002" && sub.short_name == "MegaFon");
    assert!(sub.imsi.len() == 15 && sub.imsi.starts_with("25002"));
    assert!(
        sub.iccid.len() == 20 && sub.iccid.starts_with("8925002") && check_digit_ok(&sub.iccid)
    );
    assert!(sub.imei.len() == 15 && sub.imei.starts_with(IMEI_TAC) && check_digit_ok(&sub.imei));
    let old = Subscriber::create(&old_network(), None);
    assert_eq!(old.short_name, "Old");
}

#[test]
fn subscriber_generation_is_capped_by_the_operator() {
    assert_eq!(Subscriber::create(&old_network(), Some("5g")).rat, "umts");
    assert_eq!(Subscriber::create(&old_network(), Some("2g")).rat, "gsm");
    assert_eq!(Subscriber::create(&megafon(), None).rat, "lte");
    assert_eq!(Subscriber::create(&megafon(), Some("5g")).rat, "nr");
}

#[test]
fn ssid_is_random_and_kept() {
    let dir = Scratch::create("ssid");
    let first = resolve(&dir.0, None).unwrap();
    assert!(first.mode == "wifi" && valid_ssid(Some(&Value::from(first.ssid.clone()))));
    assert_eq!(
        resolve(&dir.0, Some(&json!({"mode": "wifi"})))
            .unwrap()
            .ssid,
        first.ssid
    );
    assert_eq!(
        agent_params(&first),
        json!({"mode": "wifi", "ssid": first.ssid})
    );
    let other = Scratch::create("ssid-other");
    assert_ne!(resolve(&other.0, None).unwrap().ssid, first.ssid);
}

#[test]
fn mobile_sim_is_kept_until_the_operator_changes() {
    let dir = Scratch::create("sim");
    let asked = json!({"mode": "mobile", "mobile": {"operator": "25002", "rat": "4g"}});
    let first = resolve(&dir.0, Some(&asked)).unwrap();
    let sub = first.subscriber.clone().unwrap();
    assert_eq!(sub.rat, "lte");
    let expected = json!({"mode": "mobile", "mcc": "250", "mnc": "02", "operator": "MegaFon", "apn": "internet"});
    assert_eq!(agent_params(&first), expected);
    let asked = json!({"mode": "mobile", "mobile": {"operator": "25002", "rat": "3g"}});
    let again = resolve(&dir.0, Some(&asked)).unwrap().subscriber.unwrap();
    assert!(again.imsi == sub.imsi && again.rat == "umts");
    let asked = json!({"mode": "mobile", "mobile": {"operator": "25001"}});
    let moved = resolve(&dir.0, Some(&asked)).unwrap();
    let moved_sub = moved.subscriber.clone().unwrap();
    assert!(moved_sub.mnc == "01" && moved_sub.imsi != sub.imsi);
    assert_eq!(agent_params(&moved)["apn"], "internet.mts.ru");
    let text = std::fs::read_to_string(dir.0.join("network.json")).unwrap();
    let stored: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(stored["subscriber"]["mnc"], "01");
}

#[test]
fn unknown_mode_is_refused() {
    let dir = Scratch::create("mode");
    let error = resolve(&dir.0, Some(&json!({"mode": "satellite"}))).unwrap_err();
    assert_eq!(error.kind.as_str(), "invalid_params");
}

#[test]
fn the_imei_stays_with_the_device_in_every_mode() {
    let dir = Scratch::create("imei");
    let wifi = resolve(&dir.0, None).unwrap();
    assert!(wifi.imei.len() == 15 && check_digit_ok(&wifi.imei));
    let mobile = resolve(
        &dir.0,
        Some(&json!({"mode": "mobile", "mobile": {"operator": "25002"}})),
    )
    .unwrap();
    assert!(mobile.imei == wifi.imei && mobile.subscriber.unwrap().imei == wifi.imei);
    let moved = resolve(
        &dir.0,
        Some(&json!({"mode": "mobile", "mobile": {"operator": "25001"}})),
    )
    .unwrap();
    assert_eq!(moved.subscriber.unwrap().imei, wifi.imei);
    assert_eq!(
        resolve(&dir.0, Some(&json!({"mode": "none"})))
            .unwrap()
            .imei,
        wifi.imei
    );
}

#[test]
fn an_older_device_keeps_the_imei_of_its_sim_record() {
    let dir = Scratch::create("old-imei");
    let first = resolve(
        &dir.0,
        Some(&json!({"mode": "mobile", "mobile": {"operator": "25002"}})),
    )
    .unwrap();
    let path = dir.0.join("network.json");
    let mut stored: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    stored.as_object_mut().unwrap().remove("imei");
    std::fs::write(&path, stored.to_string()).unwrap();
    let wifi = resolve(&dir.0, Some(&json!({"mode": "wifi"}))).unwrap();
    assert_eq!(wifi.imei, first.subscriber.unwrap().imei);
}

#[test]
fn phone_numbers_are_checked() {
    assert_eq!(
        phone_number(Some(&json!("+7 (916) 123-45-67"))).unwrap(),
        "+79161234567"
    );
    assert_eq!(phone_number(None).unwrap(), "");
    assert!(phone_number(Some(&json!("12"))).is_err());
    assert!(phone_number(Some(&json!("+7+916"))).is_err());
    let dir = Scratch::create("number");
    let asked =
        json!({"mode": "mobile", "mobile": {"operator": "25002", "number": "+79161234567"}});
    assert_eq!(
        resolve(&dir.0, Some(&asked))
            .unwrap()
            .subscriber
            .unwrap()
            .number,
        "+79161234567"
    );
}
