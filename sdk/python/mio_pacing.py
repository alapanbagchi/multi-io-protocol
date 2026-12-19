"""High-precision frame-locked pacing helpers for smooth cursor glides and typing."""
from __future__ import annotations

import ctypes
import sys
import time
from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any


@contextmanager
def high_res_timer() -> Iterator[None]:
    """Requests 1 ms Windows multimedia timer resolution for jitter-free pacing."""
    winmm = None
    if sys.platform == "win32":
        try:
            winmm = ctypes.windll.winmm
            winmm.timeBeginPeriod(1)
        except Exception:
            winmm = None
    try:
        yield
    finally:
        if winmm is not None:
            try:
                winmm.timeEndPeriod(1)
            except Exception:
                pass


def sleep_until(deadline: float) -> None:
    """Sleeps accurately until ``time.perf_counter() >= deadline`` without 15.6ms clumps."""
    while True:
        remaining = deadline - time.perf_counter()
        if remaining <= 0.0:
            return
        if remaining > 0.0025:
            time.sleep(remaining - 0.002)
        else:
            # Short spin for final ~2 ms to lock cleanly to display vsync intervals.
            while time.perf_counter() < deadline:
                pass
            return


def glide_cursor(
    seat: Any,
    x0: float,
    y0: float,
    x1: float,
    y1: float,
    duration_ms: float = 300.0,
    fps: float = 60.0,
    region_id: int = 1,
) -> None:
    """Smoothstep-glides ``seat`` from ``(x0, y0)`` to ``(x1, y1)`` locked to ``fps``."""
    steps = max(1, int(round((duration_ms / 1000.0) * fps)))
    dt = (duration_ms / 1000.0) / steps
    with high_res_timer():
        start = time.perf_counter()
        for step in range(1, steps + 1):
            t = step / steps
            ease = t * t * (3.0 - 2.0 * t)
            seat.move_abs(x0 + (x1 - x0) * ease, y0 + (y1 - y0) * ease, region_id=region_id)
            sleep_until(start + step * dt)


def stream_text_paced(
    seat: Any,
    text: str,
    chunks_per_sec: float = 30.0,
    chunk_mode: str = "char",
) -> None:
    """Streams ``text`` with 1 ms frame-locked cadence (``char`` or ``word`` chunks)."""
    if chunk_mode == "word":
        chunks = _split_word_chunks(text)
    else:
        chunks = list(text)
    if not chunks:
        return
    dt = 1.0 / max(1.0, chunks_per_sec)
    with high_res_timer():
        start = time.perf_counter()
        for idx, chunk in enumerate(chunks, start=1):
            seat.type_text(chunk)
            sleep_until(start + idx * dt)


def _split_word_chunks(text: str) -> list[str]:
    """Splits text into natural LLM-like word/whitespace chunks preserving newlines."""
    chunks: list[str] = []
    cur = []
    for ch in text:
        cur.append(ch)
        if ch in (" ", "\n", "\t"):
            chunks.append("".join(cur))
            cur.clear()
    if cur:
        chunks.append("".join(cur))
    return chunks
