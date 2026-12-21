"""One-time SD setup for InkBoy Anki."""
import argparse
import getpass
import os
from pathlib import Path
import tempfile
import zipfile


def config_file(path):
    fields = {}
    if path.exists():
        for line in path.read_text().splitlines():
            if line and not line.startswith("#") and "=" in line:
                name, value = line.split("=", 1)
                fields[name] = value
    return fields


def protect_write(path, text):
    with tempfile.NamedTemporaryFile(dir=path.parent, mode="w", delete=False) as file:
        temporary = Path(file.name)
        try:
            file.write(text)
            file.flush()
            os.fsync(file.fileno())
            os.replace(temporary, path)
        finally:
            temporary.unlink(missing_ok=True)


def provision(sd, archive, key_file=None, timezone="GMT0BST,M3.5.0/1,M10.5.0/2", replace=False):
    if not sd.is_dir():
        raise ValueError("SD card mount directory not found")
    root = sd / "inkboy"
    root.mkdir(exist_ok=True)
    target = root / "standalone.cfg"
    if target.exists() and not replace:
        raise FileExistsError("Standalone configuration already exists; use --replace to update it")
    old = config_file(target)
    ssid = old.get("ssid") or input("Wi-Fi network name: ")
    password = old.get("password") if "password" in old else getpass.getpass("Wi-Fi password: ")
    if key_file:
        key = key_file.read_text().strip()
    else:
        from anki.collection import Collection
        with tempfile.TemporaryDirectory() as directory:
            collection = Collection(str(Path(directory) / "login.anki2"))
            try:
                auth = collection.sync_login(input("AnkiWeb email: "), getpass.getpass("AnkiWeb password: "), None)
                key = auth.hkey
            finally:
                collection.close()
    values = {"ssid": ssid, "password": password, "key": key, "timezone": timezone}
    for field, maximum in (("ssid", 32), ("password", 64), ("key", 128), ("timezone", 95)):
        value = values[field]
        if (not value and field != "password") or len(value.encode()) > maximum or any(c in value for c in "\r\n\0"):
            raise ValueError(f"Invalid {field}")
    with zipfile.ZipFile(archive) as package:
        # Only extract the exact expected asset file set, not arbitrary paths.
        required = [f"inkboy/fonts/font-{size}.ibf" for size in (10, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64)]
        required.append("inkboy/fonts/OFL.txt")
        for name in required:
            destination = sd / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            with destination.open("wb") as file:
                file.write(package.read(name))
                file.flush(); os.fsync(file.fileno())
    protect_write(target, "".join(f"{key}={value}\n" for key, value in values.items()))
    print("Standalone configuration and font assets prepared.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sd", type=Path, help="SD card mount directory")
    parser.add_argument("--assets", type=Path, default=Path(__file__).parents[1] / "dist/inkboy-standalone-sd-assets.zip")
    parser.add_argument("--key-file", type=Path, help="Optional existing AnkiWeb sync key file")
    parser.add_argument("--timezone", default="GMT0BST,M3.5.0/1,M10.5.0/2")
    parser.add_argument("--replace", action="store_true")
    args = parser.parse_args()
    provision(args.sd, args.assets, args.key_file, args.timezone, args.replace)
