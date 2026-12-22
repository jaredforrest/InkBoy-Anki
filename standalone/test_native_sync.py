"""End-to-end native C review, journal and two-way protocol against test server."""
import ctypes as C
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from urllib.request import Request
from anki.collection import Collection
from anki.sync_pb2 import SyncAuth
from anki.scheduler.v3 import CardAnswer
from direct_sync import DirectSync
from native_wire import OPEN, READ, CLOSE, Transport
from native_collection import Card, DeckConfig
from test_scheduler import Config, Time


class StudySession(C.Structure):
    _fields_ = [("db", C.c_void_p), ("pending", C.c_void_p), ("time", Time), ("offset_minutes_west", C.c_int)]


class Client(C.Structure):
    _fields_ = [("transport", Transport), ("key", C.c_char_p), ("session", C.c_char_p)]


class HttpAdapter:
    def __init__(self, client):
        self.response = None
        self.debug_bytes = bytearray()
        self.drop_finish = False
        self.drop_current = False
        @OPEN
        def connect(_, method, header, data, length):
            try:
                if os.environ.get("INKBOY_SYNC_DEBUG"):
                    from compression import zstd
                    print("request", method.decode(), zstd.decompress(C.string_at(data, length))[:1000])
                self.debug_bytes.clear()
                self.drop_current = self.drop_finish and method == b"finish"
                if self.drop_current: self.drop_finish = False
                self.response = client.opener.open(Request(client.endpoint + "/sync/" + method.decode(),
                    data=C.string_at(data, length), headers={"anki-sync": header.decode()}, method="POST"), timeout=30)
                return self.response.status
            except Exception as exc:
                if os.environ.get("INKBOY_SYNC_DEBUG"):
                    print("HTTP error", repr(exc), getattr(exc, "read", lambda: b"")()[:1000])
                return -1
        @READ
        def read(_, buffer, capacity):
            try:
                data = self.response.read(min(capacity, 251))
                self.debug_bytes.extend(data)
                if self.drop_current:
                    self.response.read()
                    return -1
                C.memmove(buffer, data, len(data))
                return len(data)
            except Exception:
                return -1
        @CLOSE
        def close(_):
            if self.response is not None:
                if os.environ.get("INKBOY_SYNC_DEBUG"):
                    from compression import zstd
                    try: print("response", self.response.status, zstd.decompress(self.debug_bytes)[:400])
                    except Exception as exc: print("response decode failed", repr(exc))
                self.response.close()
                self.response = None
        self.client = Client(Transport(None, connect, read, close), client.key.encode(), b"device-test-1")


class NativeTest(unittest.TestCase):
    def test_end_to_end(self):
        lib = C.CDLL(os.environ["INKBOY_NATIVE_LIB"])
        lib.anki_sync_download.argtypes = [C.POINTER(Client), C.c_char_p]
        lib.anki_sync_download.restype = C.c_bool
        lib.anki_sync_push.argtypes = [C.POINTER(Client), C.c_char_p, C.c_char_p, C.POINTER(C.c_uint)]
        lib.anki_sync_push.restype = C.c_bool
        lib.anki_sync_refresh.argtypes = [C.POINTER(Client), C.c_char_p, C.c_char_p, C.c_char_p, C.c_char_p, C.POINTER(C.c_uint)]
        lib.anki_sync_refresh.restype = C.c_bool
        lib.anki_sync_confirm.argtypes = [C.c_char_p, C.c_char_p]
        lib.anki_sync_confirm.restype = C.c_bool
        lib.anki_collection_open.argtypes = [C.c_char_p, C.POINTER(C.c_void_p)]
        lib.anki_collection_card.argtypes = [C.c_void_p, C.c_int64, C.POINTER(Card)]
        lib.anki_deck_config_read.argtypes = [C.c_void_p, C.c_int64, C.POINTER(DeckConfig)]
        lib.anki_card_clear.argtypes = [C.POINTER(Card)]
        lib.sqlite3_close.argtypes = [C.c_void_p]
        lib.anki_review_record.argtypes = [C.POINTER(Card), C.POINTER(Config), C.POINTER(Time), C.c_int64, C.c_uint, C.c_uint32]
        lib.anki_review_record.restype = C.c_void_p
        lib.cJSON_PrintUnformatted.argtypes = [C.c_void_p]
        lib.cJSON_PrintUnformatted.restype = C.c_void_p
        lib.cJSON_Delete.argtypes = [C.c_void_p]
        lib.cJSON_free.argtypes = [C.c_void_p]
        lib.anki_journal_append.argtypes = [C.c_char_p, C.c_char_p, C.c_size_t]
        lib.anki_study_open.argtypes = [C.POINTER(StudySession), C.c_char_p, C.c_char_p, C.c_int64, C.c_int]
        lib.anki_study_next.argtypes = [C.POINTER(StudySession), C.c_char_p, C.POINTER(Card), C.POINTER(DeckConfig)]
        lib.anki_study_grade.argtypes = [C.POINTER(StudySession), C.c_char_p, C.POINTER(Card), C.POINTER(DeckConfig), C.c_int64, C.c_uint, C.c_uint32]
        lib.anki_study_grade.restype = C.c_bool
        lib.anki_study_close.argtypes = [C.POINTER(StudySession)]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0)); port = sock.getsockname()[1]
            endpoint = f"http://127.0.0.1:{port}/"
            env = dict(os.environ, SYNC_HOST="127.0.0.1", SYNC_PORT=str(port),
                       SYNC_BASE=str(root / "server"), SYNC_USER1="test:disposable-test-password")
            server = subprocess.Popen([sys.executable, "-m", "anki.syncserver"], env=env,
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            try:
                for _ in range(100):
                    try:
                        with socket.create_connection(("127.0.0.1", port), timeout=.1): break
                    except OSError: time.sleep(.1)
                else: self.fail("server did not start")
                auth_client = DirectSync(endpoint)
                auth_client.login("test", "disposable-test-password")
                auth = SyncAuth(hkey=auth_client.key, endpoint=endpoint)
                source = Collection(str(root / "source.anki2"))
                try:
                    source.set_config("fsrs", True)
                    deck_id = source.decks.id("Unit Conversions")
                    note = source.new_note(source.models.by_name("Basic"))
                    note["Front"], note["Back"] = "15 ml", "1.01 tbsp"
                    source.add_note(note, deck_id)
                    card_id = note.cards()[0].id
                    second_note = source.new_note(source.models.by_name("Basic"))
                    second_note["Front"], second_note["Back"] = "43 °F", "6.11 °C"
                    source.add_note(second_note, deck_id)
                    other_card = second_note.cards()[0].id
                    generic_deck = source.decks.id("General Knowledge")
                    generic_model = source.models.copy(source.models.by_name("Basic"))
                    generic_model["tmpls"][0]["qfmt"] += "\n<!-- inkboy:v2:front=text(@{Front});back=text(@{Back}) -->"
                    source.models.save(generic_model)
                    generic_note = source.new_note(generic_model)
                    generic_note["Front"], generic_note["Back"] = "What is one quarter?", "1/4"
                    source.add_note(generic_note, generic_deck)
                    generic_card = generic_note.cards()[0].id
                    inferred_deck = source.decks.id("Automatic Basic")
                    inferred_note = source.new_note(source.models.by_name("Basic"))
                    inferred_note["Front"], inferred_note["Back"] = "Capital of France?", "Paris"
                    source.add_note(inferred_note, inferred_deck)
                    inferred_card = inferred_note.cards()[0].id
                    reversed_deck = source.decks.id("Reversible Basic")
                    reversed_note = source.new_note(source.models.by_name("Basic (and reversed card)"))
                    reversed_note["Front"], reversed_note["Back"] = "one", "uno"
                    source.add_note(reversed_note, reversed_deck)
                    reverse_card = next(item.id for item in reversed_note.cards() if item.ord == 1)
                    today = source.sched.today
                    source.full_upload_or_download(auth=auth, server_usn=None, upload=True)
                finally: source.close()
                adapter = HttpAdapter(auth_client)
                device = C.byref(adapter.client)
                snapshot = root / "snapshot.anki2"
                journal = root / "review.log"
                self.assertTrue(lib.anki_sync_download(device, os.fsencode(snapshot)))
                session = StudySession()
                self.assertEqual(lib.anki_study_open(C.byref(session), os.fsencode(snapshot), os.fsencode(journal), int(time.time()), 0), 0)
                card = Card(); config = DeckConfig()
                try:
                    self.assertEqual(lib.anki_study_next(C.byref(session), b"General Knowledge", C.byref(card), C.byref(config)), 0)
                    self.assertEqual(card.id, generic_card)
                    self.assertEqual(card.layout, b"inkboy:v2:front=text(0);back=text(1)")
                    lib.anki_card_clear(C.byref(card))
                    self.assertEqual(lib.anki_study_next(C.byref(session), b"Automatic Basic", C.byref(card), C.byref(config)), 0)
                    self.assertEqual(card.id, inferred_card)
                    self.assertEqual(card.layout, b"inkboy:v1:front=0;back=1")
                    lib.anki_card_clear(C.byref(card))
                    self.assertEqual(lib.anki_collection_card(session.db, reverse_card, C.byref(card)), 0)
                    self.assertEqual(card.ordinal, 1)
                    self.assertEqual(card.layout, b"inkboy:v1:front=1;back=0")
                    lib.anki_card_clear(C.byref(card))
                    self.assertEqual(lib.anki_study_next(C.byref(session), b"Unit Conversions", C.byref(card), C.byref(config)), 0)
                    self.assertEqual(card.id, card_id)
                    stamp = int(time.time() * 1000)
                    self.assertTrue(lib.anki_study_grade(C.byref(session), os.fsencode(journal), C.byref(card), C.byref(config), stamp, 3, 2000))
                finally:
                    lib.anki_card_clear(C.byref(card)); lib.anki_study_close(C.byref(session))
                # Restart offline: pending record must still be applied to the queue.
                self.assertEqual(lib.anki_study_open(C.byref(session), os.fsencode(snapshot), os.fsencode(journal), int(time.time()), 0), 0)
                try:
                    self.assertEqual(lib.anki_study_next(C.byref(session), b"Unit Conversions", C.byref(card), C.byref(config)), 0)
                    self.assertEqual(card.id, other_card)
                finally:
                    lib.anki_card_clear(C.byref(card)); lib.anki_study_close(C.byref(session))
                self.assertFalse(lib.anki_sync_confirm(os.fsencode(snapshot), os.fsencode(journal)))
                uploaded = C.c_uint()
                if os.environ.get("INKBOY_SYNC_DEBUG"):
                    import sqlite3
                    with sqlite3.connect(snapshot) as db:
                        print("snapshot metadata", db.execute("select mod,scm,usn from col").fetchone())
                    print("server metadata", auth_client.meta())
                    print("journal payload bytes", journal.stat().st_size)
                # Phone reviews another card and edits the offline card's note.
                phone = Collection(str(root / "source.anki2"))
                try:
                    edited = phone.get_note(note.id)
                    edited["Back"] = "1.01 tablespoons"
                    phone.update_note(edited)
                    other = phone.get_card(other_card)
                    states = phone._backend.get_scheduling_states(other.id)
                    other.start_timer()
                    phone.sched.answer_card(phone.sched.build_answer(card=other, states=states, rating=CardAnswer.GOOD))
                    phone.sync_collection(auth, sync_media=False)
                finally: phone.close()
                self.assertFalse(lib.anki_sync_push(device, os.fsencode(snapshot), os.fsencode(journal), C.byref(uploaded)))
                # Drop the finish response after the server commits. The journal must remain.
                adapter.drop_finish = True
                temporary = root / "staging.anki2"
                backup = root / "backup.anki2"
                self.assertFalse(lib.anki_sync_refresh(device, os.fsencode(snapshot), os.fsencode(journal), os.fsencode(temporary), os.fsencode(backup), C.byref(uploaded)))
                self.assertTrue(journal.exists())
                # Retry confirms the already committed review and publishes the fresh snapshot.
                self.assertTrue(lib.anki_sync_refresh(device, os.fsencode(snapshot), os.fsencode(journal), os.fsencode(temporary), os.fsencode(backup), C.byref(uploaded)))
                self.assertEqual(uploaded.value, 0)
                self.assertFalse(journal.exists())
                phone = Collection(str(snapshot))
                try:
                    self.assertEqual(phone.db.scalar("select count(*) from revlog"), 2)
                    actual = phone.get_card(card_id)
                    self.assertEqual(actual.reps, 1)
                    self.assertEqual(actual.queue, 1)
                    self.assertEqual(actual.left, 1)
                    self.assertAlmostEqual(actual.memory_state.stability, 2.3065, places=4)
                    self.assertEqual(phone.decks.get(deck_id)["newToday"][1], 2)
                    self.assertEqual(phone.get_note(note.id)["Back"], "1.01 tablespoons")
                    self.assertEqual(phone.get_card(other_card).reps, 1)
                    # Seed a mature Mandarin card with a one-lapse leech policy.
                    phone.db.execute("update col set ls=mod")
                    mandarin_id = phone.decks.id("Mandarin Bridge")
                    preset = phone.decks.get_config(1)
                    preset["lapse"]["leechFails"] = 1
                    preset["lapse"]["leechAction"] = 0
                    phone.decks.update_config(preset)
                    leech_note = phone.new_note(phone.models.by_name("Basic"))
                    leech_note["Front"], leech_note["Back"] = "什么", "what?"
                    phone.add_note(leech_note, mandarin_id)
                    leech_card = leech_note.cards()[0]
                    states = phone._backend.get_scheduling_states(leech_card.id)
                    leech_card.start_timer()
                    phone.sched.answer_card(phone.sched.build_answer(card=leech_card, states=states, rating=CardAnswer.EASY))
                    leech_card = phone.get_card(leech_card.id)
                    leech_card.due = phone.sched.today
                    phone.update_card(leech_card)
                    phone.sync_collection(auth, sync_media=False)
                finally: phone.close()
                self.assertTrue(lib.anki_sync_refresh(device, os.fsencode(snapshot), os.fsencode(journal), os.fsencode(temporary), os.fsencode(backup), C.byref(uploaded)))
                self.assertEqual(lib.anki_study_open(C.byref(session), os.fsencode(snapshot), os.fsencode(journal), int(time.time()), 0), 0)
                try:
                    self.assertEqual(lib.anki_study_next(C.byref(session), b"Mandarin Bridge", C.byref(card), C.byref(config)), 0)
                    self.assertEqual(card.id, leech_card.id)
                    self.assertTrue(lib.anki_study_grade(C.byref(session), os.fsencode(journal), C.byref(card), C.byref(config), int(time.time() * 1000) + 1, 1, 2000))
                finally:
                    lib.anki_card_clear(C.byref(card)); lib.anki_study_close(C.byref(session))
                self.assertTrue(lib.anki_sync_refresh(device, os.fsencode(snapshot), os.fsencode(journal), os.fsencode(temporary), os.fsencode(backup), C.byref(uploaded)))
                self.assertEqual(uploaded.value, 1)
                phone = Collection(str(snapshot))
                try:
                    self.assertEqual(phone.get_card(leech_card.id).queue, -1)
                    self.assertIn("leech", phone.get_note(leech_note.id).tags)
                finally: phone.close()
            finally:
                server.terminate(); server.wait(timeout=10)


if __name__ == "__main__": unittest.main()
