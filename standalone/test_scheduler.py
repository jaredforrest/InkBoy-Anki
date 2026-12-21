"""Compare learning-step state transitions and memory against official Anki."""
import ctypes as C
import os
import tempfile
import time
import unittest
from anki.collection import Collection
from anki.scheduler.v3 import CardAnswer
from test_fsrs import Memory


class Config(C.Structure):
    _fields_ = [("weights", C.c_float * 21), ("desired_retention", C.c_float),
                ("maximum_interval", C.c_uint32), ("learning_steps", C.c_uint32 * 32),
                ("relearning_steps", C.c_uint32 * 32), ("learning_count", C.c_uint),
                ("relearning_count", C.c_uint), ("leech_threshold", C.c_uint32), ("allow_short_term", C.c_bool), ("fsrs_enabled", C.c_bool)] + [(name, C.c_float) for name in ("initial_ease", "hard_multiplier", "easy_multiplier", "lapse_multiplier", "interval_multiplier")] + [(name, C.c_uint32) for name in ("graduating_good", "graduating_easy", "minimum_lapse_interval")] + [("leech_suspend", C.c_bool)]


class Card(C.Structure):
    _fields_ = [("type", C.c_int), ("queue", C.c_int), ("due", C.c_int64)] + [
        (name, C.c_uint32) for name in ("interval", "ease", "reps", "lapses", "remaining")
    ] + [("has_memory", C.c_bool), ("memory", Memory)]


class Time(C.Structure):
    _fields_ = [("now", C.c_int64), ("today", C.c_uint32), ("seconds_until_rollover", C.c_uint32), ("elapsed_days", C.c_uint32)]


class Result(C.Structure):
    _fields_ = [("card", Card), ("interval", C.c_int32), ("last_interval", C.c_int32),
                ("review_kind", C.c_uint), ("factor", C.c_uint), ("delay_seconds", C.c_uint32), ("leech", C.c_bool)]


class ScheduleTest(unittest.TestCase):
    def test_learning_transitions(self):
        self.compare_learning(True)
        self.compare_learning(False)

    def compare_learning(self, fsrs):
        lib = C.CDLL(os.environ["INKBOY_FSRS_LIB"])
        lib.anki_schedule_defaults.argtypes = [C.POINTER(Config)]
        lib.anki_schedule_review.argtypes = [C.POINTER(Config), C.POINTER(Card), C.POINTER(Time), C.c_uint, C.POINTER(Result)]
        lib.anki_schedule_review.restype = C.c_bool
        config = Config()
        lib.anki_schedule_defaults(C.byref(config))
        config.fsrs_enabled = fsrs
        with tempfile.TemporaryDirectory() as directory:
            col = Collection(directory + "/test.anki2")
            try:
                col.set_config("fsrs", fsrs)
                note = col.new_note(col.models.by_name("Basic"))
                note["Front"], note["Back"] = "q", "a"
                col.add_note(note, 1)
                card = note.cards()[0]
                for previous in (None, "same-day"):
                    states = col._backend.get_scheduling_states(card.id)
                    memory = card.memory_state
                    current = Card(card.type, card.queue, card.due, card.ivl, card.factor,
                                   card.reps, card.lapses, card.left, memory is not None,
                                   Memory(memory.stability, memory.difficulty) if memory else Memory())
                    now = Time(int(time.time()), col.sched.today, 43200, 0)
                    for rating, name in enumerate(("again", "hard", "good", "easy"), 1):
                        oracle = getattr(states, name).normal
                        kind = oracle.WhichOneof("kind")
                        actual = Result()
                        self.assertTrue(lib.anki_schedule_review(C.byref(config), C.byref(current), C.byref(now), rating, C.byref(actual)))
                        if kind == "learning":
                            self.assertEqual(actual.card.type, 1)
                            self.assertEqual(actual.delay_seconds, oracle.learning.scheduled_secs)
                            self.assertEqual(actual.card.remaining, oracle.learning.remaining_steps)
                        else:
                            self.assertEqual(actual.card.type, 2)
                            self.assertLessEqual(abs(actual.card.interval - oracle.review.scheduled_days), 2)
                    if previous is None:
                        card.start_timer()
                        col.sched.answer_card(col.sched.build_answer(card=card, states=states, rating=CardAnswer.GOOD))
                        card = col.get_card(card.id)
            finally:
                col.close()


if __name__ == "__main__":
    unittest.main()
