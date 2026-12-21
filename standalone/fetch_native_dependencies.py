"""Fetch the pinned, unchanged SQLite and Zstandard sources for InkBoy."""
from hashlib import sha256
from pathlib import Path
import shutil
import subprocess
import tempfile
import urllib.request
import zipfile

SQLITE_URL = "https://www.sqlite.org/2025/sqlite-amalgamation-3500400.zip"
SQLITE_SHA256 = "1d3049dd0f830a025a53105fc79fd2ab9431aea99e137809d064d8ee8356b032"
ZSTD_URL = "https://github.com/facebook/zstd.git"
ZSTD_COMMIT = "f8745da6ff1ad1e7bab384bd1f9d742439278e99"


def fetch(directory):
    directory.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        archive = work / "sqlite.zip"
        urllib.request.urlretrieve(SQLITE_URL, archive)
        if sha256(archive.read_bytes()).hexdigest() != SQLITE_SHA256:
            raise RuntimeError("SQLite SHA-256 does not match the pinned source")
        sqlite = work / "sqlite"
        sqlite.mkdir()
        with zipfile.ZipFile(archive) as package:
            for name in ("sqlite3.c", "sqlite3.h"):
                (sqlite / name).write_bytes(package.read("sqlite-amalgamation-3500400/" + name))
        source = work / "zstd"
        subprocess.run(["git", "clone", "--depth", "1", "--branch", "v1.5.7",
                        ZSTD_URL, str(source)], check=True)
        commit = subprocess.check_output(["git", "-C", str(source), "rev-parse", "HEAD"], text=True).strip()
        if commit != ZSTD_COMMIT:
            raise RuntimeError("Zstandard commit does not match the pinned source")
        zstd = work / "selected-zstd"
        zstd.mkdir()
        for folder in ("common", "compress", "decompress"):
            shutil.copytree(source / "lib" / folder, zstd / folder)
        for name in ("zstd.h", "zstd_errors.h"):
            shutil.copy2(source / "lib" / name, zstd / name)
        shutil.copy2(source / "LICENSE", zstd / "LICENSE")
        for name, path in (("sqlite", sqlite), ("zstd", zstd)):
            destination = directory / name
            # Source files are generated in the vendor directory. Keep unrelated
            # existing files and overwrite only the pinned source names.
            shutil.copytree(path, destination, dirs_exist_ok=True)
    print("Pinned SQLite 3.50.4 and Zstandard 1.5.7 sources ready.")


if __name__ == "__main__":
    fetch(Path(__file__).resolve().parent / "vendor")
