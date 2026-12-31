# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import json
import urllib.error
import urllib.request

import pytest

from krb_downloader.integrations.loopback import start_loopback_server


ORIGIN = "chrome-extension://abcdefghijklmnopabcdefghijklmnop"
TOKEN = "a" * 48


@pytest.fixture
def endpoint():
    queued = []
    server, thread = start_loopback_server(TOKEN, {ORIGIN},
                                           lambda url, filename: queued.append((url, filename)) or "job-1",
                                           port=0)
    try:
        yield f"http://127.0.0.1:{server.server_port}", queued
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=2)


def post(base, body, token=TOKEN, origin=ORIGIN):
    request = urllib.request.Request(
        base + "/download",
        data=json.dumps(body).encode(),
        headers={
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
            "Origin": origin,
        },
        method="POST",
    )
    return urllib.request.urlopen(request, timeout=2)


def test_authenticated_user_selected_link_is_queued(endpoint):
    base, queued = endpoint
    with post(base, {"url": "https://files.example.test/a.zip"}) as response:
        assert response.status == 202
        assert json.loads(response.read())["id"] == "job-1"
    assert queued == [("https://files.example.test/a.zip", None)]


def test_invalid_origin_is_rejected(endpoint):
    base, _ = endpoint
    with pytest.raises(urllib.error.HTTPError) as error:
        post(base, {"url": "https://files.example.test/a.zip"}, origin="https://evil.test")
    assert error.value.code == 403


def test_invalid_scheme_is_rejected(endpoint):
    base, _ = endpoint
    with pytest.raises(urllib.error.HTTPError) as error:
        post(base, {"url": "file:///etc/passwd"})
    assert error.value.code == 400


def test_invalid_token_is_rejected(endpoint):
    base, _ = endpoint
    with pytest.raises(urllib.error.HTTPError) as error:
        post(base, {"url": "https://files.example.test/a.zip"}, token="wrong")
    assert error.value.code == 401

def test_loopback_rejects_control_characters_and_oversized_urls(endpoint):
    base, _ = endpoint
    for url in ("https://example.test/a\n.zip", "https://example.test/" + "a" * 8200):
        with pytest.raises(urllib.error.HTTPError) as error:
            post(base, {"url": url})
        assert error.value.code == 400


def test_empty_url_userinfo_is_rejected(endpoint):
    base, _ = endpoint
    with pytest.raises(urllib.error.HTTPError) as error:
        post(base, {"url": "https://@files.example.test/a.zip"})
    assert error.value.code == 400
