"""Vet a crate on crates.io before adding it to dependency-allowlist.txt.

Usage: python scripts/vet_crate.py <crate> <version> <expected-repository-url>

Exit code 0 when every check passes, 1 when any check fails, 2 on usage or network error.
A failing check means: do not add the crate; raise it in QUESTIONS.md instead.
"""

import json
import sys
import urllib.error
import urllib.request
from datetime import datetime, timezone

API = "https://crates.io/api/v1/crates"
# crates.io requires a User-Agent. Keep it generic: no personal details.
USER_AGENT = "migratex-dependency-vetting (automated check)"

MIN_TOTAL_DOWNLOADS = 1_000_000
MIN_CRATE_AGE_DAYS = 365
MIN_VERSION_AGE_DAYS = 3


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def age_days(timestamp):
    created = datetime.fromisoformat(timestamp.replace("Z", "+00:00"))
    return (datetime.now(timezone.utc) - created).days


def normalize_repo(url):
    return (url or "").strip().lower().removesuffix("/").removesuffix(".git")


def repo_matches(actual, expected):
    """True when actual is the expected repository or a path inside it (not a lookalike)."""
    actual, expected = normalize_repo(actual), normalize_repo(expected)
    return actual == expected or actual.startswith(expected + "/")


def main(argv):
    if len(argv) != 4:
        print(__doc__.strip())
        return 2
    name, version, expected_repo = argv[1], argv[2].lstrip("="), argv[3]

    try:
        info = fetch(f"{API}/{name}")["crate"]
        release = fetch(f"{API}/{name}/{version}")["version"]
    except urllib.error.HTTPError as error:
        if error.code == 404:
            print(f"FAIL  {name} {version}: not found on crates.io (possibly hallucinated)")
            return 1
        print(f"ERROR crates.io request failed: {error}")
        return 2
    except urllib.error.URLError as error:
        print(f"ERROR crates.io unreachable: {error}")
        return 2

    repo = info.get("repository") or ""
    checks = [
        (
            "repository matches",
            repo_matches(repo, expected_repo),
            f"crates.io says {repo or '(none)'}, expected {expected_repo}",
        ),
        (
            "total downloads",
            info["downloads"] >= MIN_TOTAL_DOWNLOADS,
            f"{info['downloads']:,} (minimum {MIN_TOTAL_DOWNLOADS:,})",
        ),
        (
            "crate age",
            age_days(info["created_at"]) >= MIN_CRATE_AGE_DAYS,
            f"{age_days(info['created_at'])} days (minimum {MIN_CRATE_AGE_DAYS})",
        ),
        ("version not yanked", not release["yanked"], f"yanked={release['yanked']}"),
        (
            "version age",
            age_days(release["created_at"]) >= MIN_VERSION_AGE_DAYS,
            f"{age_days(release['created_at'])} days (minimum {MIN_VERSION_AGE_DAYS})",
        ),
    ]

    failed = False
    for label, ok, detail in checks:
        print(f"{'PASS' if ok else 'FAIL'}  {label}: {detail}")
        failed |= not ok
    print(f"{'FAIL' if failed else 'PASS'}  {name} {version}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
