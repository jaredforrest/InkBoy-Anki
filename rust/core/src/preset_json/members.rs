use super::{
    BAD, CStr, MISSING, RawJson, cJSON_GetArraySize, cJSON_GetNumberValue, cJSON_GetStringValue,
    cJSON_IsArray, cJSON_IsBool, cJSON_IsNumber, cJSON_IsObject, cJSON_IsTrue, get,
};

pub(super) fn member(object: RawJson, key: &CStr) -> Result<RawJson, u32> {
    let node = get(object, key);
    if node.is_null() {
        Err(MISSING)
    } else {
        Ok(node)
    }
}
pub(super) fn as_int(node: RawJson, low: i32, high: i32) -> Result<i32, u32> {
    // SAFETY: The parser retains the tree and the numeric predicate accepts absent nodes.
    if unsafe { cJSON_IsNumber(node) } == 0 {
        return Err(BAD);
    }
    // SAFETY: The type check selected a number in the still-live JSON tree.
    let value = unsafe { cJSON_GetNumberValue(node) };
    if !value.is_finite()
        || value < low as f64
        || value > high as f64
        || value != (value as i32) as f64
    {
        return Err(BAD);
    }
    Ok(value as i32)
}
pub(super) fn member_int(object: RawJson, key: &CStr, low: i32, high: i32) -> Result<i32, u32> {
    as_int(member(object, key)?, low, high)
}
pub(super) fn member_object(object: RawJson, key: &CStr) -> Result<RawJson, u32> {
    let node = member(object, key)?;
    // SAFETY: The member remains owned by the caller’s root while testing its type.
    if unsafe { cJSON_IsObject(node) } != 0 {
        Ok(node)
    } else {
        Err(BAD)
    }
}
pub(super) fn member_choice(object: RawJson, key: &CStr, choices: &[&CStr]) -> Result<usize, u32> {
    let node = member(object, key)?;
    // SAFETY: The node remains live during the getter and subsequent choice comparison.
    let raw = unsafe { cJSON_GetStringValue(node) };
    if raw.is_null() {
        return Err(BAD);
    }
    // SAFETY: The checked cJSON string is terminated and compared before returning to the tree owner.
    let raw = unsafe { CStr::from_ptr(raw) };
    choices.iter().position(|&choice| choice == raw).ok_or(BAD)
}
pub(super) fn member_array(object: RawJson, key: &CStr) -> Result<RawJson, u32> {
    let node = member(object, key)?;
    // SAFETY: The size getter runs only for an array retained by the parent JSON object.
    if unsafe { cJSON_IsArray(node) } == 0 || unsafe { cJSON_GetArraySize(node) } != 4 {
        Err(BAD)
    } else {
        Ok(node)
    }
}
pub(super) fn boolean(node: RawJson) -> Result<bool, u32> {
    // SAFETY: The predicate accepts a borrowed node or null while the owning tree remains live.
    if unsafe { cJSON_IsBool(node) } == 0 {
        Err(BAD)
    } else {
        // SAFETY: The preceding predicate validated the node as a live JSON boolean.
        Ok(unsafe { cJSON_IsTrue(node) } != 0)
    }
}
