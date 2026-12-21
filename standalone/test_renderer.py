import ctypes as C
import os
import unittest


class RendererTest(unittest.TestCase):
    def test_card_layouts_and_long_examples(self):
        lib = C.CDLL(os.environ["INKBOY_RENDER_LIB"])
        lib.inkboy_render_card.argtypes = [C.c_char_p, C.c_char_p, C.c_char_p, C.c_bool, C.c_uint, C.POINTER(C.c_uint), C.c_void_p]
        lib.inkboy_render_card.restype = C.c_bool
        font_path = os.fsencode(os.environ["INKBOY_FONT_DIR"])
        samples = [
            ("Unit Conversions", ["temperature", "22 7/9 °C", '<span data-uc="Exact">73 °F</span>', "°C", "°F", "fraction → decimal"]),
            ("Unit Conversions", ["mass", "1 lb", '<span data-uc="Rounded" data-label="Exact" data-ref="453.59237 g">454 g</span>', "lb", "g", "decimal → decimal"]),
            ("Unit Conversions", ["US volume", "15 L", '<span data-uc="Rounded" data-label="More digits" data-ref="3 gal 3 qt 1 pt 11.210341 fl oz">3 gal 3 qt 1 pt 11.21 fl oz</span>', "L", "gal + qt + pt + fl oz", "decimal → mixed"]),
            ("Unit Conversions", ["cooking", "15 ml", "1.01 tbsp", "ml", "tbsp", "decimal → decimal"]),
            ("Unit Conversions", ["volume", "1 qt(us) 8.58 fl oz(us)", "1200 ml", "qt + fl oz", "ml", "mixed → decimal"]),
            ("Mandarin Bridge", ["什么", "什麼", "shén me", "what?", "", "我们是什么？", "", "wǒmen shì shénme ？", "What are we?"] + [""] * 9 + ["what; what kind of"]),
            ("Mandarin Bridge", ["的", "的", "de", "possessive particle", "", "我们是什么？" * 8, "", "wǒmen shì shénme " * 8, "What are we? " * 8] + [""] * 9 + ["possessive or noun-modifying particle; turns a phrase into a noun"]),
        ]
        for deck, fields in samples:
            for answer in (False, True):
                page = 0
                while True:
                    frame = C.create_string_buffer(5000)
                    pages = C.c_uint()
                    self.assertTrue(lib.inkboy_render_card(font_path, deck.encode(), "\x1f".join(fields).encode(), answer, page, C.byref(pages), frame))
                    self.assertNotEqual(frame.raw[:4400], b"\xff" * 4400)
                    self.assertEqual(frame.raw[4400:], b"\xff" * 600)
                    if answer and 'data-ref=' in fields[2]:
                        # Primary answer, separator and reference are three distinct regions.
                        self.assertNotEqual(frame.raw[55*25:107*25], b'\xff' * (52*25))
                        self.assertNotEqual(frame.raw[111*25:112*25], b'\xff' * 25)
                        self.assertNotEqual(frame.raw[132*25:174*25], b'\xff' * (42*25))
                    page += 1
                    if page >= pages.value: break

    def test_mandarin_audio_field(self):
        from prepare_audio import cache_name
        lib = C.CDLL(os.environ["INKBOY_RENDER_LIB"])
        render = lib.inkboy_render_card_with_audio
        render.argtypes = [C.c_char_p, C.c_char_p, C.c_char_p, C.c_bool, C.c_uint,
                           C.POINTER(C.c_uint), C.POINTER(C.c_uint), C.c_void_p]
        render.restype = C.c_bool
        name = lib.inkboy_media_name
        name.argtypes = [C.c_char_p, C.c_uint, C.c_char_p, C.c_size_t]
        name.restype = C.c_bool
        fields = "\x1f".join(["什么", "什麼", "shén me", "what?",
                               "[sound:word.mp3]", "我们是什么？", "[sound:sentence.mp3]",
                               "wǒmen shì shénme", "What are we?"] + [""] * 9 + ["what"]).encode()
        font = os.fsencode(os.environ["INKBOY_FONT_DIR"])
        frame, pages, ordinal = C.create_string_buffer(5000), C.c_uint(), C.c_uint()
        self.assertTrue(render(font, b"Mandarin Bridge", fields, False, 0, C.byref(pages), C.byref(ordinal), frame))
        self.assertEqual(ordinal.value, 0xffffffff)
        self.assertTrue(render(font, b"Mandarin Bridge", fields, True, 0, C.byref(pages), C.byref(ordinal), frame))
        self.assertEqual(ordinal.value, 4)
        self.assertTrue(render(font, b"Mandarin Bridge", fields, True, 1, C.byref(pages), C.byref(ordinal), frame))
        self.assertEqual(ordinal.value, 6)
        for idx, filename in ((4, "word.mp3"), (6, "sentence.mp3")):
            output = C.create_string_buffer(21)
            self.assertTrue(name(fields, idx, output, len(output)))
            self.assertEqual(output.value.decode(), cache_name(filename))
        no_media = "\x1f".join(["什么", "什麼", "shén me", "what?", "", "我们是什么？", ""]).encode()
        for idx, text in ((4, "什么"), (6, "我们是什么？")):
            output = C.create_string_buffer(21)
            self.assertTrue(name(no_media, idx, output, len(output)))
            self.assertEqual(output.value.decode(), cache_name("tts:" + text))
        self.assertFalse(name(fields, 3, C.create_string_buffer(21), 21))
        self.assertFalse(name(b"[sound:bad\x1f.wav]", 0, C.create_string_buffer(21), 21))


if __name__ == "__main__": unittest.main()
