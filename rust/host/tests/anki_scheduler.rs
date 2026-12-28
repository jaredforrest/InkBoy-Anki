//! Scheduling reference values captured from official Anki on synthetic cards.
use inkboy_core::{
    fsrs::{Memory, fsrs6_default_weights, next},
    scheduler::{Card, Config, Time, review},
};
use serde_json::Value;

fn source_card(source: &Value) -> (Card, Option<Memory>) {
    let n = |key: &str| source[key].as_i64().unwrap();
    let memory = source["memory"].as_array().map(|m| Memory {
        stability: m[0].as_f64().unwrap() as f32,
        difficulty: m[1].as_f64().unwrap() as f32,
    });
    let card = Card {
        kind: n("kind") as i32,
        queue: n("queue") as i32,
        due: n("due"),
        interval: n("interval") as u32,
        ease: n("ease") as u32,
        reps: n("reps") as u32,
        lapses: n("lapses") as u32,
        remaining: n("remaining") as u32,
        has_memory: memory.is_some(),
        memory: memory.unwrap_or_default(),
    };
    (card, memory)
}

#[test]
fn official_anki_learning_and_fsrs() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/anki/schedule.json")).unwrap();
    for case in cases {
        let (card, memory) = source_card(&case["card"]);
        let config = Config {
            fsrs_enabled: case["fsrs"].as_bool().unwrap(),
            ..Config::default()
        };
        let time = Time {
            now: case["now"].as_i64().unwrap(),
            today: case["today"].as_u64().unwrap() as u32,
            seconds_until_rollover: 43200,
            elapsed_days: 0,
        };
        for (index, expected) in case["ratings"].as_array().unwrap().iter().enumerate() {
            let rating = index as u32 + 1;
            let actual = review(&config, &card, &time, rating).unwrap();
            if expected["kind"] == "learning" {
                assert_eq!(actual.card.kind, 1);
                assert_eq!(
                    actual.delay_seconds,
                    expected["delay"].as_u64().unwrap() as u32
                );
                assert_eq!(
                    actual.card.remaining,
                    expected["remaining"].as_u64().unwrap() as u32
                );
            } else {
                assert_eq!(actual.card.kind, 2);
                assert!(
                    actual
                        .card
                        .interval
                        .abs_diff(expected["interval"].as_u64().unwrap() as u32)
                        <= 2
                );
            }
            if config.fsrs_enabled {
                let actual = next(&fsrs6_default_weights, memory, 0, rating).unwrap();
                let expected = expected["memory"].as_array().unwrap();
                assert!(
                    (f64::from(actual.stability) - expected[0].as_f64().unwrap()).abs() < 0.0001
                );
                assert!(
                    (f64::from(actual.difficulty) - expected[1].as_f64().unwrap()).abs() < 0.0001
                );
            }
        }
    }
}
