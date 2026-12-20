"""Tests for KeyboardProcessor and TextExpander snippet expansion."""

from __future__ import annotations

import datetime
from unittest.mock import patch

from evdev import ecodes as e

from knobu.modules.keyboard import KeyboardProcessor
from knobu.modules.keyboard.snippets import CHAR_TO_KEY, KEY_TO_CHAR, TextExpander


class _FakeUI:
    def __init__(self) -> None:
        self.events: list[tuple[int, int]] = []

    def write(self, typ: int, code: int, val: int) -> None:
        if typ == e.EV_KEY:
            self.events.append((code, val))

    def syn(self) -> None:
        pass


class _FakeEv:
    def __init__(self, code: int, value: int) -> None:
        self.type = e.EV_KEY
        self.code = code
        self.value = value


def _type_and_decode(proc: KeyboardProcessor, text: str) -> str:
    ui = _FakeUI()
    for ch in text:
        code, shift = CHAR_TO_KEY[ch]
        mods = frozenset({"shift"} if shift else set())
        proc.process_event(_FakeEv(code, 1), mods, ui)
        proc.process_event(_FakeEv(code, 0), mods, ui)

    out: list[str] = []
    shift = False
    for c, v in ui.events:
        if c in (e.KEY_LEFTSHIFT, e.KEY_RIGHTSHIFT):
            shift = v == 1
        elif c == e.KEY_BACKSPACE and v == 1:
            if out:
                out.pop()
        elif v == 1:
            out.append(KEY_TO_CHAR.get((c, shift), f"<{c}>"))
    return "".join(out)


def test_basic_ascii_snippets() -> None:
    proc = KeyboardProcessor(
        remaps=[],
        snippets=[";email -> user@example.com", ",gm -> Good Morning"],
        enable_snippets=True,
        quit_protection=False,
    )
    assert _type_and_decode(proc, ";email") == "user@example.com"
    assert _type_and_decode(proc, ",gm") == "Good Morning"


def test_dynamic_date_variable() -> None:
    exp = TextExpander([";date -> {date}"])
    fixed = datetime.datetime(2026, 12, 20, 11, 45, 0)
    last_evs: list[tuple[int, int]] = []
    for ch in ";date":
        code, shift = CHAR_TO_KEY[ch]
        _sup, last_evs = exp.process(code, 1, shift, now=fixed)
        exp.process(code, 0, shift, now=fixed)
    assert last_evs  # expanded on final key
    assert _type_and_decode(
        KeyboardProcessor(remaps=[], snippets=[";year -> 2026"], enable_snippets=True, quit_protection=False),
        ";year",
    ) == "2026"


def test_longest_trigger_wins() -> None:
    exp = TextExpander(["m -> SHORT", ",gm -> LONG"])
    out: list[tuple[int, int]] = []
    for ch in ",gm":
        code, shift = CHAR_TO_KEY[ch]
        sup, evs = exp.process(code, 1, shift)
        if sup:
            out = evs
        exp.process(code, 0, shift)
    # ",gm" is 3 chars -> 2 backspaces (last char suppressed)
    bs_count = sum(1 for c, v in out if c == e.KEY_BACKSPACE and v == 1)
    assert bs_count == 2


def test_shifted_trigger_releases_shift() -> None:
    exp = TextExpander(["hi: -> hello"])
    out: list[tuple[int, int]] = []
    for ch in "hi:":
        code, shift = CHAR_TO_KEY[ch]
        sup, evs = exp.process(code, 1, shift)
        if sup:
            out = evs
        exp.process(code, 0, shift)
    # Must release shift before backspaces and expansion
    assert out[:2] == [(e.KEY_LEFTSHIFT, 0), (e.KEY_RIGHTSHIFT, 0)]


def test_ctrl_alt_super_do_not_trigger_snippets() -> None:
    proc = KeyboardProcessor(
        remaps=[],
        snippets=[";a -> EXPANDED"],
        enable_snippets=True,
        quit_protection=False,
    )
    ui = _FakeUI()
    proc.process_event(_FakeEv(e.KEY_SEMICOLON, 1), frozenset({"ctrl"}), ui)
    proc.process_event(_FakeEv(e.KEY_A, 1), frozenset({"ctrl"}), ui)
    assert len(ui.events) == 2


def test_backspace_and_navigation_reset_buffer() -> None:
    exp = TextExpander([";ok -> DONE"])
    exp.process(e.KEY_SEMICOLON, 1, False)
    exp.process(e.KEY_X, 1, False)
    exp.process(e.KEY_BACKSPACE, 1, False)  # removes 'x', leaves ';'
    exp.process(e.KEY_O, 1, False)
    sup, _ = exp.process(e.KEY_K, 1, False)
    assert sup

    exp.process(e.KEY_SEMICOLON, 1, False)
    exp.process(e.KEY_LEFT, 1, False)  # clears buffer
    exp.process(e.KEY_O, 1, False)
    sup2, _ = exp.process(e.KEY_K, 1, False)
    assert not sup2


def test_unicode_snippet_uses_clipboard_paste() -> None:
    exp = TextExpander([",np -> No problem 👍"])
    with patch("knobu.system.clipboard.set_clipboard") as mock_clip:
        out: list[tuple[int, int]] = []
        for ch in ",np":
            code, shift = CHAR_TO_KEY[ch]
            sup, evs = exp.process(code, 1, shift)
            if sup:
                out = evs
            exp.process(code, 0, shift)
        mock_clip.assert_called_once_with("No problem 👍")
        assert (e.KEY_LEFTCTRL, 1) in out
        assert (e.KEY_V, 1) in out
