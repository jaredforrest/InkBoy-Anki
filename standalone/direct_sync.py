"""Executable host reference for Anki sync protocol 11, initial download and restricted review sync.

The embedded transport will use the same request and response formats. This
module never performs a full collection upload.
"""
from compression import zstd
from contextlib import closing
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import tempfile
from urllib.parse import urlsplit
from urllib.request import Request, build_opener, HTTPRedirectHandler


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class DirectSync:
    def __init__(self, endpoint="https://sync.ankiweb.net/", key=""):
        url = urlsplit(endpoint)
        if url.scheme != "https" and not (url.scheme == "http" and url.hostname in {"localhost", "127.0.0.1"}):
            raise ValueError("HTTPS required outside loopback testing")
        if url.username or url.password or url.query or url.fragment:
            raise ValueError("Invalid sync endpoint")
        self.endpoint = endpoint.rstrip("/")
        self.key = key
        self.session = secrets.token_hex(8)
        self.opener = build_opener(NoRedirect())

    def _request(self, method, payload):
        header = json.dumps({"v": 11, "k": self.key, "s": self.session, "c": "InkBoy-dev"})
        request = Request(f"{self.endpoint}/sync/{method}",
                          data=zstd.compress(json.dumps(payload).encode()),
                          headers={"anki-sync": header}, method="POST")
        return self.opener.open(request, timeout=60)

    def _json(self, method, payload):
        with self._request(method, payload) as response:
            with zstd.ZstdFile(response) as stream:
                data = stream.read(1024 * 1024 + 1)
                if len(data) > 1024 * 1024:
                    raise ValueError("Metadata response too large")
                return json.loads(data)

    def login(self, username, password):
        response = self._json("hostKey", {"u": username, "p": password})
        self.key = response["key"]
        if not self.key:
            raise ValueError("Empty authentication key")

    def meta(self):
        return self._json("meta", {"v": 11, "cv": "anki,26.11 (InkBoy-dev),linux"})

    def download(self, destination):
        """Download to a NEW destination, validate SQLite, then publish it."""
        path = Path(destination).resolve()
        if path.exists():
            raise FileExistsError(path)
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as file:
            temporary = Path(file.name)
            try:
                with self._request("download", {}) as response, zstd.ZstdFile(response) as stream:
                    shutil.copyfileobj(stream, file, length=32768)
                file.flush()
                os.fsync(file.fileno())
                with closing(sqlite3.connect(temporary.as_uri() + "?mode=ro", uri=True)) as db:
                    db.create_collation("unicase", lambda a, b: (a.casefold() > b.casefold()) - (a.casefold() < b.casefold()))
                    if db.execute("pragma quick_check").fetchone() != ("ok",):
                        raise ValueError("Invalid downloaded database")
                    db.execute("select id, nid, did, due from cards limit 1").fetchall()
                    db.execute("select id, flds from notes limit 1").fetchall()
                os.link(temporary, path)  # avoid overwriting an existing collection
            finally:
                temporary.unlink(missing_ok=True)
        return path

    def sync_reviews(self, database, deck_updates=()):
        """Upload only review changes to an unchanged remote snapshot.

        The database must have been opened as an Anki client after download.
        Reject stale snapshots, unsupported edits, and remote chunks instead of
        attempting an unsafe merge. A later implementation can rebase reviews.
        """
        with closing(sqlite3.connect(database)) as db:
            db.create_collation("unicase", lambda a, b: (a.casefold() > b.casefold()) - (a.casefold() < b.casefold()))
            db.execute("begin immediate")
            mod, schema, usn, last_sync = db.execute(
                "select mod, scm, usn, ls from col").fetchone()
            remote = self.meta()
            if not remote["cont"] or remote["scm"] != schema or remote["mod"] != last_sync:
                raise RuntimeError("Remote collection changed; rebase required")
            for table in ("notes", "graves", "deck_config", "tags", "notetypes"):
                if db.execute(f"select 1 from {table} where usn=-1 limit 1").fetchone():
                    raise RuntimeError(f"Unsupported local change in {table}")
            pending_decks = {row[0] for row in db.execute("select id from decks where usn=-1")}
            if pending_decks != {deck["id"] for deck in deck_updates}:
                raise RuntimeError("Missing pending deck updates")
            cards = db.execute("select * from cards where usn=-1").fetchall()
            logs = db.execute("select * from revlog where usn=-1").fetchall()
            if not cards and not logs:
                return 0
            server_usn = remote["usn"]
            self.session = secrets.token_hex(8)
            try:
                graves = self._json("start", {"minUsn": usn, "lnewer": False})
                if any(graves.values()):
                    raise RuntimeError("Remote deletions; rebase required")
                changes = self._json("applyChanges", {"changes": {"models": [], "decks": [[dict(deck, usn=server_usn) for deck in deck_updates], []], "tags": []}})
                if changes["models"] or any(changes["decks"]) or changes["tags"]:
                    raise RuntimeError("Remote metadata changes; rebase required")
                while True:
                    chunk = self._json("chunk", {})
                    if any(chunk.get(k) for k in ("cards", "notes", "revlog")):
                        raise RuntimeError("Remote rows changed; rebase required")
                    if chunk["done"]:
                        break
                # Both SQLite table layouts match the corresponding Anki wire
                # tuples. Convert USN only; preserve all other review values.
                rows = [("cards", list(row)) for row in cards] + [("revlog", list(row)) for row in logs]
                for start in range(0, len(rows), 250):
                    batch = {"cards": [], "revlog": [], "done": start + 250 >= len(rows)}
                    for table, row in rows[start:start + 250]:
                        row[5 if table == "cards" else 2] = server_usn
                        batch[table].append(row)
                    self._json("applyChunk", {"chunk": batch})
                counts = [db.execute(f"select count(*) from {table}").fetchone()[0]
                          for table in ("cards", "notes", "revlog", "graves", "notetypes", "decks", "deck_config")]
                sanity = self._json("sanityCheck2", {"client": [[0, 0, 0], *counts]})
                if sanity["status"] != "ok":
                    raise RuntimeError("Server rejected collection sanity check")
                stamp = self._json("finish", {})
                for table in ("cards", "revlog", "decks"):
                    db.execute(f"update {table} set usn=? where usn=-1", (server_usn,))
                db.execute("update col set usn=?, ls=?, mod=?", (server_usn + 1, stamp, stamp))
                db.commit()
                return len(logs)
            except Exception:
                try:
                    self._json("abort", {})
                except Exception:
                    pass
                db.rollback()
                raise
