"""Inspect an Anki snapshot using the device's SQLite reader."""
import ctypes as C


class Card(C.Structure):
    _fields_ = [(name, C.c_int64) for name in ("id", "note_id", "deck_id")] + [
        (name, C.c_int) for name in ("ordinal", "type", "queue", "due", "interval", "factor", "reps", "lapses", "remaining")
    ] + [(name, C.c_char_p) for name in ("data", "fields", "deck_name")] + [("modified", C.c_int64), ("original_deck_id", C.c_int64), ("usn", C.c_int), ("original_due", C.c_int), ("flags", C.c_int), ("layout", C.c_char * 1024)]


def read_card(library, path, card_id):
    native = C.CDLL(str(library))
    native.anki_collection_open.argtypes = [C.c_char_p, C.POINTER(C.c_void_p)]
    native.anki_collection_card.argtypes = [C.c_void_p, C.c_int64, C.POINTER(Card)]
    native.anki_card_clear.argtypes = [C.POINTER(Card)]
    native.sqlite3_close.argtypes = [C.c_void_p]
    db = C.c_void_p()
    code = native.anki_collection_open(str(path).encode(), C.byref(db))
    if code != 0:
        raise ValueError(f"Snapshot open failed: {code}")
    card = Card()
    try:
        code = native.anki_collection_card(db, card_id, C.byref(card))
        if code != 0:
            raise ValueError(f"Card read failed: {code}")
        return {name: getattr(card, name) for name, _ in card._fields_}
    finally:
        native.anki_card_clear(C.byref(card))
        native.sqlite3_close(db)


from test_scheduler import Config


class DeckConfig(C.Structure):
    _fields_ = [("scheduler", Config), ("new_per_day", C.c_uint32), ("reviews_per_day", C.c_uint32),
                ("bury_new", C.c_bool), ("bury_reviews", C.c_bool), ("bury_learning", C.c_bool),
                ("cap_answer_seconds", C.c_uint32), ("config_id", C.c_int64),
                ("last_day_studied", C.c_uint32), ("new_studied", C.c_uint32),
                ("review_studied", C.c_uint32), ("milliseconds_studied", C.c_uint32)]


def read_deck_config(library, path, deck_id):
    native = C.CDLL(str(library))
    native.anki_collection_open.argtypes = [C.c_char_p, C.POINTER(C.c_void_p)]
    native.anki_deck_config_read.argtypes = [C.c_void_p, C.c_int64, C.POINTER(DeckConfig)]
    native.sqlite3_close.argtypes = [C.c_void_p]
    db = C.c_void_p()
    code = native.anki_collection_open(str(path).encode(), C.byref(db))
    if code != 0:
        raise ValueError(f"Snapshot open failed: {code}")
    try:
        result = DeckConfig()
        code = native.anki_deck_config_read(db, deck_id, C.byref(result))
        if code != 0:
            raise ValueError(f"Deck configuration read failed: {code}")
        return result
    finally:
        native.sqlite3_close(db)
