import hashlib
import importlib.util
import json
from pathlib import Path
import plistlib
import shutil
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile


SPEC = importlib.util.spec_from_file_location("release", Path(__file__).resolve().parents[1] / "release.py")
release = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(release)


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="keyforge-release-test-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        for name in (*release.MANIFESTS, "core/Cargo.lock", "frontends/gpui/Cargo.lock",
                     "README.md", "CHANGELOG.md", "LICENSE", "assets/icons/LICENSE.txt"):
            target = self.root / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(release.ROOT / name, target)
        self.version, self.notes = release.validate(self.root)

    def test_matching_release_extracts_only_its_versioned_notes(self):
        version, notes = release.validate(self.root, f"v{self.version}")
        self.assertEqual(version, self.version)
        self.assertIn("### Fixed", notes)
        self.assertNotIn("## [Unreleased]", notes)

    def test_tag_and_lock_mismatches_are_rejected_before_a_release(self):
        with self.assertRaisesRegex(ValueError, "must match"):
            release.validate(self.root, f"v{self.version}-beta.1")
        lock = self.root / "core/Cargo.lock"
        lock.write_text(lock.read_text().replace(
            f'name = "keyforge-core"\nversion = "{self.version}"',
            'name = "keyforge-core"\nversion = "0.0.0"',
        ))
        with self.assertRaisesRegex(ValueError, "Cargo.lock"):
            release.validate(self.root, f"v{self.version}")

    def test_unreleased_notes_cannot_substitute_for_missing_versioned_notes(self):
        (self.root / "CHANGELOG.md").write_text("# Changelog\n\n## [Unreleased]\nPending changes\n")
        with self.assertRaisesRegex(ValueError, "nonempty notes"):
            release.validate(self.root, f"v{self.version}")

    def test_archives_preserve_the_application_notices_and_checksums_without_overwriting(self):
        binary = self.root / "compiled-app"
        binary.write_bytes(b"compiled application payload")
        output = self.root / "dist"
        targets = ("x86_64-unknown-linux-gnu", "aarch64-apple-darwin", "x86_64-pc-windows-msvc")
        # Cargo metadata is an external build boundary, unrelated to archive I/O.
        with patch.object(release.subprocess, "check_output", return_value=json.dumps({"packages": []})):
            for target in targets:
                with self.subTest(target=target):
                    archive = release.package(self.root, binary, target, output)
                    prefix = f"keyforge-{self.version}-{target}/"
                    if "linux" in target:
                        with tarfile.open(archive) as bundle:
                            self.assertEqual(bundle.extractfile(prefix + "keyforge").read(), binary.read_bytes())
                            self.assertTrue(bundle.getmember(prefix + "keyforge").mode & 0o111)
                            self.assertEqual(bundle.extractfile(prefix + "LICENSE").read(), (self.root / "LICENSE").read_bytes())
                    else:
                        with zipfile.ZipFile(archive) as bundle:
                            if "apple" in target:
                                contents = prefix + "Keyforge.app/Contents/"
                                self.assertEqual(bundle.read(contents + "MacOS/keyforge"), binary.read_bytes())
                                self.assertTrue((bundle.getinfo(contents + "MacOS/keyforge").external_attr >> 16) & 0o111)
                                plist = plistlib.loads(bundle.read(contents + "Info.plist"))
                                self.assertEqual(plist["CFBundleShortVersionString"], self.version)
                                documents = contents + "Resources/"
                            else:
                                self.assertEqual(bundle.read(prefix + "keyforge.exe"), binary.read_bytes())
                                documents = prefix
                            self.assertEqual(bundle.read(documents + "notices/assets/icons/LICENSE.txt"),
                                             (self.root / "assets/icons/LICENSE.txt").read_bytes())
                    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
                    self.assertEqual(archive.with_name(archive.name + ".sha256").read_text(),
                                     f"{digest}  {archive.name}\n")
                    with self.assertRaises(FileExistsError):
                        release.package(self.root, binary, target, output)
                    self.assertEqual(hashlib.sha256(archive.read_bytes()).hexdigest(), digest)


if __name__ == "__main__":
    unittest.main()
