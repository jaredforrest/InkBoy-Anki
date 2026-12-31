use super::{FieldPair, HashMap, Regex, Result};
pub(super) fn audio_pairs(
    metadata: &str,
    names: &HashMap<String, usize>,
) -> Result<Vec<FieldPair>> {
    if metadata == "inkboy:v1:language" {
        return Ok(vec![(Some(4), Some(0)), (Some(6), Some(5))]);
    }
    if !metadata.starts_with("inkboy:v2:") {
        return Ok(Vec::new());
    }
    let fields = Regex::new(r"@\{([^}]+)\}")?;
    let mut unresolved = false;
    let resolved = fields.replace_all(metadata, |capture: &regex::Captures<'_>| {
        match names.get(&capture[1]) {
            Some(ordinal) => ordinal.to_string(),
            None => {
                unresolved = true;
                String::new()
            }
        }
    });
    if unresolved {
        return Ok(Vec::new());
    }
    components(&resolved)
}

fn components(resolved: &str) -> Result<Vec<FieldPair>> {
    let components = Regex::new(r"(detail|context|voice)\(([^)]*)\)")?;
    Ok(components
        .captures_iter(resolved)
        .filter_map(|capture| {
            let args: Vec<_> = capture[2].split(',').collect();
            let (recording, source) = match &capture[1] {
                "detail" => (4, 5),
                "context" => (3, 4),
                _ => (1, 2),
            };
            let ordinal = |i| match *args.get(i)? {
                "-" => Some(None),
                text => Some(Some(text.parse().ok()?)),
            };
            Some((ordinal(recording)?, ordinal(source)?))
        })
        .collect())
}
