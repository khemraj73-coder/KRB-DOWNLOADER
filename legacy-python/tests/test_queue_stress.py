# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic contention tests for queue limits and independent lifecycle races."""
from __future__ import annotations

import threading
import time

from krb_downloader.engine.queue import DownloadQueue


def test_concurrent_claims_respect_global_queue_limit():
    limit = 3
    count = 60
    queue = DownloadQueue(max_concurrent=limit)
    for index in range(count):
        queue.add(f"item-{index}", f"https://example.test/{index}", ".")

    barrier = threading.Barrier(8)
    guard = threading.Lock()
    active = 0
    peak = 0
    completed: list[str] = []

    def worker() -> None:
        nonlocal active, peak
        barrier.wait()
        while (entry := queue.claim()) is not None:
            with guard:
                active += 1
                peak = max(peak, active)
            time.sleep(0.001)
            queue.finish(entry.id)
            with guard:
                active -= 1
                completed.append(entry.id)

    workers = [threading.Thread(target=worker) for _ in range(8)]
    for thread in workers:
        thread.start()
    for thread in workers:
        thread.join(timeout=5)
        assert not thread.is_alive()

    assert len(completed) == count
    assert len(set(completed)) == count
    assert peak <= limit
    assert all(entry.state == "completed" for entry in queue.snapshot())


def test_concurrent_independent_pause_resume_cancel_lifecycles():
    count = 48
    queue = DownloadQueue(max_concurrent=count)
    barrier = threading.Barrier(count)
    resumed = threading.Barrier(count)
    for index in range(count):
        queue.add(f"item-{index}", f"https://example.test/{index}", ".")

    def lifecycle(index: int) -> None:
        item_id = f"item-{index}"
        barrier.wait()
        queue.pause(item_id)
        resumed.wait()
        queue.requeue(item_id)

    workers = [threading.Thread(target=lifecycle, args=(index,)) for index in range(count)]
    for thread in workers:
        thread.start()
    for thread in workers:
        thread.join(timeout=5)
        assert not thread.is_alive()

    entries = queue.snapshot()
    assert len(entries) == count
    claimed = [queue.claim() for _ in range(count)]
    assert all(entry is not None for entry in claimed)
    for entry in claimed:
        queue.cancel(entry.id)
        queue.finish(entry.id, error="cancelled")
    assert all(entry.state == "cancelled" for entry in queue.snapshot())
