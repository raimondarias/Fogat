#!/usr/bin/env python3
"""Makes the lists of plugins that Fogat shows for Altay and Endstone.

    GITHUB_TOKEN=$(gh auth token) python3 -I scripts/bedrock-plugins.py <folder>

Without the token it also works, but takes some hours: GitHub answers few
questions to whoever does not say who they are. That is how the VPS makes them
every day (see deploy/plugins.sh of fogat-edge).

It leaves `altay-plugins.json` and `endstone-plugins.json`, which go in
catalog.xero.lol/files. Fogat only downloads what matches the hashes in them.

- Altay: its own hub, hub.getaltay.org, where a moderator looks at every version
  and everything is built from its code.
- Endstone has no such place: whoever calls their repository `endstone-plugin` on
  GitHub, or their package `endstone-…` on PyPI. Nobody reviews them, so every
  file is opened here, never run, to see that it really is a plugin.
"""
import concurrent.futures
import hashlib
import html
import io
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

HUB = "https://hub.getaltay.org"
GITHUB = "https://api.github.com"
LARGEST = 64 * 1024 * 1024
TOKEN = os.environ.get("GITHUB_TOKEN")
# Not plugins, or the example that everybody copies.
NOT_THESE = {"endstone", "endstone-example", "endstone-my-plugin", "endstone-test-plugin", "endstone-plugin", "endstone-stubgen"}


def get(url, limit=LARGEST):
    headers = {"User-Agent": "fogat-plugin-list"}
    if url.startswith(GITHUB + "/") and TOKEN:
        headers["Authorization"] = f"Bearer {TOKEN}"
    try:
        answer = urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=60)
    except urllib.error.HTTPError as err:
        # Without a token GitHub answers a few questions each hour: wait for the next.
        if err.code not in (403, 429) or not url.startswith(GITHUB) or err.headers.get("X-RateLimit-Remaining") != "0":
            raise
        time.sleep(max(1, int(err.headers["X-RateLimit-Reset"]) - time.time()) + 5)
        return get(url, limit)
    with answer:
        body = answer.read(limit + 1)
        if len(body) > limit:
            raise ValueError("too big")
        return body, answer.headers


def get_json(url):
    return json.loads(get(url)[0])


def quietly(work):
    """One that fails is left out, and said."""

    def run(item):
        try:
            return work(item)
        except (urllib.error.URLError, ValueError, KeyError, zipfile.BadZipFile, TimeoutError) as err:
            print(f"  without {item}: {err}", file=sys.stderr)
            return None

    return run


def all_of(work, items):
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        return [found for found in pool.map(quietly(work), items) if found]


def text_of(piece):
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", piece))).strip()


def about_repo(repo):
    try:
        data = get_json(f"{GITHUB}/repos/{repo}")
        return data["stargazers_count"], data["pushed_at"]
    except (urllib.error.URLError, KeyError):
        return 0, None


# ---- Altay ----


def altay_card(card):
    """What the front page of the hub says of one."""
    slug = re.search(r'href="/p/([a-z0-9._-]+)"', card, re.I)
    title = re.search(r'cardTitle"[^>]*>(.*?)</a>', card, re.S)
    body = re.search(r'cardBody"[^>]*>(.*?)</p>', card, re.S)
    words = re.search(r'keywords"[^>]*>(.*?)</ul>', card, re.S)
    icon = re.search(r'src="(/icon/[^"]+)"', card)
    if not slug or not title:
        return None
    return {
        "slug": slug[1],
        "title": text_of(title[1]),
        "description": text_of(body[1]) if body else "",
        "tags": [text_of(one) for one in re.findall(r"<li[^>]*>(.*?)</li>", words[1], re.S)] if words else [],
        "icon": HUB + html.unescape(icon[1]) if icon else None,
    }


def altay_plugin(card):
    page = get(f"{HUB}/p/{card['slug']}")[0].decode("utf-8", "replace")
    version = re.search(rf'href="/download/{re.escape(card["slug"])}/([^"/]+)"', page)
    repo = re.search(r"Published [^.]{0,60}? from ([\w.-]+/[\w.-]+) at ", text_of(page))
    if not version or not repo:
        raise ValueError("no version or source")
    url = f"{HUB}/download/{card['slug']}/{version[1]}"
    body, headers = get(url)
    sha256 = hashlib.sha256(body).hexdigest()
    if sha256 != headers.get("X-Content-Sha256"):
        raise ValueError("it is not what its hub says")
    if b"__HALT_COMPILER();" not in body[: 1024 * 1024]:
        raise ValueError("not a phar")
    name = re.search(r'filename="([\w.-]+\.phar)"', headers.get("Content-Disposition", ""))
    stars, updated = about_repo(repo[1])
    return {
        "id": card["slug"],
        "title": card["title"],
        "repo": repo[1],
        "description": card["description"][:300],
        "tags": card["tags"][:6],
        "icon": card["icon"],
        "stars": stars,
        "updated": updated,
        "version": urllib.parse.unquote(version[1]),
        "file": {"name": name[1] if name else f"{card['slug']}.phar", "url": url, "size": len(body), "sha256": sha256},
    }


def altay():
    cards, number = {}, 1
    while number < 30:
        page = get(f"{HUB}/?page={number}")[0].decode("utf-8", "replace")
        grid = re.search(r'__grid"[^>]*>(.*)', page, re.S)
        found = [altay_card(one) for one in re.split(r'(?=<li[^>]*><div class="[^"]*cardHead)', grid[1] if grid else "")]
        new = [one for one in found if one and one["slug"] not in cards]
        if not new:
            break
        cards.update({one["slug"]: one for one in new})
        number += 1
    return all_of(altay_plugin, cards.values())


# ---- Endstone ----


def read_wheel(body):
    """Its name, version and summary, if it is a plugin that any PC can load."""
    with zipfile.ZipFile(io.BytesIO(body)) as wheel:
        names = wheel.namelist()
        points = next(one for one in names if one.endswith(".dist-info/entry_points.txt"))
        about = next(one for one in names if one.endswith(".dist-info/METADATA"))
        if not re.search(r"^\[endstone\]\s*$", wheel.read(points).decode(), re.M):
            raise ValueError("not a plugin")
        head = wheel.read(about).decode("utf-8", "replace").split("\n\n")[0]
    field = lambda name: (re.search(rf"^{name}: (.*)$", head, re.M) or [None, ""])[1].strip()
    if not re.match(r"endstone[-_.]", field("Name"), re.I):
        raise ValueError("Endstone does not load one with that name")
    return field("Name"), field("Version"), field("Summary")


def is_for_all(name):
    return name.endswith("-py3-none-any.whl") or name.endswith("-py2.py3-none-any.whl")


def endstone_entry(name, url, body, repo, description, icon, stars, updated):
    package, version, summary = read_wheel(body)
    title = re.sub(r"[-_]+", " ", re.sub(r"^endstone[-_]|[-_]plugin$", "", package, flags=re.I)).strip()
    return {
        "id": re.sub(r"[-_.]+", "-", package).lower(),
        "title": title[:1].upper() + title[1:],
        "repo": repo,
        "description": (description or summary or "")[:300],
        "tags": [],
        "icon": icon,
        "stars": stars,
        "updated": updated,
        "version": version,
        "file": {"name": name, "url": url, "size": len(body), "sha256": hashlib.sha256(body).hexdigest()},
    }


def from_github(repo):
    release = get_json(f"{GITHUB}/repos/{repo['full_name']}/releases/latest")
    asset = next((one for one in release["assets"] if is_for_all(one["name"])), None)
    if not asset:
        raise ValueError("no file for every PC in its last version")
    body, _ = get(asset["browser_download_url"])
    digest = (asset.get("digest") or "").removeprefix("sha256:")
    if digest and digest != hashlib.sha256(body).hexdigest():
        raise ValueError("it is not what GitHub says")
    avatar = repo["owner"]["avatar_url"].split("?")[0] + "?s=96"
    return endstone_entry(
        asset["name"], asset["browser_download_url"], body, repo["full_name"], repo["description"], avatar, repo["stargazers_count"], repo["pushed_at"]
    )


def from_pypi(name):
    data = get_json(f"https://pypi.org/pypi/{name}/json")
    file = next((one for one in data["urls"] if is_for_all(one["filename"]) and not one["yanked"]), None)
    if not file:
        raise ValueError("no file for every PC")
    links = " ".join((data["info"].get("project_urls") or {}).values())
    repo = re.search(r"github\.com/([\w.-]+/[\w.-]+?)(?:\.git)?(?:[/#?\s]|$)", links)
    if not repo:
        raise ValueError("it does not say where its code is")
    body, _ = get(file["url"])
    if file["digests"]["sha256"] != hashlib.sha256(body).hexdigest():
        raise ValueError("it is not what PyPI says")
    stars, _ = about_repo(repo[1])
    avatar = f"https://avatars.githubusercontent.com/{repo[1].split('/')[0]}?s=96"
    return endstone_entry(file["filename"], file["url"], body, repo[1], "", avatar, stars, file["upload_time_iso_8601"])


def endstone():
    repos = {}
    for topic in ("endstone-plugin", "endstone"):
        for page in (1, 2, 3):
            query = urllib.parse.quote(f"topic:{topic} archived:false")
            found = get_json(f"{GITHUB}/search/repositories?q={query}&per_page=100&page={page}")["items"]
            repos.update({one["full_name"]: one for one in found if one["name"].lower() not in NOT_THESE})
            if len(found) < 100:
                break
    names = re.findall(rb"/simple/(endstone-[a-z0-9-]+)/", get("https://pypi.org/simple/", 2**28)[0])
    names = sorted({one.decode() for one in names} - NOT_THESE)
    both = all_of(from_github, [Repo(one) for one in repos.values()]) + all_of(from_pypi, names)
    # The same one in both places: the newest, and of two alike, GitHub's.
    best = {}
    for one in both:
        if one["id"] in NOT_THESE:
            continue
        old = best.get(one["id"])
        if old is None or (old["repo"].lower() == one["repo"].lower() and numbers(one) > numbers(old)):
            best[one["id"]] = one
    return list(best.values())


def numbers(one):
    return [int(part) for part in re.findall(r"\d+", one["version"])]


class Repo(dict):
    def __str__(self):
        return self["full_name"]


def main():
    folder = sys.argv[1]
    for name, make in (("altay", altay), ("endstone", endstone)):
        plugins = sorted(make(), key=lambda one: (-one["stars"], one["id"]))
        # One day without an answer is not a day without plugins.
        if len(plugins) < 10:
            sys.exit(f"only {len(plugins)} for {name}: nothing is written")
        target = os.path.join(folder, f"{name}-plugins.json")
        with open(target + ".new", "w", encoding="utf-8") as file:
            json.dump({"version": 1, "plugins": plugins}, file, ensure_ascii=False, indent=1)
        os.replace(target + ".new", target)
        print(f"{name}: {len(plugins)}")


main()
