use inkboy_core::{
    card_layout::{RenderOutputs, RenderRequest, inkboy_card_supported, render_card_shaded},
    media::{inkboy_media_name, inkboy_media_name_with_source},
};
use std::{
    ffi::{CStr, CString},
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
        // SAFETY: All C strings survive the call. Counters and the 5000-byte framebuffer are disjoint outputs.
        unsafe {
            render_card_shaded(
                RenderRequest {
                    directory: self.font.as_ptr(),
                    fields: fields.as_ptr(),
                    explicit: metadata
                        .as_ref()
                        .map_or(std::ptr::null(), |value| value.as_ptr()),
                    answer,
                    page,
                },
                RenderOutputs {
                    pages: &mut self.pages,
                    audio: &mut self.audio,
                    audio_source: &mut self.source,
                },
                &mut self.frame,
                None,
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
const LANGUAGE: &str = "inkboy:v2:front=hero(0,MANDARIN,SAY IT / DEFINE \
    IT);back=detail(0,2,18,3,4,0,MEANING)|context(5,7,8,6,5,EXAMPLE,PRONUNCIATION,TRANSLATION,IN CONTEXT)";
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

#[path = "renderer/audio.rs"]
mod audio;
#[path = "renderer/samples.rs"]
mod samples;

fn check_reference_regions(render: &Render) {
    for region in [55 * 25..107 * 25, 111 * 25..112 * 25, 132 * 25..174 * 25] {
        assert!(render.frame[region].iter().any(|&b| b != 255));
    }
}

#[test]
#[ignore = "run with generated font atlases: standalone/run_host_tests.nu"]
fn card_layouts_and_long_examples() {
    let mut render = Render::new();
    for (card, metadata) in samples::conversions()
        .into_iter()
        .chain(samples::language())
    {
        for answer in [false, true] {
            let mut page = 0;
            loop {
                assert!(render.page(&card, Some(metadata), answer, page));
                assert!(render.frame[..4400].iter().any(|&b| b != 255));
                render.reserved();
                if answer && card.contains("data-ref=") {
                    check_reference_regions(&render);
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
    // SAFETY: Both the literal deck and owned fields remain NUL-terminated through the support check.
    unsafe { inkboy_card_supported(c"Custom deck".as_ptr(), fields.as_ptr()) }
}
#[test]
#[ignore = "run with generated font atlases: standalone/run_host_tests.nu"]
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
