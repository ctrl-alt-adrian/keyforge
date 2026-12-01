"""Create x86-64 Linux installers from an existing optimized Keyforge executable."""

import argparse
import hashlib
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request

import release


LINUXDEPLOY_VERSION = "1-alpha-20251107-1"
LINUXDEPLOY_SHA256 = "c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d"
RUNTIME_VERSION = "20251108"
RUNTIME_SHA256 = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
TARGET = "x86_64-unknown-linux-gnu"


def verified_tool(directory, name, url, expected):
    tool = directory / name
    candidate = tool
    if not tool.exists():
        directory.mkdir(parents=True, exist_ok=True)
        candidate = tool.with_suffix(".download")
        with urllib.request.urlopen(url, timeout=60) as response, candidate.open("wb") as file:
            shutil.copyfileobj(response, file)
    with candidate.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256").hexdigest()
    if digest != expected:
        raise ValueError(f"Checksum mismatch for {candidate}; remove it before retrying")
    if candidate != tool:
        candidate.rename(tool)
    tool.chmod(0o755)
    return tool.resolve()


def glibc_requirement(binary):
    source = subprocess.check_output(["readelf", "--version-info", str(binary)], text=True)
    versions = [tuple(map(int, version.split(".")))
                for version in re.findall(r"\bGLIBC_([0-9.]+)", source)]
    if not versions:
        raise ValueError("The executable must be a dynamically linked GNU/Linux build")
    required = max(versions)
    if required > (2, 35):
        raise ValueError("Build on Ubuntu 22.04 or older: the executable requires glibc "
                         + ".".join(map(str, required)))
    return ".".join(map(str, required))


def stage(root, binary, directory):
    executable = directory / "usr/bin/keyforge"
    executable.parent.mkdir(parents=True)
    shutil.copy2(binary, executable)
    executable.chmod(0o755)
    for source, destination in [
        ("dev.keyforge.Keyforge.desktop", "usr/share/applications/dev.keyforge.Keyforge.desktop"),
        ("keyforge.svg", "usr/share/icons/hicolor/scalable/apps/keyforge.svg"),
    ]:
        output = directory / destination
        output.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(root / "packaging/linux" / source, output)
    documents = directory / "usr/share/doc/keyforge"
    documents.mkdir(parents=True)
    release.copy_notices(root, documents, TARGET)
    shutil.copy2(root / "LICENSE", documents / "copyright")
    subprocess.run(["desktop-file-validate", str(directory / "usr/share/applications/dev.keyforge.Keyforge.desktop")], check=True)


def deb(directory, output, version, glibc):
    control = directory / "DEBIAN/control"
    control.parent.mkdir()
    control.write_text(f"""Package: keyforge
Version: {version}
Architecture: amd64
Maintainer: Adrian Thomas <3031275+ctrl-alt-adrian@users.noreply.github.com>
Section: devel
Priority: optional
Homepage: https://github.com/ctrl-alt-adrian/keyforge
Depends: libc6 (>= {glibc}), libgcc-s1, libxcb1, libxcb-xkb1, libxkbcommon0, libxkbcommon-x11-0, libfontconfig1, libfreetype6, libwayland-client0, libvulkan1
Description: ZMK keymap editor and firmware build application
 Native keyboard configuration editor with explicit source saves and local builds.
""", encoding="utf-8")
    subprocess.run(["dpkg-deb", "--root-owner-group", "--build", str(directory), str(output)], check=True)
    shutil.rmtree(control.parent)


def rpm(directory, output, version, work):
    spec = work / "keyforge.spec"
    spec.write_text(f"""%global debug_package %{{nil}}
Name: keyforge
Version: {version}
Release: 1
Summary: ZMK keymap editor and firmware build application
License: LicenseRef-Keyforge-Source-Available-1.0
URL: https://github.com/ctrl-alt-adrian/keyforge
BuildArch: x86_64
Requires: libfontconfig.so.1()(64bit), libfreetype.so.6()(64bit), libwayland-client.so.0()(64bit), libvulkan.so.1()(64bit)

%description
Native keyboard configuration editor with explicit source saves and local builds.

%install
mkdir -p "%{{buildroot}}"
cp -a {shlex.quote(str(directory) + '/.')} "%{{buildroot}}/"

%files
/usr/bin/keyforge
/usr/share/applications/dev.keyforge.Keyforge.desktop
/usr/share/icons/hicolor/scalable/apps/keyforge.svg
%dir /usr/share/doc/keyforge
%license /usr/share/doc/keyforge/LICENSE
%license /usr/share/doc/keyforge/copyright
%license /usr/share/doc/keyforge/notices
%doc /usr/share/doc/keyforge/README.md
%doc /usr/share/doc/keyforge/CHANGELOG.md
""", encoding="utf-8")
    top = work / "rpmbuild"
    subprocess.run(["rpmbuild", "-bb", "--define", f"_topdir {top}",
                    "--define", "_build_id_links none", str(spec)], check=True)
    shutil.copy2(top / "RPMS/x86_64" / f"keyforge-{version}-1.x86_64.rpm", output)


def appimage(root, directory, output, tool, runtime):
    apprun = directory.parent / "AppRun"
    shutil.copy2(root / "packaging/linux/AppRun", apprun)
    apprun.chmod(0o755)
    notices = directory / "usr/share/doc/keyforge/notices/appimage-runtime"
    notices.mkdir(parents=True)
    shutil.copy2(root / "packaging/linux/AppImage-runtime-LICENSE.txt", notices / "LICENSE.txt")
    command = [str(tool), "--appimage-extract-and-run", "--appdir", str(directory),
               "--desktop-file", str(root / "packaging/linux/dev.keyforge.Keyforge.desktop"),
               # Keyboard/Compose data comes from the host and needs its matching XKB library.
               "--exclude-library", "libxkbcommon.so*",
               "--custom-apprun", str(apprun), "--output", "appimage"]
    # GPUI loads these libraries dynamically, so ELF dependency scanning alone misses them.
    libraries = subprocess.check_output(["ldconfig", "-p"], text=True)
    for name in ["libfontconfig.so.1", "libfreetype.so.6", "libwayland-client.so.0"]:
        line = next((line for line in libraries.splitlines() if line.strip().startswith(name + " ")), None)
        if line is None:
            raise ValueError(f"Install the Linux runtime library {name} before packaging")
        command.extend(["--library", line.rsplit(" => ", 1)[1]])
    # The AppImage carries copies of system libraries; retain their distribution notices.
    inputs = [directory / "usr/bin/keyforge"] + [Path(value) for value in command
              if value.startswith("/lib/") or value.startswith("/usr/lib/")]
    owners = set()
    for library in inputs:
        dependencies = subprocess.check_output(["ldd", str(library)], text=True)
        paths = set(re.findall(r"=> (/\S+)", dependencies))
        if str(library).startswith(("/lib/", "/usr/lib/")):
            paths.add(str(library))
        for path in paths:
            query = subprocess.run(["dpkg-query", "-S", path], text=True, capture_output=True)
            if query.returncode and path.startswith("/lib/"):
                query = subprocess.run(["dpkg-query", "-S", "/usr" + path], text=True, capture_output=True)
            if query.returncode:
                raise ValueError(f"Cannot identify the license owner of {path}")
            owners.update(line.split(": ", 1)[0].split(":", 1)[0] for line in query.stdout.splitlines())
    for owner in owners:
        source = Path("/usr/share/doc") / owner / "copyright"
        destination = directory / "usr/share/doc/keyforge/notices/native" / owner
        destination.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, destination / "copyright")
    environment = os.environ.copy()
    environment.update(ARCH="x86_64", LDAI_OUTPUT=str(output),
                       LDAI_RUNTIME_FILE=str(runtime), APPIMAGE_EXTRACT_AND_RUN="1")
    subprocess.run(command, env=environment, check=True)


def package(root, binary, output, tools):
    version, _ = release.validate(root)
    binary = binary.resolve(strict=True)
    with binary.open("rb") as file:
        header = file.read(20)
    if header[:6] != b"\x7fELF\x02\x01" or header[18:20] != b"\x3e\x00":
        raise ValueError("Select the x86-64 Linux executable")
    glibc = glibc_requirement(binary)
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    names = [f"Keyforge_{version}_amd64.deb", f"Keyforge-{version}-1.x86_64.rpm",
             f"Keyforge_{version}_amd64.AppImage", f"Keyforge_{version}_amd64.AppImage.tar.gz"]
    if any((output / name).exists() or (output / (name + ".sha256")).exists() for name in names):
        raise FileExistsError("Linux packages already exist; select an empty output directory")
    tool = verified_tool(tools, "linuxdeploy-x86_64.AppImage",
                         "https://github.com/linuxdeploy/linuxdeploy/releases/download/"
                         f"{LINUXDEPLOY_VERSION}/linuxdeploy-x86_64.AppImage", LINUXDEPLOY_SHA256)
    runtime = verified_tool(tools, "runtime-x86_64",
                            "https://github.com/AppImage/type2-runtime/releases/download/"
                            f"{RUNTIME_VERSION}/runtime-x86_64", RUNTIME_SHA256)
    with tempfile.TemporaryDirectory(prefix="keyforge-linux-") as temporary:
        work = Path(temporary)
        directory = work / "AppDir"
        stage(root, binary, directory)
        deb(directory, output / names[0], version, glibc)
        rpm(directory, output / names[1], version, work)
        appimage(root, directory, output / names[2], tool, runtime)
        with tarfile.open(output / names[3], "x:gz") as bundle:
            bundle.add(output / names[2], arcname=names[2])
    for name in names:
        release.write_checksum(output / name)
        print(output / name)
    print(f"Linux executable requires glibc {glibc}; packages target x86-64.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=release.ROOT / "dist")
    parser.add_argument("--tools", type=Path, default=release.ROOT / "target/packaging-tools")
    args = parser.parse_args()
    try:
        package(release.ROOT, args.binary, args.output, args.tools)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Linux packaging: {error}\n")


if __name__ == "__main__":
    main()
