"""Integration test against Anki's real self-hosted server, with disposable data."""
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from urllib.error import HTTPError

from anki.collection import Collection
from anki.sync_pb2 import SyncAuth
from anki.scheduler.v3 import CardAnswer
from direct_sync import DirectSync
from native_wire import request as native_request
from native_collection import read_card, read_deck_config
import json


class DirectSyncIntegration(unittest.TestCase):
    def test_initial_download(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                port = sock.getsockname()[1]
            endpoint = f"http://127.0.0.1:{port}/"
            env = dict(os.environ, SYNC_HOST="127.0.0.1", SYNC_PORT=str(port),
                       SYNC_BASE=str(root / "server"), SYNC_USER1="test:disposable-test-password")
            server = subprocess.Popen([sys.executable, "-m", "anki.syncserver"],
                                      env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            try:
                for _ in range(100):
                    try:
                        with socket.create_connection(("127.0.0.1", port), timeout=0.1):
                            break
                    except OSError:
                        time.sleep(0.1)
                else:
                    self.fail("Anki sync server did not start")
                client = DirectSync(endpoint)
                with self.assertRaises(HTTPError) as error:
                    client.login("test", "wrong")
                error.exception.close()
                client.login("test", "disposable-test-password")
                collection = Collection(str(root / "source.anki2"))
                try:
                    note = collection.new_note(collection.models.by_name("Basic"))
                    note["Front"] = "15 ml"
                    note["Back"] = "1.01 tbsp"
                    collection.add_note(note, 1)
                    auth = SyncAuth(hkey=client.key, endpoint=endpoint)
                    collection.full_upload_or_download(auth=auth, server_usn=None, upload=True)
                finally:
                    collection.close()
                self.assertFalse(client.meta()["empty"])
                native_library = os.environ.get("INKBOY_WIRE_LIB")
                if native_library:
                    args = {"v": 11, "cv": "anki,26.11 (InkBoy-dev),linux"}
                    ok, data = native_request(native_library, client, "meta", args, 4096)
                    self.assertTrue(ok)
                    self.assertFalse(json.loads(data)["empty"])
                    self.assertFalse(native_request(native_library, client, "meta", args, 1)[0])
                    self.assertFalse(native_request(native_library, client, "meta", args, 4096, truncate=True)[0])
                target = root / "downloaded.anki2"
                client.download(target)
                with self.assertRaises(FileExistsError):
                    client.download(target)
                collection_library = os.environ.get("INKBOY_COLLECTION_LIB")
                if collection_library:
                    import sqlite3
                    with sqlite3.connect(target) as raw:
                        card_id = raw.execute("select id from cards").fetchone()[0]
                    raw.close()
                    card_data = read_card(collection_library, target, card_id)
                    self.assertEqual(card_data["fields"], b"15 ml\x1f1.01 tbsp")
                    self.assertEqual(card_data["deck_name"], b"Default")
                    config = read_deck_config(collection_library, target, card_data["deck_id"])
                    self.assertEqual(config.new_per_day, 20)
                    self.assertEqual(config.reviews_per_day, 200)
                    self.assertEqual(list(config.scheduler.learning_steps)[:config.scheduler.learning_count], [60, 600])
                    self.assertAlmostEqual(config.scheduler.desired_retention, 0.9, places=5)
                downloaded = Collection(str(target))
                try:
                    self.assertEqual(downloaded.card_count(), 1)
                    fetched = downloaded.get_note(note.id)
                    self.assertEqual(fetched["Front"], "15 ml")
                    self.assertEqual(fetched["Back"], "1.01 tbsp")
                    # Baseline oracle: review through the official scheduler and
                    # sync to verify that a downloaded collection remains usable.
                    downloaded.db.execute("update col set ls=mod")
                    queued = downloaded.sched.get_queued_cards(fetch_limit=1).cards[0]
                    card = downloaded.get_card(queued.card.id)
                    card.start_timer()
                    answer = downloaded.sched.build_answer(card=card, states=queued.states,
                                                           rating=CardAnswer.GOOD)
                    downloaded.sched.answer_card(answer)
                    deck_updates = [downloaded.decks.get(did) for did in downloaded.db.list("select id from decks where usn=-1")]
                    # Close before the independent wire implementation opens SQLite.
                    self.assertEqual(downloaded.db.scalar("select count(*) from revlog"), 1)
                finally:
                    downloaded.close()
                self.assertEqual(client.sync_reviews(target, deck_updates), 1)
                second = root / "second.anki2"
                client.download(second)
                verified = Collection(str(second))
                try:
                    self.assertEqual(verified.db.scalar("select count(*) from revlog"), 1)
                    self.assertEqual(verified.db.scalar("select reps from cards"), 1)
                finally:
                    verified.close()
                if native_library:
                    ok, data = native_request(native_library, client, "download", {}, 32 * 1024 * 1024)
                    self.assertTrue(ok)
                    native_db = root / "native.anki2"
                    native_db.write_bytes(data)
                    verified = Collection(str(native_db))
                    try:
                        self.assertEqual(verified.db.scalar("select count(*) from revlog"), 1)
                    finally:
                        verified.close()
            finally:
                server.terminate()
                server.wait(timeout=10)


if __name__ == "__main__":
    unittest.main()
