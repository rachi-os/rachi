"""Makes the ccswitch fixture with ccswitch's own Store: test key, fake logins.

Usage (see README.md):  python make.py <output-dir>
Writes <output-dir>/data (the ccswitch data dir), config.json and expected.json,
the same layout CCSWITCH_HOME has.
Needs `cryptography` and the ccswitch sources on PYTHONPATH.
Everything is built in a fresh temporary directory, never in the real HOME.
"""

from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

TEST_KEY = bytes(range(32))
ACCOUNTS = ("work", "home", "old.one")
EXPIRED_AT = 1_700_000_000_000
FAR_FUTURE = 9_999_999_999_999


def login(name: str, token_suffix: str = "1", expires: int = FAR_FUTURE) -> dict:
    return {
        "claudeAiOauth": {
            "accessToken": f"sk-ant-oat-{name}-{token_suffix}",
            "refreshToken": f"sk-ant-ort-{name}-{token_suffix}",
            "expiresAt": expires,
            "scopes": ["user:inference"],
            "subscriptionType": "pro",
            "rateLimitTier": "default_claude_ai",
        },
        "oauthAccount": {
            "accountUuid": f"uuid-{name}",
            "emailAddress": f"{name}@example.com",
            "organizationName": f"{name} org",
            "displayName": name,
            "organizationType": "claude_pro",
            "billingType": "stripe",
            "subscriptionCreatedAt": "2026-02-03T08:00:00Z",
            "claudeCodeTrialEndsAt": None,
            "hasExtraUsageEnabled": False,
        },
    }


def isolate_environment(root: Path) -> None:
    os.environ["HOME"] = str(root / "home")
    os.environ["CCSWITCH_HOME"] = str(root / "ccswitch")
    os.environ["CCSWITCH_RUNTIME_DIR"] = str(root / "run")
    os.environ["CCSWITCH_INSECURE_PLAIN_KEY"] = "1"
    os.environ.pop("CLAUDE_CONFIG_DIR", None)


def build(root: Path) -> tuple[dict, "Paths"]:
    from ccswitch import config
    from ccswitch.crypto import sealer
    from ccswitch.paths import Paths
    from ccswitch.store import Store

    paths = Paths.from_env()
    assert paths.data_dir.is_relative_to(root), paths.data_dir
    store = Store(paths)
    sealer().seal_master(TEST_KEY, paths.master_cred)
    store.initialize(TEST_KEY)
    expiry = {"work": FAR_FUTURE, "home": FAR_FUTURE, "old.one": EXPIRED_AT}
    for name in ACCOUNTS:
        store.save_login(TEST_KEY, name, login(name, "1", expiry[name]))
        ident = login(name)["oauthAccount"]
        store.update_account_meta(
            name,
            addedAt=1_760_000_000_000 + ACCOUNTS.index(name),
            uuid=ident["accountUuid"],
            email=ident["emailAddress"],
        )
    store.update_account_meta("old.one", disabled=True)
    store.log("add", "saved account work (work@example.com)")
    store.log("add", "saved account home (home@example.com)")
    store.log("add", "saved account old.one (old.one@example.com)")
    store.log("disable", "account old.one disabled", account="old.one")
    state = store.state()
    state["active"], state["activeSince"] = "home", 1_760_000_100_000
    store.save_state(state)
    store.log("switch", "work → home (manual)", source="work", target="home")
    config.update(paths, {"autoSwitch": True})
    return {name: store.load_login(TEST_KEY, name) for name in store.names()}, paths


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("usage: make.py <output-dir>")
    out = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="ccswitch-fixture-") as tmp:
        root = Path(tmp)
        isolate_environment(root)
        expected, paths = build(root)
        out.mkdir(parents=True, exist_ok=True)
        shutil.copytree(paths.data_dir, out / "data", dirs_exist_ok=True)
        shutil.copy2(paths.config_file, out / "config.json")
    (out / "expected.json").write_text(json.dumps(expected, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
