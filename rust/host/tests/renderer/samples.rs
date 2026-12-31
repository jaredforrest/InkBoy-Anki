use super::*;

const US_VOLUME: &str = concat!(
    r#"<span data-uc="Rounded" data-label="More digits" data-ref="3 gal 3 qt 1 pt 11.210341 fl oz">"#,
    r#"3 gal 3 qt 1 pt 11.21 fl oz</span>"#,
);

pub(super) fn conversions() -> [(String, &'static str); 5] {
    [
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
                US_VOLUME,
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
    ]
}

pub(super) fn language() -> [(String, &'static str); 2] {
    [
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
    ]
}
