#!/usr/bin/env python3
"""Fill packaging/ manifests with the checksums of a published release.
usage: make-manifests.py v0.2.0   (reads SHA256SUMS-* from the GitHub release, writes packaging/*)"""
import json, pathlib, subprocess, sys, tempfile

tag = sys.argv[1]
ver = tag.lstrip("v")
root = pathlib.Path(__file__).resolve().parent.parent
sums = {}
with tempfile.TemporaryDirectory() as d:
    subprocess.run(["gh", "release", "download", tag, "-p", "SHA256SUMS-*", "-D", d, "-R", "aniket-3001/rexact"], check=True)
    for f in pathlib.Path(d).glob("SHA256SUMS-*.txt"):
        for line in f.read_text().splitlines():
            h, name = line.split()
            sums[name.lstrip("*")] = h
base = f"https://github.com/aniket-3001/rexact/releases/download/{tag}"
mac, lin, win = "rexact-macos-arm64", "rexact-linux-x86_64", "rexact-windows-x86_64.exe"

(root / "packaging/homebrew/rexact.rb").write_text(f'''class Rexact < Formula
  desc "Prove regex equivalence with evidence, find ReDoS, compare dialects"
  homepage "https://github.com/aniket-3001/rexact"
  version "{ver}"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "{base}/{mac}"
      sha256 "{sums[mac]}"
    end
  end
  on_linux do
    on_intel do
      url "{base}/{lin}"
      sha256 "{sums[lin]}"
    end
  end

  def install
    bin.install Dir["rexact-*"].first => "rexact"
  end

  test do
    assert_match "EQUIVALENT", shell_output("#{{bin}}/rexact equiv a a")
  end
end
''')
(root / "packaging/scoop/rexact.json").write_text(json.dumps({
    "version": ver, "description": "Prove regex equivalence with evidence, find ReDoS, compare dialects",
    "homepage": "https://github.com/aniket-3001/rexact", "license": "MIT OR Apache-2.0",
    "architecture": {"64bit": {"url": f"{base}/{win}#/rexact.exe", "hash": sums[win]}},
    "bin": "rexact.exe",
    "checkver": "github", "autoupdate": {"architecture": {"64bit": {"url": "https://github.com/aniket-3001/rexact/releases/download/v$version/rexact-windows-x86_64.exe#/rexact.exe"}}},
}, indent=2) + "\n")
(root / "packaging/winget/aniket3001.rexact.yaml").write_text(f'''PackageIdentifier: aniket3001.rexact
PackageVersion: {ver}
PackageLocale: en-US
Publisher: aniket-3001
PackageName: Rexact
License: MIT OR Apache-2.0
ShortDescription: Prove regex equivalence with evidence, find ReDoS, compare dialects
Installers:
  - Architecture: x64
    InstallerType: portable
    InstallerUrl: {base}/{win}
    InstallerSha256: {sums[win].upper()}
    Commands: [rexact]
ManifestType: singleton
ManifestVersion: 1.6.0
''')
print("wrote manifests for", tag)
