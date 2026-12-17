from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_REPO_URL = "https://github.com/Nick-Robi/threejs-code-gfx-converted"
DEFAULT_BRANCH = "main"
HOME_SOURCE = "README.md"
HOME_PAGE = "Home"
MD_LINK_RE = re.compile(r"(!?\[(?:[^\[\]]|\[[^\[\]]*\])*\])\(([^()\s]+)(\s+\"[^\"]*\")?\)")
FENCE_RE = re.compile(r"^\s{0,3}(`{3,}|~{3,})")


def normalize_project_url(remote: str) -> str:
    url = (remote or "").strip()
    ssh = re.match(r"^(?:ssh://)?git@([^:/]+)[:/](.+?)(?:\.git)?/?$", url)
    if ssh:
        return f"https://{ssh.group(1)}/{ssh.group(2)}"
    url = re.sub(r"^(https?://)[^/@]+@", r"\1", url)
    return re.sub(r"\.git/?$", "", url).rstrip("/")


def detect_project_url(root: Path) -> str:
    proc = subprocess.run(
        ["git", "-C", str(root), "remote", "get-url", "origin"],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode == 0 and proc.stdout.strip():
        return normalize_project_url(proc.stdout)
    return DEFAULT_REPO_URL


def page_name_for(md_name: str) -> str:
    return HOME_PAGE if md_name == HOME_SOURCE else md_name[:-3]


def raw_github_base(project_url: str, branch: str) -> str:
    trimmed = re.sub(r"^https?://github\.com/", "", project_url.rstrip("/"))
    return f"https://raw.githubusercontent.com/{trimmed}/{branch}"


def rewrite_link(
    target: str,
    is_image: bool,
    source_dir: Path,
    root: Path,
    project_url: str,
    branch: str,
) -> str:
    if re.match(r"^(?:[a-z][a-z0-9+.-]*:|#|//)", target, re.IGNORECASE):
        return target
    path_part, sep, anchor = target.partition("#")
    if not path_part:
        return target
    wiki_dir = (root / "wiki").resolve()
    resolved = (source_dir / path_part).resolve()
    if resolved.parent == wiki_dir and resolved.suffix == ".md" and resolved.is_file():
        return page_name_for(resolved.name) + (f"#{anchor}" if sep else "")
    try:
        rel = resolved.relative_to(root.resolve()).as_posix()
    except ValueError:
        return target
    if is_image:
        return f"{raw_github_base(project_url, branch)}/{rel}"
    kind = "tree" if resolved.is_dir() or path_part.endswith("/") else "blob"
    url = f"{project_url.rstrip('/')}/{kind}/{branch}/{rel}".rstrip("/")
    return url + (f"#{anchor}" if sep else "")


def rewrite_markdown_links(
    text: str,
    source_dir: Path,
    root: Path,
    project_url: str,
    branch: str,
) -> str:
    out: list[str] = []
    fence: str | None = None
    for line in text.replace("\r\n", "\n").split("\n"):
        fm = FENCE_RE.match(line)
        if fm:
            marker = fm.group(1)[0]
            fence = marker if fence is None else (None if marker == fence else fence)
            out.append(line)
            continue
        if fence is not None:
            out.append(line)
            continue
        replaced = MD_LINK_RE.sub(
            lambda m: (
                f"{m.group(1)}("
                f"{rewrite_link(m.group(2), m.group(1).startswith('!'), source_dir, root, project_url, branch)}"
                f"{m.group(3) or ''})"
            ),
            line,
        )
        out.append(replaced)
    return "\n".join(out)


def build_sidebar(wiki_dir: Path) -> str:
    entries: list[tuple[str, str]] = [(HOME_PAGE, "Home")]
    for md in sorted(wiki_dir.glob("*.md")):
        if md.name == HOME_SOURCE:
            continue
        title_m = re.search(r"^#\s+(.+)$", md.read_text(encoding="utf-8"), re.MULTILINE)
        title = title_m.group(1).strip() if title_m else md.stem
        entries.append((page_name_for(md.name), title))
    return "### Three2Asset Wiki\n\n" + "\n".join(f"- [{title}]({page})" for page, title in entries) + "\n"


def render_pages(root: Path, project_url: str, branch: str) -> dict[str, str]:
    wiki_dir = root / "wiki"
    if not wiki_dir.is_dir():
        raise FileNotFoundError(f"Missing wiki directory: {wiki_dir}")
    pages: dict[str, str] = {}
    for md in sorted(wiki_dir.glob("*.md")):
        body = rewrite_markdown_links(
            md.read_text(encoding="utf-8"),
            wiki_dir,
            root,
            project_url,
            branch,
        ).rstrip("\n")
        pages[f"{page_name_for(md.name)}.md"] = body + "\n"
    pages["_Sidebar.md"] = build_sidebar(wiki_dir)
    return pages


def write_pages(pages: dict[str, str], out_dir: Path) -> list[str]:
    out_dir.mkdir(parents=True, exist_ok=True)
    for name, content in pages.items():
        (out_dir / name).write_bytes(content.encode("utf-8"))
    return sorted(pages)


def push_wiki(pages: dict[str, str], wiki_url: str, message: str) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="gh-wiki-") as tmp:
        clone_dir = Path(tmp) / "wiki"
        env = dict(os.environ, GIT_TERMINAL_PROMPT="0")
        subprocess.run(["git", "clone", "--depth", "1", wiki_url, str(clone_dir)], env=env, check=True)
        written = write_pages(pages, clone_dir)
        subprocess.run(["git", "-C", str(clone_dir), "add", "-A"], env=env, check=True)
        status = subprocess.run(
            ["git", "-C", str(clone_dir), "status", "--porcelain"],
            capture_output=True,
            text=True,
            env=env,
            check=True,
        ).stdout.strip()
        if status:
            subprocess.run(["git", "-C", str(clone_dir), "commit", "-m", message], env=env, check=True)
            subprocess.run(["git", "-C", str(clone_dir), "push", "origin", "HEAD"], env=env, check=True)
        return written


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Render or push wiki/*.md to GitHub Wiki.")
    parser.add_argument("--root", type=Path, default=REPO_ROOT)
    parser.add_argument("--project-url")
    parser.add_argument("--wiki-url")
    parser.add_argument("--branch", default=DEFAULT_BRANCH)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--push", action="store_true")
    parser.add_argument("--message", default="Sync wiki pages from repository wiki/")
    args = parser.parse_args(argv)

    root = args.root.resolve()
    project_url = (args.project_url or detect_project_url(root)).rstrip("/")
    pages = render_pages(root, project_url, args.branch)
    if args.out:
        written = write_pages(pages, args.out)
        sys.stdout.write(f"Rendered {len(written)} pages to {args.out}: {', '.join(written)}\n")
        return 0
    if args.push:
        wiki_url = (args.wiki_url or f"{project_url}.wiki.git").rstrip("/")
        written = push_wiki(pages, wiki_url, args.message)
        sys.stdout.write(f"Synced {len(written)} pages to {wiki_url}: {', '.join(written)}\n")
        return 0
    sys.stdout.write(f"Dry-run: {len(pages)} wiki pages ready: {', '.join(sorted(pages))}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
