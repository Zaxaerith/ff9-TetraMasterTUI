# SPDX-License-Identifier: GPL-3.0-only
"""Validate canonical Tetra Master data and four-locale translation coverage."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCALES = ("zh-CN", "zh-TW", "en", "ja")
CARD_STATS = ("atk", "pdef", "mdef")
CARD_TYPES = {"P", "M"}
WORLD_KEY_FIELDS = {
    "i18n_key", "name_key", "name_i18n_key", "title_key", "description_key",
    "label_key",
}


def load_json(relative, errors):
    path = ROOT / relative
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        errors.append("{}: {}".format(relative, exc))
        return None


def validate_cards(document, errors):
    if not isinstance(document, dict):
        errors.append("cards.v1.json root must be an object")
        return
    if document.get("schema_version") != 1:
        errors.append("cards.v1.json schema_version must be 1")
    cards = document.get("cards")
    if not isinstance(cards, list) or len(cards) != 100:
        errors.append("cards.v1.json must contain exactly 100 cards")
        return
    for expected_id, card in enumerate(cards):
        label = "cards[{}]".format(expected_id)
        if not isinstance(card, dict):
            errors.append("{} must be an object".format(label))
            continue
        if type(card.get("id")) is not int or card["id"] != expected_id:
            errors.append("{}.id must equal {}".format(label, expected_id))
        for stat in CARD_STATS:
            default = card.get("default_" + stat)
            maximum = card.get("max_" + stat)
            if type(default) is not int or not 0 <= default <= 255:
                errors.append("{}.default_{} must be an integer in 0..=255".format(label, stat))
            if type(maximum) is not int or not 0 <= maximum <= 255:
                errors.append("{}.max_{} must be an integer in 0..=255".format(label, stat))
            if type(default) is int and type(maximum) is int and default > maximum:
                errors.append("{}.default_{} exceeds max_{}".format(label, stat, stat))
        if card.get("base_type") not in CARD_TYPES:
            errors.append("{}.base_type must be P or M".format(label))


def collect_world_keys(value, found):
    if isinstance(value, dict):
        for key, child in value.items():
            if key in WORLD_KEY_FIELDS and isinstance(child, str):
                found.add(child)
            collect_world_keys(child, found)
    elif isinstance(value, list):
        for child in value:
            collect_world_keys(child, found)


def locale_tables(document, errors):
    if not isinstance(document, dict):
        errors.append("i18n.v1.json root must be an object")
        return {}
    if document.get("schema_version") != 1:
        errors.append("i18n.v1.json schema_version must be 1")
    tables = document.get("locales")
    if tables is None:
        tables = {key: value for key, value in document.items() if key in LOCALES}
    if not isinstance(tables, dict):
        errors.append("i18n.v1.json locales must be an object")
        return {}
    if set(tables) != set(LOCALES):
        errors.append("i18n.v1.json must define exactly these locales: {}".format(", ".join(LOCALES)))
    return tables


def validate_i18n(world, document, errors):
    tables = locale_tables(document, errors)
    key_sets = {}
    for locale in LOCALES:
        table = tables.get(locale)
        if not isinstance(table, dict):
            errors.append("i18n locale {} must be an object".format(locale))
            continue
        key_sets[locale] = set(table)
        for key, value in table.items():
            if not isinstance(key, str) or not isinstance(value, str):
                errors.append("i18n locale {} entries must map string keys to strings".format(locale))
    available = set.intersection(*key_sets.values()) if len(key_sets) == len(LOCALES) else set()
    union = set.union(*key_sets.values()) if key_sets else set()
    for locale, keys in key_sets.items():
        missing = sorted(union - keys)
        if missing:
            errors.append("i18n locale {} is missing keys: {}".format(locale, ", ".join(missing)))

    if isinstance(world, dict):
        world_keys = set()
        collect_world_keys(world, world_keys)
        missing = sorted(world_keys - available)
        if missing:
            errors.append("world.v1.json references untranslated keys: {}".format(", ".join(missing)))
        localized_world = {key for key in union if key.startswith("world.")}
        if world_keys and localized_world != world_keys:
            errors.append(
                "world translation keys differ from world.v1.json references (unreferenced: {}; absent: {})".format(
                    ", ".join(sorted(localized_world - world_keys)) or "none",
                    ", ".join(sorted(world_keys - localized_world)) or "none",
                )
            )


def main():
    errors = []
    cards = load_json("assets/data/cards.v1.json", errors)
    world = load_json("assets/data/world.v1.json", errors)
    i18n = load_json("assets/i18n/i18n.v1.json", errors)
    if cards is not None:
        validate_cards(cards, errors)
    if world is not None:
        if not isinstance(world, dict):
            errors.append("world.v1.json root must be an object")
        elif world.get("schema_version") != 1:
            errors.append("world.v1.json schema_version must be 1")
    if i18n is not None:
        validate_i18n(world, i18n, errors)
    if errors:
        print("Data validation failed:")
        for error in errors:
            print("  ERROR: " + error)
        return 1
    print("Data validation passed: 100 cards, world schema v1, four locales with matching keys.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
