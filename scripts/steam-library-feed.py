#!/usr/bin/env python3
import json
import os
import sys
import time
from pathlib import Path
from urllib.request import ProxyHandler, build_opener

TARGETS_URL = "http://127.0.0.1:8080/json/list"
LIBRARY_PREFIX = "https://steamloopback.host/routes/library/"
MAX_TARGETS_BYTES = 64 * 1024


def library_targets(opener):
    try:
        with opener.open(TARGETS_URL, timeout=0.3) as response:
            data = response.read(MAX_TARGETS_BYTES + 1)
        targets = json.loads(data) if len(data) <= MAX_TARGETS_BYTES else None
    except (OSError, ValueError):
        return []
    if not isinstance(targets, list):
        return []
    return [
        {"title": "SharedJSContext", "url": url.split("#", 1)[0].split("?", 1)[0]}
        for target in targets
        if isinstance(target, dict)
        and target.get("title") == "SharedJSContext"
        and isinstance(url := target.get("url"), str)
        and url.startswith(LIBRARY_PREFIX)
    ]


def main(path):
    os.umask(0o077)
    opener = build_opener(ProxyHandler({}))
    pending = path.with_suffix(".tmp")
    while True:
        pending.write_text(json.dumps(library_targets(opener)), encoding="utf-8")
        pending.replace(path)
        time.sleep(0.75)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
