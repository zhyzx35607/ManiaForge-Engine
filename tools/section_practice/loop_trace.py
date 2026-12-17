from __future__ import annotations

from collections.abc import Iterable


def select_current_loopbacks(
    seeks: Iterable[dict[str, float]], started_at: float
) -> list[dict[str, float]]:
    return [
        seek
        for seek in seeks
        if seek["at"] >= started_at
        and seek["fromMs"] >= 12_300
        and abs(seek["toMs"] - 11_250) < 180
    ]
