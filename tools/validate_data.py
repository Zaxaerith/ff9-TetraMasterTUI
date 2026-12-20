# SPDX-License-Identifier: GPL-3.0-only
"""Validate card, world, puzzle, tutorial schemas and translation coverage."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCALES = ("zh-CN", "zh-TW", "en", "ja")
CARD_STATS = ("atk", "pdef", "mdef")
CARD_TYPES = {"P", "M"}
ALL_CARD_TYPES = {"P", "M", "X", "A"}
OWNERS = {"Player", "Opponent"}
TUTORIAL_IDS = {
    "ArrowCapture", "BattleAndHex", "AttackTypes", "TargetOrder",
    "ComboAndBacklash",
}
WORLD_KEY_FIELDS = {
    "i18n_key", "name_key", "name_i18n_key", "title_key", "description_key",
    "label_key",
}


def validate_object(value, required, optional, label, errors):
    if not isinstance(value, dict):
        errors.append("{} must be an object".format(label))
        return False
    missing = sorted(set(required) - set(value))
    unknown = sorted(set(value) - set(required) - set(optional))
    if missing:
        errors.append("{} is missing fields: {}".format(label, ", ".join(missing)))
    if unknown:
        errors.append("{} has unknown fields: {}".format(label, ", ".join(unknown)))
    return not missing and not unknown


def validate_key(value, label, keys, errors):
    if not isinstance(value, str) or not value:
        errors.append("{} must be a non-empty translation key".format(label))
    else:
        keys.add(value)


def validate_card_instance(card, label, errors):
    required = {"species_id", "arrows", "atk", "pdef", "mdef", "card_type"}
    if not validate_object(card, required, set(), label, errors):
        return
    for field in ("species_id", "arrows", "atk", "pdef", "mdef"):
        if type(card[field]) is not int or not 0 <= card[field] <= 255:
            errors.append("{}.{} must be an integer in 0..=255".format(label, field))
    if not isinstance(card["card_type"], str) or card["card_type"] not in ALL_CARD_TYPES:
        errors.append("{}.card_type must be P, M, X, or A".format(label))


def validate_position(position, label, errors):
    required = {"seed", "first", "blocked", "placed", "hands"}
    if not validate_object(position, required, set(), label, errors):
        return
    if type(position["seed"]) is not int or not 0 <= position["seed"] <= 0xFFFFFFFF:
        errors.append("{}.seed must be an unsigned 32-bit integer".format(label))
    if not isinstance(position["first"], str) or position["first"] not in OWNERS:
        errors.append("{}.first must be Player or Opponent".format(label))

    blocked = position["blocked"]
    if not isinstance(blocked, list):
        errors.append("{}.blocked must be an array".format(label))
    else:
        if len(blocked) > 6:
            errors.append("{}.blocked must contain at most 6 positions".format(label))
        for index, cell in enumerate(blocked):
            if type(cell) is not int or not 0 <= cell < 16:
                errors.append("{}.blocked[{}] must be a board position in 0..=15".format(label, index))
        valid_blocked = [item for item in blocked if type(item) is int]
        if len(set(valid_blocked)) != len(valid_blocked):
            errors.append("{}.blocked positions must be unique".format(label))

    placed = position["placed"]
    if not isinstance(placed, list):
        errors.append("{}.placed must be an array".format(label))
    else:
        occupied = set(item for item in blocked if type(item) is int) if isinstance(blocked, list) else set()
        for index, placement in enumerate(placed):
            item_label = "{}.placed[{}]".format(label, index)
            if not validate_object(placement, {"pos", "origin", "owner", "card"}, set(), item_label, errors):
                continue
            pos = placement["pos"]
            if type(pos) is not int or not 0 <= pos < 16:
                errors.append("{}.pos must be a board position in 0..=15".format(item_label))
            elif pos in occupied:
                errors.append("{} position overlaps another occupied cell".format(item_label))
            else:
                occupied.add(pos)
            if not isinstance(placement["owner"], str) or placement["owner"] not in OWNERS:
                errors.append("{}.owner must be Player or Opponent".format(item_label))
            origin = placement["origin"]
            if validate_object(origin, {"owner", "hand_slot"}, set(), item_label + ".origin", errors):
                if not isinstance(origin["owner"], str) or origin["owner"] not in OWNERS:
                    errors.append("{}.origin.owner must be Player or Opponent".format(item_label))
                if type(origin["hand_slot"]) is not int or not 0 <= origin["hand_slot"] < 5:
                    errors.append("{}.origin.hand_slot must be an integer in 0..=4".format(item_label))
            validate_card_instance(placement["card"], item_label + ".card", errors)

    hands = position["hands"]
    if not isinstance(hands, list) or len(hands) != 2:
        errors.append("{}.hands must contain exactly two hands".format(label))
    else:
        for side, hand in enumerate(hands):
            hand_label = "{}.hands[{}]".format(label, side)
            if not isinstance(hand, list) or len(hand) != 5:
                errors.append("{} must contain exactly 5 slots".format(hand_label))
                continue
            for slot, card in enumerate(hand):
                if card is not None:
                    validate_card_instance(card, "{}[{}]".format(hand_label, slot), errors)


def validate_puzzles(document, errors, keys):
    if not validate_object(document, {"schema_version", "puzzles"}, set(), "puzzles.v1.json", errors):
        return
    if type(document["schema_version"]) is not int or document["schema_version"] != 1:
        errors.append("puzzles.v1.json schema_version must be 1")
    puzzles = document["puzzles"]
    if not isinstance(puzzles, list) or len(puzzles) != 16:
        errors.append("puzzles.v1.json must contain exactly 16 puzzles")
        return
    ids = set()
    for index, puzzle in enumerate(puzzles):
        label = "puzzles[{}]".format(index)
        if not validate_object(
            puzzle, {"id", "name_key", "position", "goal"},
            {"difficulty", "hint_key"}, label, errors,
        ):
            continue
        puzzle_id = puzzle["id"]
        if not isinstance(puzzle_id, str) or not puzzle_id:
            errors.append("{}.id must be a non-empty string".format(label))
        elif puzzle_id in ids:
            errors.append("{}.id is duplicated: {}".format(label, puzzle_id))
        else:
            ids.add(puzzle_id)
        for field in ("name_key", "hint_key"):
            if field in puzzle:
                if field != "hint_key" or puzzle[field] is not None:
                    validate_key(puzzle[field], "{}.{}".format(label, field), keys, errors)
        if "difficulty" in puzzle and puzzle["difficulty"] is not None and (
            not isinstance(puzzle["difficulty"], str)
            or puzzle["difficulty"] not in {"easy", "medium", "hard"}
        ):
            errors.append("{}.difficulty must be easy, medium, or hard".format(label))
        validate_position(puzzle["position"], label + ".position", errors)

        goal = puzzle["goal"]
        if not isinstance(goal, dict):
            errors.append("{}.goal must be an object".format(label))
        elif goal.get("kind") == "win_within":
            if not validate_object(goal, {"kind", "moves"}, set(), label + ".goal", errors):
                continue
            if type(goal["moves"]) is not int or not 0 <= goal["moves"] <= 5:
                errors.append("{}.goal.moves must be an integer in 0..=5".format(label))
        elif goal.get("kind") == "win_rate":
            if not validate_object(goal, {"kind", "min_basis_points"}, set(), label + ".goal", errors):
                continue
            if type(goal["min_basis_points"]) is not int or not 1 <= goal["min_basis_points"] <= 10000:
                errors.append("{}.goal.min_basis_points must be an integer in 1..=10000".format(label))
        else:
            errors.append("{}.goal.kind must be win_within or win_rate".format(label))


def validate_action(action, label, errors):
    if not isinstance(action, dict) or len(action) != 1:
        errors.append("{} must contain exactly one action variant".format(label))
        return
    variant, args = next(iter(action.items()))
    fields = {"PlaceCard": {"hand_slot", "pos"}, "SelectBattleTarget": {"defender_pos"}}
    if variant not in fields:
        errors.append("{} has unknown action variant {}".format(label, variant))
        return
    if not validate_object(args, fields[variant], set(), label + "." + variant, errors):
        return
    for field, value in args.items():
        limit = 5 if field == "hand_slot" else 16
        if type(value) is not int or not 0 <= value < limit:
            errors.append("{}.{}.{} is out of range".format(label, variant, field))


def validate_tutorials(document, errors, keys):
    if not validate_object(document, {"schema_version", "lessons"}, set(), "tutorials.v1.json", errors):
        return
    if type(document["schema_version"]) is not int or document["schema_version"] != 1:
        errors.append("tutorials.v1.json schema_version must be 1")
    lessons = document["lessons"]
    if not isinstance(lessons, list) or len(lessons) != 5:
        errors.append("tutorials.v1.json must contain exactly 5 lessons")
        return
    ids = set()
    for index, lesson in enumerate(lessons):
        label = "lessons[{}]".format(index)
        if not validate_object(lesson, {"id", "name_key", "description_key", "steps"}, set(), label, errors):
            continue
        lesson_id = lesson["id"]
        if not isinstance(lesson_id, str) or lesson_id not in TUTORIAL_IDS:
            errors.append("{}.id is not a supported tutorial lesson".format(label))
        elif lesson_id in ids:
            errors.append("{}.id is duplicated: {}".format(label, lesson_id))
        else:
            ids.add(lesson_id)
        for field in ("name_key", "description_key"):
            validate_key(lesson[field], "{}.{}".format(label, field), keys, errors)
        steps = lesson["steps"]
        if not isinstance(steps, list) or not steps:
            errors.append("{}.steps must be a non-empty array".format(label))
            continue
        step_ids = set()
        for step_index, step in enumerate(steps):
            step_label = "{}.steps[{}]".format(label, step_index)
            required = {"id", "prompt_key", "position", "allowed_actions", "illegal_action_key", "success_key"}
            if not validate_object(step, required, set(), step_label, errors):
                continue
            step_id = step["id"]
            if not isinstance(step_id, str) or not step_id or step_id in step_ids:
                errors.append("{}.id must be a unique non-empty string".format(step_label))
            else:
                step_ids.add(step_id)
            for field in ("prompt_key", "illegal_action_key", "success_key"):
                validate_key(step[field], "{}.{}".format(step_label, field), keys, errors)
            validate_position(step["position"], step_label + ".position", errors)

            actions = step["allowed_actions"]
            if not isinstance(actions, list) or not actions:
                errors.append("{}.allowed_actions must be a non-empty array".format(step_label))
                continue
            for action_index, allowed in enumerate(actions):
                action_label = "{}.allowed_actions[{}]".format(step_label, action_index)
                required = {"instruction", "action", "feedback_key"}
                if not validate_object(allowed, required, set(), action_label, errors):
                    continue
                instruction = allowed["instruction"]
                instruction_variants = {
                    "CaptureWithoutBattle", "ReadBattleStats", "PlaceForMultipleTargets",
                    "SelectComboTarget", "FlipViaCombo", "ObserveBacklash", "AvoidBacklash",
                }
                if isinstance(instruction, dict) and len(instruction) == 1 and "UseType" in instruction:
                    if not isinstance(instruction["UseType"], str) or instruction["UseType"] not in ALL_CARD_TYPES:
                        errors.append("{}.instruction.UseType must be P, M, X, or A".format(action_label))
                elif not isinstance(instruction, str) or instruction not in instruction_variants:
                    errors.append("{}.instruction is not a supported tutorial instruction".format(action_label))
                validate_action(allowed["action"], action_label + ".action", errors)
                validate_key(allowed["feedback_key"], action_label + ".feedback_key", keys, errors)
    if ids != TUTORIAL_IDS:
        errors.append("tutorials.v1.json must define each of the five supported lessons exactly once")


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
    if type(document.get("schema_version")) is not int or document.get("schema_version") != 1:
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


def validate_i18n(world, document, referenced_keys, errors):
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
        referenced_keys = set(referenced_keys) | world_keys
        localized_world = {key for key in union if key.startswith("world.")}
        if world_keys and localized_world != world_keys:
            errors.append(
                "world translation keys differ from world.v1.json references (unreferenced: {}; absent: {})".format(
                    ", ".join(sorted(localized_world - world_keys)) or "none",
                    ", ".join(sorted(world_keys - localized_world)) or "none",
                )
            )
    missing = sorted(set(referenced_keys) - available)
    if missing:
        errors.append("data files reference untranslated keys: {}".format(", ".join(missing)))


def main():
    errors = []
    cards = load_json("assets/data/cards.v1.json", errors)
    world = load_json("assets/data/world.v1.json", errors)
    puzzles = load_json("assets/data/puzzles.v1.json", errors)
    tutorials = load_json("assets/data/tutorials.v1.json", errors)
    i18n = load_json("assets/i18n/i18n.v1.json", errors)
    referenced_keys = set()
    if cards is not None:
        validate_cards(cards, errors)
    if puzzles is not None:
        validate_puzzles(puzzles, errors, referenced_keys)
    if tutorials is not None:
        validate_tutorials(tutorials, errors, referenced_keys)
    if world is not None:
        if not isinstance(world, dict):
            errors.append("world.v1.json root must be an object")
        elif type(world.get("schema_version")) is not int or world.get("schema_version") != 1:
            errors.append("world.v1.json schema_version must be 1")
    if i18n is not None:
        validate_i18n(world, i18n, referenced_keys, errors)
    if errors:
        print("Data validation failed:")
        for error in errors:
            print("  ERROR: " + error)
        return 1
    print("Data validation passed: 100 cards, 16 puzzles, 5 tutorials, world schema v1, and four locales with matching referenced keys.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
