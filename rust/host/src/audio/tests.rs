use super::{HashMap, Result, audio_pairs};
#[test]
fn named_audio_components_resolve_independent_of_deck() -> Result<()> {
    let names = HashMap::from([
        ("Prompt".into(), 0),
        ("Answer".into(), 1),
        ("Clip".into(), 3),
    ]);
    assert_eq!(
        audio_pairs(
            "inkboy:v2:front=text(@{Prompt});back=voice(@{Answer},@{Clip},@{Answer})",
            &names
        )?,
        vec![(Some(3), Some(1))]
    );
    assert!(audio_pairs("inkboy:v2:front=text(@{Missing});back=voice(1,3,1)", &names)?.is_empty());
    assert_eq!(
        audio_pairs("inkboy:v1:language", &names)?,
        vec![(Some(4), Some(0)), (Some(6), Some(5))]
    );
    Ok(())
}

#[test]
fn cache_keys_reject_missing_text_and_oversized_audio_names() {
    assert!(super::clip_hash("tts:", true).is_none());
    assert!(super::clip_hash(&"x".repeat(256), false).is_none());
    assert!(super::clip_hash(&"x".repeat(255), false).is_some());
}
