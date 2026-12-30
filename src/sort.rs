//! Sort orders for the ship cards of the pre-campaign selection grid.
//!
//! The folder layer owns every tile slot, so sorting reorders the visible ship cards in
//! `folders::apply_layout`; the vanilla price sort of `PRESELECT_CARD` elements is left untouched.

use std::cmp::Ordering;
use std::sync::atomic::{AtomicU8, Ordering as AtomicOrdering};

use serde::{Deserialize, Serialize};

/// Primary key a ship card is sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortKey {
    Price,
    Name,
    Mass,
    Twr,
    Role,
}

impl SortKey {
    pub(crate) fn next(self) -> SortKey {
        match self {
            SortKey::Price => SortKey::Name,
            SortKey::Name => SortKey::Mass,
            SortKey::Mass => SortKey::Twr,
            SortKey::Twr => SortKey::Role,
            SortKey::Role => SortKey::Price,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            SortKey::Price => "PRICE",
            SortKey::Name => "NAME",
            SortKey::Mass => "MASS",
            SortKey::Twr => "TWR",
            SortKey::Role => "ROLE",
        }
    }
}

/// Complete sort order (key plus direction), used by the config and the on-screen buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SortOrder {
    PriceAsc,
    PriceDesc,
    NameAsc,
    NameDesc,
    MassAsc,
    MassDesc,
    TwrAsc,
    TwrDesc,
    RoleAsc,
    RoleDesc,
}

impl Default for SortOrder {
    fn default() -> Self {
        // Vanilla preselect order: cheapest ship first.
        Self::PriceAsc
    }
}

impl SortOrder {
    const ALL: [SortOrder; 10] = [
        SortOrder::PriceAsc,
        SortOrder::PriceDesc,
        SortOrder::NameAsc,
        SortOrder::NameDesc,
        SortOrder::MassAsc,
        SortOrder::MassDesc,
        SortOrder::TwrAsc,
        SortOrder::TwrDesc,
        SortOrder::RoleAsc,
        SortOrder::RoleDesc,
    ];

    pub(crate) fn key(self) -> SortKey {
        match self {
            SortOrder::PriceAsc | SortOrder::PriceDesc => SortKey::Price,
            SortOrder::NameAsc | SortOrder::NameDesc => SortKey::Name,
            SortOrder::MassAsc | SortOrder::MassDesc => SortKey::Mass,
            SortOrder::TwrAsc | SortOrder::TwrDesc => SortKey::Twr,
            SortOrder::RoleAsc | SortOrder::RoleDesc => SortKey::Role,
        }
    }

    pub(crate) fn descending(self) -> bool {
        matches!(
            self,
            SortOrder::PriceDesc
                | SortOrder::NameDesc
                | SortOrder::MassDesc
                | SortOrder::TwrDesc
                | SortOrder::RoleDesc
        )
    }

    pub(crate) fn from_parts(key: SortKey, descending: bool) -> Self {
        match (key, descending) {
            (SortKey::Price, false) => SortOrder::PriceAsc,
            (SortKey::Price, true) => SortOrder::PriceDesc,
            (SortKey::Name, false) => SortOrder::NameAsc,
            (SortKey::Name, true) => SortOrder::NameDesc,
            (SortKey::Mass, false) => SortOrder::MassAsc,
            (SortKey::Mass, true) => SortOrder::MassDesc,
            (SortKey::Twr, false) => SortOrder::TwrAsc,
            (SortKey::Twr, true) => SortOrder::TwrDesc,
            (SortKey::Role, false) => SortOrder::RoleAsc,
            (SortKey::Role, true) => SortOrder::RoleDesc,
        }
    }

    /// Changes the key while keeping the current direction.
    pub(crate) fn with_key(self, key: SortKey) -> Self {
        Self::from_parts(key, self.descending())
    }

    pub(crate) fn toggled_direction(self) -> Self {
        Self::from_parts(self.key(), !self.descending())
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|order| *order == self)
            .unwrap_or(0)
    }

    fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Sets the initial sort order from the config.
pub(crate) fn init(order: SortOrder) {
    CURRENT.store(order.index() as u8, AtomicOrdering::Relaxed);
}

pub(crate) fn current() -> SortOrder {
    SortOrder::from_index(CURRENT.load(AtomicOrdering::Relaxed) as usize)
}

pub(crate) fn set_current(order: SortOrder) {
    CURRENT.store(order.index() as u8, AtomicOrdering::Relaxed);
}

/// Markup of the key button (`SORT: PRICE` and so on).
pub(crate) fn key_button_markup(order: SortOrder) -> Vec<u8> {
    format!(
        "{{font=dinpro_18_med}}{{align=2}}{{max=180}}{{color=4294967295}}SORT: {}",
        order.key().label()
    )
    .into_bytes()
}

/// Markup of the direction button (`ASC` or `DESC`).
pub(crate) fn direction_button_markup(order: SortOrder) -> Vec<u8> {
    let label = if order.descending() { "DESC" } else { "ASC" };
    format!("{{font=dinpro_18_med}}{{align=2}}{{max=76}}{{color=4294967295}}{label}").into_bytes()
}

/// Sortable ship card: the card GUI and the values the keys compare.
#[derive(Debug, Clone)]
pub(crate) struct ShipKey {
    pub(crate) gui: usize,
    /// Ship name bytes folded to lowercase (ASCII and CP1251 Cyrillic capitals).
    pub(crate) name: Vec<u8>,
    pub(crate) price: f32,
    pub(crate) mass: f32,
    pub(crate) twr: f32,
    pub(crate) role: i32,
}

/// Lowercases a ship name for comparison without changing its byte ordering.
///
/// Ship names are single-byte engine strings (ASCII for the stock designs, CP1251 for Cyrillic
/// names). ASCII `A-Z` and CP1251 `А-Я` (0xC0..0xDF) fold to their lowercase bytes; other bytes
/// compare in raw byte order so Latin names sort before Cyrillic ones.
pub(crate) fn fold_name(raw: &[u8]) -> Vec<u8> {
    raw.iter()
        .map(|&byte| match byte {
            b'A'..=b'Z' => byte + 0x20,
            0xC0..=0xDF => byte + 0x20,
            0xA8 => 0xB8,
            other => other,
        })
        .collect()
}

fn compare_key(a: &ShipKey, b: &ShipKey, key: SortKey) -> Ordering {
    match key {
        SortKey::Price => a.price.total_cmp(&b.price),
        SortKey::Name => a.name.cmp(&b.name),
        SortKey::Mass => a.mass.total_cmp(&b.mass),
        SortKey::Twr => a.twr.total_cmp(&b.twr),
        SortKey::Role => a.role.cmp(&b.role),
    }
}

/// Stable sort: ships with equal keys keep their incoming (vanilla price) order.
pub(crate) fn sort_ships(ships: &mut [ShipKey], order: SortOrder) {
    let key = order.key();
    let descending = order.descending();
    ships.sort_by(|a, b| {
        let ordering = compare_key(a, b, key);
        if descending {
            ordering.reverse()
        } else {
            ordering
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(gui: usize, name: &str, price: f32, mass: f32, twr: f32, role: i32) -> ShipKey {
        ShipKey {
            gui,
            name: fold_name(name.as_bytes()),
            price,
            mass,
            twr,
            role,
        }
    }

    fn guis(ships: &[ShipKey]) -> Vec<usize> {
        ships.iter().map(|ship| ship.gui).collect()
    }

    #[test]
    fn the_default_sort_order_is_the_vanilla_price_ascending_order() {
        let order = SortOrder::default();
        assert_eq!(order, SortOrder::PriceAsc);
        assert_eq!(order.key(), SortKey::Price);
        assert!(!order.descending());
    }

    #[test]
    fn every_order_round_trips_through_config_names() {
        for order in SortOrder::ALL {
            let json = serde_json::to_string(&order).unwrap();
            let parsed: SortOrder = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, order);
        }
        assert_eq!(
            serde_json::to_string(&SortOrder::PriceAsc).unwrap(),
            "\"price_asc\""
        );
        assert_eq!(
            serde_json::to_string(&SortOrder::NameDesc).unwrap(),
            "\"name_desc\""
        );
        assert_eq!(
            serde_json::to_string(&SortOrder::RoleAsc).unwrap(),
            "\"role_asc\""
        );
    }

    #[test]
    fn cycling_the_key_keeps_the_direction_and_wraps() {
        let mut key = SortKey::Price;
        for _ in 0..5 {
            key = key.next();
        }
        assert_eq!(key, SortKey::Price);
        assert_eq!(
            SortOrder::PriceDesc.with_key(SortKey::Name),
            SortOrder::NameDesc
        );
        assert_eq!(
            SortOrder::RoleAsc.with_key(SortKey::Price),
            SortOrder::PriceAsc
        );
        assert_eq!(SortOrder::TwrAsc.toggled_direction(), SortOrder::TwrDesc);
        assert_eq!(SortOrder::TwrDesc.toggled_direction(), SortOrder::TwrAsc);
    }

    #[test]
    fn the_current_order_survives_get_and_set() {
        let previous = current();
        set_current(SortOrder::MassDesc);
        assert_eq!(current(), SortOrder::MassDesc);
        set_current(previous);
        assert_eq!(current(), previous);
    }

    #[test]
    fn every_primary_key_sorts_both_directions() {
        let mut ships = vec![
            ship(1, "Bravo", 200.0, 900.0, 4.0, 2),
            ship(2, "alpha", 100.0, 700.0, 6.0, 1),
            ship(3, "Charlie", 300.0, 800.0, 5.0, 3),
        ];
        sort_ships(&mut ships, SortOrder::PriceAsc);
        assert_eq!(guis(&ships), [2, 1, 3]);
        sort_ships(&mut ships, SortOrder::PriceDesc);
        assert_eq!(guis(&ships), [3, 1, 2]);
        sort_ships(&mut ships, SortOrder::NameAsc);
        assert_eq!(guis(&ships), [2, 1, 3]);
        sort_ships(&mut ships, SortOrder::NameDesc);
        assert_eq!(guis(&ships), [3, 1, 2]);
        sort_ships(&mut ships, SortOrder::MassAsc);
        assert_eq!(guis(&ships), [2, 3, 1]);
        sort_ships(&mut ships, SortOrder::MassDesc);
        assert_eq!(guis(&ships), [1, 3, 2]);
        sort_ships(&mut ships, SortOrder::TwrAsc);
        assert_eq!(guis(&ships), [1, 3, 2]);
        sort_ships(&mut ships, SortOrder::TwrDesc);
        assert_eq!(guis(&ships), [2, 3, 1]);
        sort_ships(&mut ships, SortOrder::RoleAsc);
        assert_eq!(guis(&ships), [2, 1, 3]);
        sort_ships(&mut ships, SortOrder::RoleDesc);
        assert_eq!(guis(&ships), [3, 1, 2]);
    }

    #[test]
    fn equal_keys_keep_the_incoming_order_in_both_directions() {
        let mut ships = vec![
            ship(1, "A", 100.0, 1.0, 1.0, 1),
            ship(2, "B", 100.0, 1.0, 1.0, 1),
            ship(3, "C", 100.0, 1.0, 1.0, 1),
        ];
        sort_ships(&mut ships, SortOrder::PriceAsc);
        assert_eq!(guis(&ships), [1, 2, 3]);
        sort_ships(&mut ships, SortOrder::PriceDesc);
        assert_eq!(guis(&ships), [1, 2, 3]);
    }

    #[test]
    fn name_folding_handles_ascii_and_cp1251_cyrillic() {
        assert_eq!(fold_name(b"Egida Mk2"), b"egida mk2".to_vec());
        // CP1251 "МИР" (uppercase) folds to "мир" (lowercase bytes 0xEC 0xE8 0xF0).
        assert_eq!(fold_name(&[0xCC, 0xC8, 0xD0]), vec![0xEC, 0xE8, 0xF0]);
        // CP1251 "Ёлка" -> "ёлка" (0xA8 folds to 0xB8).
        assert_eq!(
            fold_name(&[0xA8, 0xEB, 0xEA, 0xE0]),
            vec![0xB8, 0xEB, 0xEA, 0xE0]
        );
        // Latin names compare before Cyrillic names.
        assert!(fold_name(b"Z") < fold_name(&[0xC0]));
    }

    #[test]
    fn button_markup_names_the_key_and_direction() {
        let key = String::from_utf8(key_button_markup(SortOrder::NameDesc)).unwrap();
        assert!(key.contains("SORT: NAME"));
        let direction = String::from_utf8(direction_button_markup(SortOrder::NameDesc)).unwrap();
        assert!(direction.contains("DESC"));
        let direction = String::from_utf8(direction_button_markup(SortOrder::NameAsc)).unwrap();
        assert!(direction.contains("ASC"));
    }
}
