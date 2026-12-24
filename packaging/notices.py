"""Collect the license files for the locked native Linux and Windows dependency trees."""
from pathlib import Path
import json
import re
import subprocess


def app_version():
    cargo_toml = Path("Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'^version\s*=\s*"([^"]+)"', cargo_toml, re.MULTILINE)
    if not match:
        raise RuntimeError("Could not read package version from Cargo.toml")
    return match.group(1)


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--locked", "--offline"], text=True)


def packages():
    used = {}
    for target in ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnu"]:
        metadata = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))
        for package in metadata["packages"]:
            if package["source"]:
                used[package["id"]] = package
    return sorted(used.values(), key=lambda p: (p["name"], p["version"]))


def licenses(folder):
    for path in sorted(folder.iterdir()):
        if path.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
            if path.is_file():
                yield path
            else:
                yield from (item for item in sorted(path.rglob("*")) if item.is_file())
    if folder.name.startswith("epaint_default_fonts-"):
        yield from sorted((folder / "fonts").glob("*.txt"))


texts = {}
lines = [f"Wallpapers {app_version()}", "Third-party components and license notices", ""]
for package in packages():
    folder = Path(package["manifest_path"]).parent
    license_ids = []
    for path in licenses(folder):
        text = path.read_text(errors="replace").strip()
        if text and text not in texts:
            texts[text] = len(texts) + 1
        if text:
            license_ids.append(str(texts[text]))
    lines.append(f"{package['name']} {package['version']}  {package['license']}  {' '.join(license_ids)}")
    if package["authors"]:
        lines.append("  " + ", ".join(package["authors"]))
    if package["repository"]:
        lines.append("  " + package["repository"])

lines += ["", "License texts", ""]
for text, index in texts.items():
    lines += [f"[{index}]", text, ""]
lines += ["Rust standard library", "Copyright the Rust Project Contributors",
          "https://doc.rust-lang.org/std/", "https://www.rust-lang.org/policies/licenses/"]
Path("ThirdPartyNotices.txt").write_text("\n".join(lines) + "\n")
