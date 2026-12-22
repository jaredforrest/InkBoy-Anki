import ctypes as C
import os
import unittest


class RendererTest(unittest.TestCase):
    def test_card_layouts_and_long_examples(self):
        lib = C.CDLL(os.environ["INKBOY_RENDER_LIB"])
        render = lib.inkboy_render_card_from_template
        render.argtypes = [C.c_char_p, C.c_char_p, C.c_char_p, C.c_char_p, C.c_bool, C.c_uint, C.POINTER(C.c_uint), C.POINTER(C.c_uint), C.c_void_p]
        render.restype = C.c_bool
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
                    metadata = (b"inkboy:v2:front=compare(0,1,4,2);back=precision(0,1,2)" if deck == "Unit Conversions" else
                                b"inkboy:v2:front=hero(0,MANDARIN,SAY IT / DEFINE IT);back=detail(0,2,18,3,4,0,MEANING)|context(5,7,8,6,5,EXAMPLE,PRONUNCIATION,TRANSLATION,IN CONTEXT)")
                    self.assertTrue(render(font_path, b"Arbitrary deck", "\x1f".join(fields).encode(), metadata, answer, page, C.byref(pages), None, frame))
                    self.assertNotEqual(frame.raw[:4400], b"\xff" * 4400)
                    self.assertEqual(frame.raw[4400:], b"\xff" * 600)
                    if answer and 'data-ref=' in fields[2]:
                        # Primary answer, separator and reference are three distinct regions.
                        self.assertNotEqual(frame.raw[55*25:107*25], b'\xff' * (52*25))
                        self.assertNotEqual(frame.raw[111*25:112*25], b'\xff' * 25)
                        self.assertNotEqual(frame.raw[132*25:174*25], b'\xff' * (42*25))
                    page += 1
                    if page >= pages.value: break

    def test_stacked_fractions_and_metadata(self):
        lib = C.CDLL(os.environ["INKBOY_RENDER_LIB"])
        render = lib.inkboy_render_card
        render.argtypes = [C.c_char_p, C.c_char_p, C.c_char_p, C.c_bool, C.c_uint, C.POINTER(C.c_uint), C.c_void_p]
        render.restype = C.c_bool
        supported = lib.inkboy_card_supported
        supported.argtypes = [C.c_char_p, C.c_char_p]
        supported.restype = C.c_bool
        font = os.fsencode(os.environ["INKBOY_FONT_DIR"])
        frame, pages = C.create_string_buffer(5000), C.c_uint()
        values = ["temperature", "22 7/9 °C", '<span data-uc="Exact">73 °F</span>', "°C", "°F", "fraction", "inkboy:v1:quantity"]
        fields = "\x1f".join(values).encode()
        self.assertTrue(supported(b"Custom deck", fields))
        self.assertTrue(render(font, b"Custom deck", fields, False, 0, C.byref(pages), frame))
        # The fraction bar is a continuous dark run between the numerator and denominator.
        row = frame.raw[65*25:66*25]
        bits = "".join(f"{b:08b}" for b in row)
        self.assertIn("0" * 10, bits)
        self.assertEqual(frame.raw[4400:], b"\xff" * 600)
        generic = "\x1f".join(["What is a quarter?", "1/4", "One of four equal parts", "inkboy:v1:front=0;back=1,2"]).encode()
        self.assertTrue(supported(b"Any deck", generic))
        self.assertTrue(render(font, b"Any deck", generic, False, 0, C.byref(pages), frame))
        self.assertEqual(pages.value, 1)
        question = frame.raw
        self.assertTrue(render(font, b"Any deck", generic, True, 0, C.byref(pages), frame))
        self.assertEqual(pages.value, 2)
        self.assertNotEqual(frame.raw, question)
        self.assertTrue(render(font, b"Any deck", generic, True, 1, C.byref(pages), frame))
        self.assertFalse(render(font, b"Any deck", generic, True, 2, C.byref(pages), frame))
        grouped = "\x1f".join(["Question", "Answer", "Detail", "inkboy:v1:front=0;back=1+2"]).encode()
        self.assertTrue(render(font, b"Any deck", grouped, True, 0, C.byref(pages), frame))
        self.assertEqual(pages.value, 1)
        self.assertEqual(frame.raw[4400:], b"\xff" * 600)
        for bad in (b"A\x1fB\x1finkboy:v1:front=0;back=2", b"A\x1fB\x1finkboy:v1:front=0;back=999", b"A\x1fB\x1finkboy:v1:front=0;back=1,"):
            self.assertFalse(supported(b"Any deck", bad))

    def test_components_and_generic_audio(self):
        from prepare_audio import cache_name, audio_pairs
        lib = C.CDLL(os.environ["INKBOY_RENDER_LIB"])
        render = lib.inkboy_render_card_with_media
        render.argtypes = [C.c_char_p, C.c_char_p, C.c_char_p, C.c_char_p, C.c_bool, C.c_uint,
                           C.POINTER(C.c_uint), C.POINTER(C.c_uint), C.POINTER(C.c_uint), C.c_void_p]
        render.restype = C.c_bool
        name = lib.inkboy_media_name_with_source
        name.argtypes = [C.c_char_p, C.c_uint, C.c_uint, C.c_char_p, C.c_size_t]
        name.restype = C.c_bool
        fields = b"Prompt\x1fAnswer\x1fDetail\x1f[sound:pronunciation.mp3]"
        metadata = b"inkboy:v2:front=text(0);back=text(1,2)|voice(1,3,1)"
        frame, pages, audio, source = C.create_string_buffer(5000), C.c_uint(), C.c_uint(), C.c_uint()
        font = os.fsencode(os.environ["INKBOY_FONT_DIR"])
        self.assertTrue(render(font, b"New deck", fields, metadata, True, 0, C.byref(pages), C.byref(audio), C.byref(source), frame))
        self.assertEqual(pages.value, 2)
        self.assertTrue(render(font, b"New deck", fields, metadata, True, 1, C.byref(pages), C.byref(audio), C.byref(source), frame))
        self.assertEqual((audio.value,source.value),(3,1))
        out = C.create_string_buffer(21)
        self.assertTrue(name(fields,3,1,out,21))
        self.assertEqual(out.value.decode(),cache_name("pronunciation.mp3"))
        self.assertTrue(name(b"Prompt\x1fAnswer\x1fDetail\x1f",3,1,out,21))
        self.assertEqual(out.value.decode(),cache_name("tts:Answer"))
        self.assertEqual(audio_pairs("inkboy:v2:front=text(@{Prompt});back=voice(@{Answer},@{Clip},@{Answer})", {"Prompt":0,"Answer":1,"Clip":3}), [(3,1)])

    def test_mandarin_audio_field(self):
        from prepare_audio import cache_name
        lib = C.CDLL(os.environ["INKBOY_RENDER_LIB"])
        render = lib.inkboy_render_card_from_template
        render.argtypes = [C.c_char_p, C.c_char_p, C.c_char_p, C.c_char_p, C.c_bool, C.c_uint,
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
        self.assertTrue(render(font, b"Renamed deck", fields, b"inkboy:v1:language", False, 0, C.byref(pages), C.byref(ordinal), frame))
        self.assertEqual(ordinal.value, 0xffffffff)
        self.assertTrue(render(font, b"Renamed deck", fields, b"inkboy:v1:language", True, 0, C.byref(pages), C.byref(ordinal), frame))
        self.assertEqual(ordinal.value, 4)
        self.assertTrue(render(font, b"Renamed deck", fields, b"inkboy:v1:language", True, 1, C.byref(pages), C.byref(ordinal), frame))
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
