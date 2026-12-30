# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Validate GitHub Actions workflows and Dependabot configuration for security hygiene."""
from __future__ import annotations

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS_DIR = ROOT / ".github" / "workflows"
DEPENDABOT_PATH = ROOT / ".github" / "dependabot.yml"

PINNED_USES_RE = re.compile(r"^\s*(?:-\s*)?uses:\s*([^\s@]+)@([0-9a-f]{40})\s+#\s*v\S+")
USES_LINE_RE = re.compile(r"^\s*(?:-\s*)?uses:\s*(\S+)")
DEPRECATED_ACTION_RE = re.compile(r"@v[1-4](?:\.\d+)*(?:\s|$)")
PERMISSIONS_RE = re.compile(r"^permissions:\s*$", re.MULTILINE)
TIMEOUT_RE = re.compile(r"^\s+timeout-minutes:\s*\d+\s*$", re.MULTILINE)
JOBS_HEADER_RE = re.compile(r"^jobs:\s*$", re.MULTILINE)
JOB_KEY_RE = re.compile(r"^  ([A-Za-z0-9_-]+):\s*$")
REUSABLE_CALL_RE = re.compile(r"^    uses:\s*\./\.github/workflows/\S+\.ya?ml\s*$", re.MULTILINE)

REQUIRED_WORKFLOWS = ("ci.yml", "release.yml", "security.yml")
REQUIRED_CI_CHECKS = ("pytest", "ruff check .", "check_licenses.py", "check_docs.py", "check_workflows.py")
REQUIRED_SECURITY_CHECKS = ("pip_audit", "codeql-action", "ruff check --select S")


def _load_yaml(text: str) -> object | None:
    try:
        import yaml
    except ImportError:
        return None
    return yaml.safe_load(text)


def _extract_job_blocks(content: str) -> dict[str, str]:
    match = JOBS_HEADER_RE.search(content)
    if not match:
        return {}
    lines = content[match.end():].splitlines()
    blocks: dict[str, list[str]] = {}
    current_job: str | None = None
    for line in lines:
        job_match = JOB_KEY_RE.match(line)
        if job_match:
            current_job = job_match.group(1)
            blocks[current_job] = [line]
        elif current_job is not None:
            blocks[current_job].append(line)
    return {name: "\n".join(body) for name, body in blocks.items()}


def validate_workflow_file(path: Path, content: str) -> list[str]:
    errors: list[str] = []
    rel = path.name
    parsed = _load_yaml(content)
    if parsed is not None and not isinstance(parsed, dict):
        errors.append(f"{rel}: YAML root must be a mapping.")

    if not PERMISSIONS_RE.search(content):
        errors.append(f"{rel}: missing explicit top-level permissions block.")

    job_blocks = _extract_job_blocks(content)
    if not job_blocks:
        errors.append(f"{rel}: no jobs found.")
    for job_name, block in job_blocks.items():
        # A job that calls a reusable workflow cannot set timeout-minutes; the
        # called workflow's own jobs are checked instead.
        if REUSABLE_CALL_RE.search(block):
            continue
        if not TIMEOUT_RE.search(block):
            errors.append(f"{rel}: job '{job_name}' is missing timeout-minutes.")

    for lineno, line in enumerate(content.splitlines(), start=1):
        uses_match = USES_LINE_RE.match(line)
        if not uses_match:
            continue
        target = uses_match.group(1)
        if target.startswith("./"):
            continue
        if DEPRECATED_ACTION_RE.search(target):
            errors.append(f"{rel}:{lineno}: deprecated Node.js 20 action reference: {target}")
        if not PINNED_USES_RE.match(line):
            errors.append(
                f"{rel}:{lineno}: action must be pinned to a 40-char commit SHA with version comment: {target}"
            )
    return errors


def check_workflows(workflows_dir: Path = WORKFLOWS_DIR,
                    dependabot_path: Path = DEPENDABOT_PATH) -> list[str]:
    errors: list[str] = []
    if not workflows_dir.is_dir():
        return [f"Missing workflows directory: {workflows_dir}"]

    workflow_files = sorted(workflows_dir.glob("*.yml")) + sorted(workflows_dir.glob("*.yaml"))
    workflow_names = {path.name for path in workflow_files}
    for required in REQUIRED_WORKFLOWS:
        if required not in workflow_names:
            errors.append(f"Missing required workflow file: {required}")

    contents: dict[str, str] = {}
    for path in workflow_files:
        text = path.read_text(encoding="utf-8")
        contents[path.name] = text
        errors.extend(validate_workflow_file(path, text))

    ci_text = contents.get("ci.yml", "")
    for token in REQUIRED_CI_CHECKS:
        if token not in ci_text:
            errors.append(f"ci.yml: missing required quality gate command '{token}'.")

    sec_text = contents.get("security.yml", "")
    for token in REQUIRED_SECURITY_CHECKS:
        if token not in sec_text:
            errors.append(f"security.yml: missing required security gate '{token}'.")

    if not dependabot_path.is_file():
        errors.append("Missing .github/dependabot.yml configuration.")
    else:
        dep_text = dependabot_path.read_text(encoding="utf-8")
        parsed_dep = _load_yaml(dep_text)
        if parsed_dep is not None and not isinstance(parsed_dep, dict):
            errors.append(".github/dependabot.yml: YAML root must be a mapping.")
        for ecosystem in ('"pip"', '"github-actions"'):
            if f"package-ecosystem: {ecosystem}" not in dep_text:
                errors.append(f".github/dependabot.yml: missing package-ecosystem {ecosystem}.")

    return errors


def main() -> int:
    errors = check_workflows()
    if errors:
        for error in errors:
            print(error)
        return 1
    print("GitHub Actions workflows and Dependabot configuration passed security hygiene checks.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
