use super::*;
fn cache_name(key: &str) -> String {
    let hash = key.bytes().fold(14695981039346656037u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(1099511628211)
    });
    format!("{hash:016x}.pcm")
}
fn media(card: &str, ordinal: u32, source: Option<u32>) -> Option<String> {
    let card = CString::new(card).unwrap();
    let mut out = [0u8; 21];
    // SAFETY: The card CString outlives the call and the writable output capacity is passed exactly.
    let ok = unsafe {
        if let Some(source) = source {
            inkboy_media_name_with_source(
                card.as_ptr(),
                ordinal,
                source,
                out.as_mut_ptr().cast(),
                out.len(),
            )
        } else {
            inkboy_media_name(card.as_ptr(), ordinal, out.as_mut_ptr().cast(), out.len())
        }
    };
    ok.then(|| {
        CStr::from_bytes_until_nul(&out).unwrap()
            .to_str()
            .unwrap()
            .to_owned()
    })
}
#[test]
#[ignore = "run with generated font atlases: standalone/run_host_tests.nu"]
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
#[ignore = "run with generated font atlases: standalone/run_host_tests.nu"]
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
