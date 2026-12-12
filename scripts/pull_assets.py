"""Pull (or bootstrap) the filtered instrument sample bank."""

from __future__ import annotations

import subprocess
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
ASSETS_DIR = REPO_ROOT/"assets"/"filtered"
REMOTE_URL = "https://github.com/davisliu2006/Music-Compiler-Assets.git"
REMOTE_NAME = "origin"
REMOTE_BRANCH = "origin/main"

# Run subprocess command and capture text output.
def run(args: list[str], *, cwd: Path, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        args,
        cwd=cwd,
        check=check,
        text=True,
        capture_output=True,
    )

# Create assets/filtered and git init.
def ensure_repo() -> None:
    if ASSETS_DIR.is_dir() and (ASSETS_DIR/".git").exists():
        return
    ASSETS_DIR.mkdir(parents=True, exist_ok=True)
    run(["git", "init"], cwd=ASSETS_DIR)
    run(["git", "remote", "add", REMOTE_NAME, REMOTE_URL], cwd=ASSETS_DIR)
    print(f"Initialized {ASSETS_DIR} with remote {REMOTE_URL}")

# Return the local HEAD commit hash, or None if unset.
def local_head() -> str | None:
    result = run(["git", "rev-parse", "HEAD"], cwd=ASSETS_DIR, check=False)
    if result.returncode != 0:
        return None
    return result.stdout.strip()

# Return the origin/main commit hash.
def remote_head() -> str:
    result = run(["git", "rev-parse", REMOTE_BRANCH], cwd=ASSETS_DIR)
    return result.stdout.strip()

# Fetch assets and soft-reset to origin/main when HEAD differs.
def main() -> int:
    ensure_repo()

    print(f"Fetching {REMOTE_NAME} in {ASSETS_DIR}...")
    run(["git", "fetch", REMOTE_NAME], cwd=ASSETS_DIR)

    local = local_head()
    remote = remote_head()
    if local == remote:
        print(f"Already up to date with {REMOTE_BRANCH} ({remote[:7]}).")
        return 0

    print(f"Local differs from {REMOTE_BRANCH}. Soft-resetting...")
    run(["git", "reset", "--soft", REMOTE_BRANCH], cwd=ASSETS_DIR)
    print(f"HEAD is now {remote[:7]} (working tree preserved).")
    return 0

if __name__ == "__main__":
    main()
