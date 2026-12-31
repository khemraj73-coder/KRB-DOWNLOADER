# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import email.message
from datetime import UTC, datetime, timedelta
from email.utils import format_datetime
from urllib.error import HTTPError

from krb_downloader.engine.downloader import _retry_delay


def make_error(value: str, code: int = 429) -> HTTPError:
    headers = email.message.Message()
    headers["Retry-After"] = value
    return HTTPError("https://example.test", code, "Too Many Requests", headers, None)


def test_numeric_retry_after_is_honoured():
    assert _retry_delay(make_error("7"), 0) == 7


def test_http_date_retry_after_is_honoured():
    retry_at = datetime.now(UTC) + timedelta(seconds=20)
    delay = _retry_delay(make_error(format_datetime(retry_at, usegmt=True)), 0)
    assert 0 < delay <= 20


def test_http_date_in_past_does_not_sleep():
    retry_at = datetime.now(UTC) - timedelta(seconds=10)
    assert _retry_delay(make_error(format_datetime(retry_at, usegmt=True)), 0) == 0
