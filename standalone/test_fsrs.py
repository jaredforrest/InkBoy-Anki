"""Compare the ESP32 C FSRS model with Anki's official scheduling states."""
import ctypes as C
import os
import tempfile
import unittest
from anki.collection import Collection
from anki.scheduler.v3 import CardAnswer


class Memory(C.Structure):
    _fields_ = [("stability", C.c_float), ("difficulty", C.c_float)]


class FsrsOracleTest(unittest.TestCase):
    def test_anki_states(self):
        library = C.CDLL(os.environ["INKBOY_FSRS_LIB"])
        weights = (C.c_float * 21).in_dll(library, "fsrs6_default_weights")
        library.fsrs6_next.argtypes = [C.POINTER(C.c_float), C.POINTER(Memory), C.c_uint, C.c_uint, C.POINTER(Memory)]
        library.fsrs6_next.restype = C.c_bool
        with tempfile.TemporaryDirectory() as directory:
            col = Collection(directory + "/test.anki2")
            try:
                col.set_config("fsrs", True)
                note = col.new_note(col.models.by_name("Basic"))
                note["Front"], note["Back"] = "q", "a"
                col.add_note(note, 1)
                card = note.cards()[0]
                for previous in (None, "same-day"):
                    states = col._backend.get_scheduling_states(card.id)
                    prior = None if previous is None else Memory(card.memory_state.stability, card.memory_state.difficulty)
                    for rating, name in enumerate(("again", "hard", "good", "easy"), 1):
                        normal = getattr(states, name).normal
                        oracle = getattr(normal, normal.WhichOneof("kind")).memory_state
                        actual = Memory()
                        self.assertTrue(library.fsrs6_next(weights, C.byref(prior) if prior else None,
                                                           0, rating, C.byref(actual)))
                        self.assertAlmostEqual(actual.stability, oracle.stability, places=4)
                        self.assertAlmostEqual(actual.difficulty, oracle.difficulty, places=4)
                    if previous is None:
                        card.start_timer()
                        answer = col.sched.build_answer(card=card, states=states, rating=CardAnswer.GOOD)
                        col.sched.answer_card(answer)
                        card = col.get_card(card.id)
            finally:
                col.close()


if __name__ == "__main__":
    unittest.main()
