//! cJSON ownership and numeric conversion shared by review, study and sync.
//! Raw children are borrowed from a live parent and never freed individually.
use super::{
    CStr, MAX_SAFE_INTEGER, RawJson, c_char, c_int, cJSON_AddItemToArray, cJSON_AddItemToObject,
    cJSON_CreateArray, cJSON_CreateNumber, cJSON_CreateObject, cJSON_Delete, cJSON_GetArrayItem,
    cJSON_GetNumberValue, cJSON_GetObjectItemCaseSensitive, cJSON_IsNumber, cJSON_PrintUnformatted,
    cJSON_ReplaceItemInObjectCaseSensitive, cJSON_free,
};
pub(crate) struct Json(pub(crate) RawJson);
impl Json {
    pub(crate) fn new(raw: RawJson) -> Option<Self> {
        if raw.is_null() { None } else { Some(Self(raw)) }
    }
    pub(crate) fn object() -> Option<Self> {
        // SAFETY: The constructor takes no references and returns a fresh root or null.
        Self::new(unsafe { cJSON_CreateObject() })
    }
    pub(crate) fn array() -> Option<Self> {
        // SAFETY: The empty array has no borrowed children and is adopted on success.
        Self::new(unsafe { cJSON_CreateArray() })
    }
    pub(crate) fn number(value: f64) -> Option<Self> {
        // SAFETY: cJSON copies the scalar into a separately allocated node.
        Self::new(unsafe { cJSON_CreateNumber(value) })
    }
    pub(crate) fn get(&self, key: &CStr) -> RawJson {
        get(self.0, key)
    }
    pub(crate) fn add(&self, key: &CStr, item: Self) -> Option<()> {
        // SAFETY: The object and item are live. Successful insertion transfers ownership once.
        if unsafe { cJSON_AddItemToObject(self.0, key.as_ptr(), item.0) } == 0 {
            return None;
        }
        core::mem::forget(item);
        Some(())
    }
    pub(crate) fn push(&self, item: Self) -> Option<()> {
        // SAFETY: Only success attaches the owned child. Failure leaves its destructor armed.
        if unsafe { cJSON_AddItemToArray(self.0, item.0) } == 0 {
            return None;
        }
        core::mem::forget(item);
        Some(())
    }
    pub(crate) fn set_number(&self, key: &CStr, value: f64) -> Option<()> {
        let item = Self::number(value)?;
        if self.get(key).is_null() {
            return self.add(key, item);
        }
        // SAFETY: The new number is detached and key names an existing field in this object.
        if unsafe { cJSON_ReplaceItemInObjectCaseSensitive(self.0, key.as_ptr(), item.0) } == 0 {
            return None;
        }
        core::mem::forget(item);
        Some(())
    }
    pub(crate) fn into_raw(self) -> RawJson {
        let raw = self.0;
        core::mem::forget(self);
        raw
    }
}
impl Drop for Json {
    fn drop(&mut self) {
        // SAFETY: Only owning handles reach drop. Borrowed JSON views use ManuallyDrop.
        unsafe { cJSON_Delete(self.0) };
    }
}
pub(crate) struct Printed(pub(crate) *mut c_char);
impl Printed {
    pub(crate) fn new(json: &Json) -> Option<Self> {
        // SAFETY: The borrowed JSON remains live while cJSON allocates its own terminated copy.
        let raw = unsafe { cJSON_PrintUnformatted(json.0) };
        (!raw.is_null()).then_some(Self(raw))
    }
}
impl Drop for Printed {
    fn drop(&mut self) {
        // SAFETY: This uniquely owned printer result must be returned to the cJSON allocator.
        unsafe {
            cJSON_free(self.0.cast());
        }
    }
}
pub(crate) fn numeric_value(raw: RawJson) -> Option<f64> {
    // SAFETY: Type tests accept null for a missing field or an item in the current JSON tree.
    if unsafe { cJSON_IsNumber(raw) } == 0 {
        return None;
    }
    // SAFETY: The preceding check established that raw is a numeric node in the live tree.
    Some(unsafe { cJSON_GetNumberValue(raw) })
}
pub(crate) fn number(raw: RawJson) -> Option<i64> {
    let value = numeric_value(raw)?;
    if !value.is_finite() || value.abs() > MAX_SAFE_INTEGER as f64 || (value as i64) as f64 != value
    {
        None
    } else {
        Some(value as i64)
    }
}
pub(crate) fn get(raw: RawJson, key: &CStr) -> RawJson {
    // SAFETY: The key is terminated. cJSON returns a borrowed child or null for a missing key.
    unsafe { cJSON_GetObjectItemCaseSensitive(raw, key.as_ptr()) }
}
pub(crate) fn item(raw: RawJson, index: c_int) -> RawJson {
    // SAFETY: The parent tree retains the node. Out-of-range lookups return null.
    unsafe { cJSON_GetArrayItem(raw, index) }
}
pub(crate) fn integer(raw: RawJson, index: c_int) -> Option<i64> {
    number(item(raw, index))
}
