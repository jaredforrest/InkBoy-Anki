import ctypes as C
import os
from pathlib import Path
import tempfile
import unittest

VISIT = C.CFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p, C.c_size_t)


class JournalTest(unittest.TestCase):
    def test_torn_tail_and_corruption(self):
        lib = C.CDLL(os.environ["INKBOY_JOURNAL_LIB"])
        lib.anki_journal_append.argtypes = [C.c_char_p, C.c_char_p, C.c_size_t]
        lib.anki_journal_scan.argtypes = [C.c_char_p, VISIT, C.c_void_p, C.POINTER(C.c_uint64)]
        lib.anki_journal_recover_tail.argtypes = [C.c_char_p]
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "reviews.log"
            encoded = os.fsencode(path)
            first, second = b'{"review":1}', b'{"review":2}'
            for record in (first, second):
                self.assertEqual(lib.anki_journal_append(encoded, record, len(record)), 0)
            complete = path.read_bytes()
            # Simulate interruption at every byte of the second record.
            first_size = 12 + len(first)
            for cut in range(first_size + 1, len(complete)):
                path.write_bytes(complete[:cut])
                self.assertEqual(lib.anki_journal_recover_tail(encoded), 0)
                self.assertEqual(path.read_bytes(), complete[:first_size])
            path.write_bytes(complete)
            received = []
            @VISIT
            def visit(_, data, length):
                received.append(C.string_at(data, length))
                return True
            valid = C.c_uint64()
            self.assertEqual(lib.anki_journal_scan(encoded, visit, None, C.byref(valid)), 0)
            self.assertEqual(received, [first, second])
            self.assertEqual(valid.value, len(complete))
            corrupt = bytearray(complete)
            corrupt[-1] ^= 1
            path.write_bytes(corrupt)
            self.assertEqual(lib.anki_journal_recover_tail(encoded), 2)
            self.assertEqual(path.read_bytes(), corrupt)
            self.assertEqual(lib.anki_journal_append(encoded, first, len(first)), 2)


if __name__ == "__main__":
    unittest.main()
