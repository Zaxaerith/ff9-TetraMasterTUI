# SPDX-License-Identifier: GPL-3.0-only
"""Minimal offline TMI v1 bot using only the Python standard library.

The bot accepts masked TMPos strings and chooses a seeded legal move.
Run with python tools/sample_tmi_bot.py and send one command per line.
"""

import json
import math
import random
import sys


DIFFICULTIES = ("Novice", "Adept", "Veteran", "Master")
INTRO = """id name sample-tmi-bot
id version 1
option name Difficulty type combo default Novice var Novice var Adept var Veteran var Master
option name TimeBudgetMs type spin default 250 min 0 max 18446744073709551615
option name MaxDepth type spin default 1 min 1 max 10
option name Seed type string default 0
tmiok"""


def respond(message):
    print(message, flush=True)


def parse_position(payload):
    if not payload.startswith("v1:"):
        raise ValueError("unsupported TMPos version")
    position = json.loads(payload[3:])
    if position["kind"] != "masked":
        raise ValueError("sample bot requires masked TMPos")
    view = position["position"]
    if len(view["board"]) != 16 or len(view["my_hand"]) != 5:
        raise ValueError("invalid masked board or hand size")
    return view


def legal_moves(view):
    if view["side"] != view["turn"]:
        return []
    phase = view["phase"]
    if phase == "PlaceCard":
        return [
            f"p:{slot}:{pos}"
            for slot, card in enumerate(view["my_hand"])
            if card is not None
            for pos, cell in enumerate(view["board"])
            if cell == "Empty"
        ]
    if isinstance(phase, dict) and "SelectBattleTarget" in phase:
        return [
            f"b:{pos}" for pos in phase["SelectBattleTarget"]["pending_targets"]
        ]
    return []


def evaluate(view):
    score = 0
    for cell in view["board"]:
        if isinstance(cell, dict) and "Occupied" in cell:
            score += 100 if cell["Occupied"]["owner"] == view["side"] else -100
    return score


def integer(text, low, high):
    value = int(text)
    if not low <= value <= high:
        raise ValueError(f"value must be in {low}..{high}")
    return value


def set_option(options, args):
    words = args.split()
    if not words or words[0] != "name" or "value" not in words:
        raise ValueError("expected setoption name <name> value <value>")
    separator = words.index("value")
    name = "".join(words[1:separator]).lower().replace("_", "").replace("-", "")
    value = " ".join(words[separator + 1:])
    if name == "difficulty":
        difficulty = value.title()
        if difficulty not in DIFFICULTIES:
            raise ValueError(f"unknown difficulty {value}")
        options["difficulty"] = difficulty
    elif name in ("depth", "maxdepth"):
        options["depth"] = integer(value, 1, 10)
    elif name in ("timebudget", "timebudgetms", "movetime"):
        options["movetime"] = integer(value, 0, 2**64 - 1)
    elif name == "seed":
        options["seed"] = integer(value, 0, 2**64 - 1)
    else:
        raise ValueError(f"unknown option {name}")


def go_options(options, args):
    current = options.copy()
    words = iter(args.split())
    for key in words:
        if key == "infinite":
            current["movetime"] = 0
            continue
        value = next(words, None)
        if value is None:
            raise ValueError(f"missing {key} value")
        if key == "depth":
            current[key] = integer(value, 1, 10)
        elif key in ("movetime", "seed"):
            current[key] = integer(value, 0, 2**64 - 1)
        else:
            raise ValueError(f"unknown go option {key}")
    return current


def main():
    options = {"difficulty": "Novice", "seed": 0, "depth": 1, "movetime": 250}
    view = None
    for line in sys.stdin:
        words = line.strip().split(maxsplit=1)
        if not words:
            continue
        verb = words[0]
        args = words[1] if len(words) == 2 else ""
        try:
            if verb == "tmi" and not args:
                respond(INTRO)
            elif verb == "isready" and not args:
                respond("readyok")
            elif verb == "tmi_newgame" and not args:
                view = None
            elif verb == "setoption":
                set_option(options, args)
            elif verb == "position":
                position_args = args.split(maxsplit=1)
                if len(position_args) != 2 or position_args[0] != "tmpos":
                    raise ValueError("expected position tmpos <v1:position>")
                view = parse_position(position_args[1])
            elif verb in ("legal", "eval", "go"):
                if view is None:
                    raise ValueError("position required")
                if verb == "legal" and not args:
                    respond(" ".join(["legal", *legal_moves(view)]))
                elif verb == "eval" and not args:
                    respond(f"eval cp {evaluate(view)}")
                elif verb == "go":
                    settings = go_options(options, args)
                    actions = legal_moves(view)
                    if not actions:
                        respond("bestmove none")
                        continue
                    if actions[0].startswith("b:") and settings["difficulty"] == "Novice":
                        action = actions[-1]
                    else:
                        rng = random.Random(settings["seed"] + view["move_index"])
                        action = rng.choice(actions)
                    cp = evaluate(view)
                    win = 1.0 / (1.0 + math.exp(-cp / 300.0))
                    respond(f"info depth 0 score cp {cp} winprob {win:.6f} nodes 0 pv {action}")
                    respond(f"bestmove {action}")
                else:
                    raise ValueError(f"malformed command {verb}")
            elif verb == "stop" and not args:
                # The sample returns its one legal move immediately.
                continue
            elif verb == "quit" and not args:
                break
            else:
                raise ValueError(f"unknown or malformed command {verb}")
        except (ValueError, KeyError, TypeError) as error:
            respond(f"info string error {error}")


if __name__ == "__main__":
    main()
