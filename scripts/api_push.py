#!/usr/bin/env python3
"""Push changed files to a GitHub repo through the Git Data API.

For networks where `git push` over github.com is blocked or times out but
`api.github.com` still works. Authenticates with `gh auth token`.

Usage:
    python3 scripts/api_push.py OWNER/REPO BRANCH "commit message" FILE [FILE...]

Files are read from the current working directory; unlisted paths keep the
remote version (the tree is based on the remote head tree).
"""

import base64
import json
import os
import subprocess
import sys
import urllib.request


def token() -> str:
    out = subprocess.run(["gh", "auth", "token"], capture_output=True, text=True)
    if out.returncode != 0 or not out.stdout.strip():
        sys.exit("error: `gh auth token` failed; run `gh auth login` first")
    return out.stdout.strip()


def api(tok: str, method: str, path: str, payload=None):
    req = urllib.request.Request(
        f"https://api.github.com{path}",
        data=json.dumps(payload).encode() if payload is not None else None,
        method=method,
        headers={
            "Authorization": f"token {tok}",
            "Accept": "application/vnd.github+json",
            "Content-Type": "application/json",
            "User-Agent": "git-analyze-mcp",
        },
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        return json.load(resp)


def main() -> None:
    if len(sys.argv) < 5:
        sys.exit(__doc__)
    repo, branch, message = sys.argv[1], sys.argv[2], sys.argv[3]
    files = sys.argv[4:]
    tok = token()

    head = api(tok, "GET", f"/repos/{repo}/git/ref/heads/{branch}")["object"]["sha"]
    base_tree = api(tok, "GET", f"/repos/{repo}/git/commits/{head}")["tree"]["sha"]
    print(f"base: {head[:10]}")

    entries = []
    for path in files:
        with open(os.path.join(os.getcwd(), path), "rb") as fh:
            content = fh.read()
        blob = api(tok, "POST", f"/repos/{repo}/git/blobs", {
            "content": base64.b64encode(content).decode(),
            "encoding": "base64",
        })
        entries.append({"path": path, "mode": "100644", "type": "blob", "sha": blob["sha"]})
        print(f"blob {path} {len(content)} bytes")

    tree = api(tok, "POST", f"/repos/{repo}/git/trees",
               {"base_tree": base_tree, "tree": entries})
    commit = api(tok, "POST", f"/repos/{repo}/git/commits",
                 {"message": message, "tree": tree["sha"], "parents": [head]})
    api(tok, "PATCH", f"/repos/{repo}/git/refs/heads/{branch}",
        {"sha": commit["sha"], "force": False})
    print(f"pushed: {commit['sha'][:10]}")


if __name__ == "__main__":
    main()
