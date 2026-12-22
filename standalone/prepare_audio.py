"""Prepare audio declared by InkBoy card layouts, entirely offline."""
import argparse
from html import unescape
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import tempfile
import wave

SOUND = re.compile(r"\[sound:([^\]\x1f]{1,255})\]")
HTML_TAG = re.compile(r"<[^>]*>")
SAMPLE_RATE = 31250
MAX_SECONDS = 60


def cache_name(key):
    value = 14695981039346656037
    for byte in key.encode("utf-8"):
        value = ((value ^ byte) * 1099511628211) & 0xffffffffffffffff
    return f"{value:016x}.pcm"


def audio_pairs(metadata, names):
    """Return (recorded-audio field, speech-source field) from a layout."""
    if metadata == "inkboy:v1:language":
        return [(4, 0), (6, 5)]
    if not metadata.startswith("inkboy:v2:"):
        return []
    def resolve(match):
        return str(names[match.group(1)])
    try:
        metadata = re.sub(r"@\{([^}]+)\}", resolve, metadata)
    except KeyError:
        return []
    pairs = []
    for match in re.finditer(r"(?:detail|context|voice)\(([^)]*)\)", metadata):
        args = match.group(1).split(",")
        name = match.group(0).split("(", 1)[0]
        positions = {"detail": (4, 5), "context": (3, 4), "voice": (1, 2)}[name]
        try:
            pairs.append(tuple(None if args[i] == "-" else int(args[i]) for i in positions))
        except (IndexError, ValueError):
            continue
    return pairs


def clips(collection):
    """Yield cache key, optional original media name, and speech-source text."""
    with sqlite3.connect(collection.resolve().as_uri() + "?mode=ro", uri=True) as db:
        db.create_collation("unicase", lambda a, b: (a.casefold() > b.casefold()) - (a.casefold() < b.casefold()))
        # Template definitions are shared by all notes. Read field names once
        # and resolve any named audio components independently of deck name.
        field_names = {}
        for model, ordinal, name in db.execute("select ntid,ord,name from fields"):
            field_names.setdefault(model, {})[name] = ordinal
        templates = {}
        for model, ordinal, config in db.execute("select ntid,ord,config from templates not indexed"):
            match = re.search(rb"<!-- (inkboy:v[12]:[^\r\n]*?)\s*-->", config)
            if match:
                templates[(model, ordinal)] = audio_pairs(match.group(1).decode("utf-8"), field_names.get(model, {}))
        rows = db.execute("select distinct n.mid,c.ord,n.flds from notes n join cards c on c.nid=n.id")
        for model, card_ordinal, raw_fields in rows:
            fields = raw_fields.split("\x1f")
            pairs = templates.get((model, card_ordinal), [])
            if not pairs:
                for value in fields:
                    if value.startswith(("inkboy:v1:", "inkboy:v2:")):
                        pairs = audio_pairs(value, field_names.get(model, {}))
                        break
            for ordinal, source in pairs:
                raw = fields[source] if source is not None and 0 <= source < len(fields) else ""
                match = SOUND.search(fields[ordinal]) if ordinal is not None and 0 <= ordinal < len(fields) else None
                text = unescape(HTML_TAG.sub("", raw)).strip()
                if match:
                    name = match.group(1)
                    if len(name.encode()) <= 255:
                        yield name, name, text
                        continue
                if raw and text:
                    yield "tts:" + raw, None, text


def valid_media_source(media, name):
    if not name or Path(name).name != name or "/" in name or "\\" in name or name in (".", ".."):
        return None
    path = media / name
    return path if path.is_file() and path.resolve().parent == media.resolve() else None


def prepare(collection, media, sd, tts_model=None):
    if not collection.is_file() or not media.is_dir() or not sd.is_dir():
        raise ValueError("Collection, media folder and SD mount must exist")
    root = sd / "inkboy" / "audio"
    root.mkdir(parents=True, exist_ok=True)
    entries = dict((key, (name, text)) for key, name, text in clips(collection))
    voice = None
    if tts_model:
        from piper_tts import PiperVoice
        voice = PiperVoice.load(str(tts_model), download_dir=tts_model.parent)

    converted = missing = synthesized = 0
    keys = {}
    for key, (name, text) in sorted(entries.items()):
        filename = cache_name(key)
        if filename in keys and keys[filename] != key:
            raise ValueError("Audio cache key collision")
        keys[filename] = key
        source = valid_media_source(media, name)
        if source is None and (voice is None or not text):
            missing += 1
            continue
        destination = root / filename
        with tempfile.TemporaryDirectory(dir=root) as folder:
            temporary = Path(folder) / "clip.pcm"
            if source is None:
                source = Path(folder) / "speech.wav"
                with wave.open(str(source), "wb") as wav:
                    voice.synthesize_wav(text, wav)
                synthesized += 1
            subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", str(source),
                            "-vn", "-ac", "1", "-ar", str(SAMPLE_RATE), "-t", str(MAX_SECONDS),
                            "-f", "s16le", str(temporary)], check=True)
            size = temporary.stat().st_size
            if size == 0 or size % 2 or size > SAMPLE_RATE * MAX_SECONDS * 2:
                raise ValueError("Invalid converted audio")
            with temporary.open("rb") as file:
                os.fsync(file.fileno())
            os.replace(temporary, destination)
            converted += 1
    print(f"Prepared {converted} clips ({synthesized} synthesized); {missing} unavailable; {len(entries)} referenced")
    return converted, missing


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("collection", type=Path, help="Read-only Anki collection.anki2")
    parser.add_argument("media", type=Path, help="Anki collection.media directory")
    parser.add_argument("sd", type=Path, help="InkBoy SD mount")
    parser.add_argument("--tts-model", type=Path, help="Optional local Piper Mandarin voice .onnx file")
    args = parser.parse_args()
    prepare(args.collection, args.media, args.sd, args.tts_model)
