use inkboy_core::{
    card_layout::{inkboy_card_supported, inkboy_render_card_with_media},
    media::{inkboy_media_name, inkboy_media_name_with_source},
};
use std::{
    ffi::{CStr, CString, c_char},
    os::unix::ffi::OsStrExt,
};

struct Render {
    font: CString,
    frame: [u8; 5000],
    pages: u32,
    audio: u32,
    source: u32,
}
impl Render {
    fn new() -> Self {
        let path = std::env::var_os("INKBOY_FONT_DIR").expect("set INKBOY_FONT_DIR");
        Self {
            font: CString::new(path.as_bytes()).unwrap(),
            frame: [0; 5000],
            pages: 0,
            audio: 0,
            source: 0,
        }
    }
    fn page(&mut self, fields: &str, metadata: Option<&str>, answer: bool, page: u32) -> bool {
        let fields = CString::new(fields).unwrap();
        let metadata = metadata.map(|m| CString::new(m).unwrap());
        unsafe {
            inkboy_render_card_with_media(
                self.font.as_ptr(),
                c"Arbitrary deck".as_ptr(),
                fields.as_ptr(),
                metadata
                    .as_ref()
                    .map_or(std::ptr::null(), |value| value.as_ptr()),
                answer,
                page,
                &mut self.pages,
                &mut self.audio,
                &mut self.source,
                &mut self.frame,
            )
        }
    }
    fn reserved(&self) {
        assert!(self.frame[4400..].iter().all(|&byte| byte == 255));
    }
}
fn fields(values: &[&str]) -> String {
    values.join("\x1f")
}
const QUANTITY: &str = "inkboy:v2:front=compare(0,1,4,2);back=precision(0,1,2)";
const LANGUAGE: &str = "inkboy:v2:front=hero(0,MANDARIN,SAY IT / DEFINE IT);back=detail(0,2,18,3,4,0,MEANING)|context(5,7,8,6,5,EXAMPLE,PRONUNCIATION,TRANSLATION,IN CONTEXT)";
fn mandarin(
    word: &str,
    example: &str,
    pinyin: &str,
    translation: &str,
    definition: &str,
) -> String {
    let mut values = vec![
        word,
        word,
        "shén me",
        "what?",
        "",
        example,
        "",
        pinyin,
        translation,
    ];
    values.extend([""; 9]);
    values.push(definition);
    fields(&values)
}

#[test]
#[ignore = "run with generated font atlases: standalone/run_host_tests.sh"]
fn card_layouts_and_long_examples() {
    let samples = [
        (
            fields(&[
                "temperature",
                "22 7/9 °C",
                r#"<span data-uc="Exact">73 °F</span>"#,
                "°C",
                "°F",
                "fraction → decimal",
            ]),
            QUANTITY,
        ),
        (
            fields(&[
                "mass",
                "1 lb",
                r#"<span data-uc="Rounded" data-label="Exact" data-ref="453.59237 g">454 g</span>"#,
                "lb",
                "g",
                "decimal → decimal",
            ]),
            QUANTITY,
        ),
        (
            fields(&[
                "US volume",
                "15 L",
                r#"<span data-uc="Rounded" data-label="More digits" data-ref="3 gal 3 qt 1 pt 11.210341 fl oz">3 gal 3 qt 1 pt 11.21 fl oz</span>"#,
                "L",
                "gal + qt + pt + fl oz",
                "decimal → mixed",
            ]),
            QUANTITY,
        ),
        (
            fields(&[
                "cooking",
                "15 ml",
                "1.01 tbsp",
                "ml",
                "tbsp",
                "decimal → decimal",
            ]),
            QUANTITY,
        ),
        (
            fields(&[
                "volume",
                "1 qt(us) 8.58 fl oz(us)",
                "1200 ml",
                "qt + fl oz",
                "ml",
                "mixed → decimal",
            ]),
            QUANTITY,
        ),
        (
            mandarin(
                "什么",
                "我们是什么？",
                "wǒmen shì shénme ？",
                "What are we?",
                "what; what kind of",
            ),
            LANGUAGE,
        ),
        (
            mandarin(
                "的",
                &"我们是什么？".repeat(8),
                &"wǒmen shì shénme ".repeat(8),
                &"What are we? ".repeat(8),
                "possessive or noun-modifying particle; turns a phrase into a noun",
            ),
            LANGUAGE,
        ),
    ];
    let mut render = Render::new();
    for (card, metadata) in samples {
        for answer in [false, true] {
            let mut page = 0;
            loop {
                assert!(render.page(&card, Some(metadata), answer, page));
                assert!(render.frame[..4400].iter().any(|&b| b != 255));
                render.reserved();
                if answer && card.contains("data-ref=") {
                    for region in [55 * 25..107 * 25, 111 * 25..112 * 25, 132 * 25..174 * 25] {
                        assert!(render.frame[region].iter().any(|&b| b != 255));
                    }
                }
                page += 1;
                if page >= render.pages {
                    break;
                }
            }
        }
    }
}
fn supported(fields: &str) -> bool {
    let fields = CString::new(fields).unwrap();
    unsafe { inkboy_card_supported(c"Custom deck".as_ptr(), fields.as_ptr()) }
}
#[test]
#[ignore = "run with generated font atlases: standalone/run_host_tests.sh"]
fn stacked_fractions_and_metadata() {
    let mut render = Render::new();
    let card = fields(&[
        "temperature",
        "22 7/9 °C",
        r#"<span data-uc="Exact">73 °F</span>"#,
        "°C",
        "°F",
        "fraction",
        "inkboy:v1:quantity",
    ]);
    assert!(supported(&card));
    assert!(render.page(&card, None, false, 0));
    let bits = render.frame[65 * 25..66 * 25]
        .iter()
        .map(|b| format!("{b:08b}"))
        .collect::<String>();
    assert!(bits.contains("0000000000"));
    render.reserved();
    let generic = fields(&[
        "What is a quarter?",
        "1/4",
        "One of four equal parts",
        "inkboy:v1:front=0;back=1,2",
    ]);
    assert!(supported(&generic));
    assert!(render.page(&generic, None, false, 0));
    assert_eq!(render.pages, 1);
    let question = render.frame;
    assert!(render.page(&generic, None, true, 0));
    assert_eq!(render.pages, 2);
    assert_ne!(render.frame, question);
    assert!(render.page(&generic, None, true, 1));
    assert!(!render.page(&generic, None, true, 2));
    let grouped = fields(&["Question", "Answer", "Detail", "inkboy:v1:front=0;back=1+2"]);
    assert!(render.page(&grouped, None, true, 0));
    assert_eq!(render.pages, 1);
    render.reserved();
    for bad in [
        "A\x1fB\x1finkboy:v1:front=0;back=2",
        "A\x1fB\x1finkboy:v1:front=0;back=999",
        "A\x1fB\x1finkboy:v1:front=0;back=1,",
    ] {
        assert!(!supported(bad));
    }
}
fn cache_name(key: &str) -> String {
    let hash = key.bytes().fold(14695981039346656037u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(1099511628211)
    });
    format!("{hash:016x}.pcm")
}
fn media(card: &str, ordinal: u32, source: Option<u32>) -> Option<String> {
    let card = CString::new(card).unwrap();
    let mut out = [0 as c_char; 21];
    let ok = unsafe {
        if let Some(source) = source {
            inkboy_media_name_with_source(
                card.as_ptr(),
                ordinal,
                source,
                out.as_mut_ptr(),
                out.len(),
            )
        } else {
            inkboy_media_name(card.as_ptr(), ordinal, out.as_mut_ptr(), out.len())
        }
    };
    ok.then(|| {
        unsafe { CStr::from_ptr(out.as_ptr()) }
            .to_str()
            .unwrap()
            .to_owned()
    })
}
#[test]
#[ignore = "run with generated font atlases: standalone/run_host_tests.sh"]
fn components_and_generic_audio() {
    let mut render = Render::new();
    let card = "Prompt\x1fAnswer\x1fDetail\x1f[sound:pronunciation.mp3]";
    let metadata = "inkboy:v2:front=text(0);back=text(1,2)|voice(1,3,1)";
    assert!(render.page(card, Some(metadata), true, 0));
    assert_eq!(render.pages, 2);
    assert!(render.page(card, Some(metadata), true, 1));
    assert_eq!((render.audio, render.source), (3, 1));
    assert_eq!(
        media(card, 3, Some(1)).unwrap(),
        cache_name("pronunciation.mp3")
    );
    assert_eq!(
        media("Prompt\x1fAnswer\x1fDetail\x1f", 3, Some(1)).unwrap(),
        cache_name("tts:Answer")
    );
}
#[test]
#[ignore = "run with generated font atlases: standalone/run_host_tests.sh"]
fn mandarin_audio_field() {
    let mut values = vec![
        "什么",
        "什麼",
        "shén me",
        "what?",
        "[sound:word.mp3]",
        "我们是什么？",
        "[sound:sentence.mp3]",
        "wǒmen shì shénme",
        "What are we?",
    ];
    values.extend([""; 9]);
    values.push("what");
    let card = fields(&values);
    let metadata = "inkboy:v1:language";
    let mut render = Render::new();
    for (answer, page, ordinal) in [(false, 0, u32::MAX), (true, 0, 4), (true, 1, 6)] {
        assert!(render.page(&card, Some(metadata), answer, page));
        assert_eq!(render.audio, ordinal);
    }
    for (index, name) in [(4, "word.mp3"), (6, "sentence.mp3")] {
        assert_eq!(media(&card, index, None).unwrap(), cache_name(name));
    }
    let no_media = fields(&["什么", "什麼", "shén me", "what?", "", "我们是什么？", ""]);
    for (index, word) in [(4, "什么"), (6, "我们是什么？")] {
        assert_eq!(
            media(&no_media, index, None).unwrap(),
            cache_name(&format!("tts:{word}"))
        );
    }
    assert!(media(&card, 3, None).is_none());
    assert!(media("[sound:bad\x1f.wav]", 0, None).is_none());
}
