# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""KRB "Himal depth" hover effect for queue cards.

Tk cannot rotate widgets, so the 3D feel is built from depth cues instead: on
hover a card lifts (its padding shifts up), its surface brightens towards the
accent and a sun-coloured rim glows. Colours ease over a few frames; with
``reduce_motion`` the change is instant. The colour maths is pure and tested
headlessly; only :func:`attach_hover_depth` touches widgets.
"""
from __future__ import annotations

from collections.abc import Callable, Iterable
from typing import Any

HEX_DIGITS = frozenset("0123456789abcdefABCDEF")
FRAMES = 6
FRAME_MS = 16


def parse_hex(color: str) -> tuple[int, int, int]:
    value = color.strip()
    if not (len(value) == 7 and value.startswith("#") and set(value[1:]) <= HEX_DIGITS):
        raise ValueError(f"Expected #RRGGBB colour, got {color!r}")
    return int(value[1:3], 16), int(value[3:5], 16), int(value[5:7], 16)


def to_hex(rgb: Iterable[float]) -> str:
    return "#" + "".join(f"{max(0, min(255, round(c))):02X}" for c in rgb)


def mix(start: str, end: str, t: float) -> str:
    """Linear blend from ``start`` to ``end``; ``t`` is clamped to [0, 1]."""
    t = max(0.0, min(1.0, t))
    a, b = parse_hex(start), parse_hex(end)
    return to_hex(x + (y - x) * t for x, y in zip(a, b, strict=True))


def ease_out(t: float) -> float:
    t = max(0.0, min(1.0, t))
    return 1 - (1 - t) ** 3


def depth_palette(colors: dict[str, str]) -> dict[str, str]:
    """Resting and raised colours for a card, derived from a theme."""
    surface = colors["surface"]
    border = colors.get("border", surface)
    accent = colors.get("accent", border)
    sun = colors.get("sun", "#FF6A3D")
    return {
        "rest_fg": surface,
        "rest_border": border,
        "raised_fg": mix(surface, accent, 0.12),
        "raised_border": mix(accent, sun, 0.45),
    }


def frames(start: str, end: str, count: int = FRAMES) -> list[str]:
    """Eased colour steps from ``start`` to ``end`` (excluding start, ending at end)."""
    if count <= 1:
        return [mix(start, end, 1.0)]
    return [mix(start, end, ease_out(i / count)) for i in range(1, count + 1)]


def attach_hover_depth(card: Any, colors: dict[str, str], *,
                       reduce_motion: Callable[[], bool] = lambda: False) -> None:
    """Give a CustomTkinter frame a lift-and-glow hover response.

    Calling it again on the same card (after a theme switch) only swaps the
    palette; event bindings are installed once.
    """
    palette = depth_palette(colors)
    existing = getattr(card, "_krb_depth", None)
    if existing is not None:
        existing["palette"].update(palette)
        existing["fg"], existing["border"] = palette["rest_fg"], palette["rest_border"]
        card.configure(fg_color=palette["rest_fg"], border_color=palette["rest_border"])
        return
    state: dict[str, Any] = {"job": None, "fg": palette["rest_fg"],
                             "border": palette["rest_border"], "palette": palette}
    card._krb_depth = state
    card.configure(border_width=2, fg_color=palette["rest_fg"],
                   border_color=palette["rest_border"])

    def cancel() -> None:
        if state["job"] is not None:
            try:
                card.after_cancel(state["job"])
            except Exception:  # noqa: S110 - widget may already be destroyed
                pass
            state["job"] = None

    def animate(fg_target: str, border_target: str, lift: int) -> None:
        cancel()
        try:
            card.pack_configure(pady=(6 - lift, 6 + lift))
        except Exception:  # noqa: S110 - card may be managed by another geometry manager
            pass
        if reduce_motion():
            steps = [(fg_target, border_target)]
        else:
            steps = list(zip(frames(state["fg"], fg_target),
                             frames(state["border"], border_target), strict=True))

        def step(index: int = 0) -> None:
            fg, border = steps[index]
            state["fg"], state["border"] = fg, border
            try:
                card.configure(fg_color=fg, border_color=border)
            except Exception:
                state["job"] = None
                return
            state["job"] = card.after(FRAME_MS, step, index + 1) if index + 1 < len(steps) else None

        step()

    def inside(event: Any) -> bool:
        try:
            x, y = card.winfo_pointerxy()
            widget = card.winfo_containing(x, y)
        except Exception:
            return False
        while widget is not None:
            if widget is card:
                return True
            widget = getattr(widget, "master", None)
        return False

    def on_enter(_event: Any = None) -> None:
        current = state["palette"]
        animate(current["raised_fg"], current["raised_border"], 3)

    def on_leave(event: Any = None) -> None:
        if inside(event):
            return
        current = state["palette"]
        animate(current["rest_fg"], current["rest_border"], 0)

    card.bind("<Enter>", on_enter, add="+")
    card.bind("<Leave>", on_leave, add="+")
