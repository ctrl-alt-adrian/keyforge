"""Validate release metadata and package an existing build; never publish or tag."""

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile


ROOT = Path(__file__).resolve().parents[1]
MANIFESTS = ("core/Cargo.toml", "frontends/gpui/Cargo.toml")
TARGETS = (
    "x86_64-unknown-linux-gnu",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
)


def validate(root, tag=None):
    packages = [tomllib.loads((root / path).read_text(encoding="utf-8"))["package"] for path in MANIFESTS]
    version = packages[0]["version"]
    if not re.fullmatch(r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)", version):
        raise ValueError("Release version must be a stable X.Y.Z version")
    if any(package["version"] != version for package in packages):
        raise ValueError("Core and frontend versions must match")
    if tag is not None and tag != f"v{version}":
        raise ValueError(f"Tag {tag!r} must match v{version}")
    for path in ("core/Cargo.lock", "frontends/gpui/Cargo.lock"):
        locked = tomllib.loads((root / path).read_text(encoding="utf-8"))["package"]
        expected = packages[:1] if path.startswith("core/") else packages
        for package in expected:
            if not any(p["name"] == package["name"] and p["version"] == version for p in locked):
                raise ValueError(f"{path} does not match {package['name']} {version}")
    if f"https://img.shields.io/badge/version-v{version}-" not in (root / "README.md").read_text(encoding="utf-8"):
        raise ValueError("README version badge must match the package version")
    changelog = (root / "CHANGELOG.md").read_text(encoding="utf-8")
    sections = re.split(r"^## \[([^\]]+)\].*$", changelog, flags=re.MULTILINE)
    notes = next((body.strip() for heading, body in zip(sections[1::2], sections[2::2]) if heading == version), "")
    if not notes:
        raise ValueError(f"CHANGELOG.md needs nonempty notes under ## [{version}]")
    return version, notes


def copy_notices(root, destination, target):
    for name in ("LICENSE", "README.md", "CHANGELOG.md"):
        shutil.copy2(root / name, destination / name)
    notices = destination / "notices"
    for path in (root / "assets").rglob("*"):
        if path.is_file() and ("LICENSE" in path.name.upper() or path.name == "README.md"):
            output = notices / path.relative_to(root)
            output.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, output)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target,
         "--manifest-path", str(root / MANIFESTS[1])], cwd=root, text=True, encoding="utf-8",
    ))
    dependencies = []
    for package in metadata["packages"]:
        if package["name"] in ("keyforge-core", "keyforge-gpui"):
            continue
        dependencies.append({key: package[key] for key in ("name", "version", "license", "repository")})
        directory = Path(package["manifest_path"]).parent
        candidates = [path for path in directory.iterdir()
                      if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING", "NOTICE"))]
        if package.get("license_file"):
            candidates.append(directory / package["license_file"])
        for path in candidates:
            if path.is_file():
                output = notices / "dependencies" / f"{package['name']}-{package['version']}" / path.name
                output.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, output)
    notices.mkdir(parents=True, exist_ok=True)
    (notices / "dependencies.json").write_text(json.dumps(dependencies, indent=2) + "\n", encoding="utf-8")


def package(root, binary, target, output):
    version, _ = validate(root)
    if target not in TARGETS:
        raise ValueError(f"Unsupported release target: {target}")
    binary = binary.resolve(strict=True)
    if not binary.is_file():
        raise ValueError("Select a compiled application executable")
    name = f"keyforge-{version}-{target}"
    extension = ".tar.gz" if target.endswith("linux-gnu") else ".zip"
    output.mkdir(parents=True, exist_ok=True)
    archive = output / (name + extension)
    checksum = archive.with_name(archive.name + ".sha256")
    if archive.exists() or checksum.exists():
        raise FileExistsError(f"Release artifacts already exist for {name}")
    with tempfile.TemporaryDirectory(prefix="keyforge-package-") as temporary:
        staging = Path(temporary) / name
        staging.mkdir()
        documents = staging
        executable = staging / ("keyforge.exe" if "windows" in target else "keyforge")
        if target.endswith("apple-darwin"):
            contents = staging / "Keyforge.app" / "Contents"
            executable = contents / "MacOS" / "keyforge"
            documents = contents / "Resources"
            documents.mkdir(parents=True)
            with (contents / "Info.plist").open("wb") as plist:
                plistlib.dump({
                    "CFBundleIdentifier": "dev.keyforge.Keyforge",
                    "CFBundleName": "Keyforge",
                    "CFBundleDisplayName": "Keyforge",
                    "CFBundleExecutable": "keyforge",
                    "CFBundlePackageType": "APPL",
                    "CFBundleVersion": version,
                    "CFBundleShortVersionString": version,
                    "LSMinimumSystemVersion": "15.0",
                    "NSHighResolutionCapable": True,
                }, plist)
        executable.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(binary, executable)
        executable.chmod(0o755)
        copy_notices(root, documents, target)
        if extension == ".tar.gz":
            with tarfile.open(archive, "x:gz") as bundle:
                bundle.add(staging, arcname=name)
        else:
            # Cargo license files can carry epoch timestamps outside ZIP's range.
            with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED,
                                 strict_timestamps=False) as bundle:
                for path in sorted(staging.rglob("*")):
                    bundle.write(path, path.relative_to(staging.parent))
    with archive.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256").hexdigest()
    with checksum.open("x", encoding="utf-8") as file:
        file.write(f"{digest}  {archive.name}\n")
    return archive


def sign(archive, zipsign):
    archive = archive.resolve(strict=True)
    zipsign = zipsign.resolve(strict=True)
    key = os.environ.get("KEYFORGE_UPDATE_SIGNING_KEY", "")
    if not key:
        raise ValueError("KEYFORGE_UPDATE_SIGNING_KEY must be configured before release")
    raw = base64.b64decode(key, validate=True)
    if len(raw) != 64:
        raise ValueError("The update signing key must decode to a 64-byte zipsign keypair")
    kind = "tar" if archive.name.endswith(".tar.gz") else "zip" if archive.suffix == ".zip" else None
    if kind is None:
        raise ValueError("Only tar.gz and zip release archives can be signed")
    with tempfile.TemporaryDirectory(prefix="keyforge-sign-") as temporary:
        private = Path(temporary) / "private.key"
        with os.fdopen(os.open(private, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as file:
            file.write(raw)
        subprocess.run([str(zipsign), "sign", kind, str(archive), str(private)], check=True)
    subprocess.run([str(zipsign), "verify", kind, str(archive), str(ROOT / "core/update-public-key.pub")], check=True)
    with archive.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256").hexdigest()
    # Signing changes archive bytes; the sidecar must describe the signed artifact.
    archive.with_name(archive.name + ".sha256").write_text(f"{digest}  {archive.name}\n", encoding="utf-8")
    print(f"Signed and verified {archive.name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("validate")
    check.add_argument("--tag")
    check.add_argument("--notes-file", type=Path)
    bundle = commands.add_parser("package")
    bundle.add_argument("--binary", type=Path, required=True)
    bundle.add_argument("--target", choices=TARGETS, required=True)
    bundle.add_argument("--output", type=Path, default=ROOT / "dist")
    signing = commands.add_parser("sign", help="Sign an archive and refresh its checksum")
    signing.add_argument("--archive", type=Path, required=True)
    signing.add_argument("--zipsign", type=Path, required=True)
    args = parser.parse_args()
    try:
        if args.command == "validate":
            version, notes = validate(ROOT, args.tag)
            if args.notes_file:
                args.notes_file.write_text(notes + "\n", encoding="utf-8")
            print(f"Release metadata matches v{version}")
        elif args.command == "package":
            print(package(ROOT, args.binary, args.target, args.output))
        else:
            sign(args.archive, args.zipsign)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Release preparation: {error}\n")


if __name__ == "__main__":
    main()
