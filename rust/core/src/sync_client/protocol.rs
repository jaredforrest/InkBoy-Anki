use super::{
    Buffer, CStr, Client, JSON_LIMIT, Json, ManuallyDrop, Printed, RawJson, anki_wire_request,
    c_char, c_int, c_void, cJSON_CreateString, cJSON_Duplicate, cJSON_GetArraySize, cJSON_IsArray,
    cJSON_IsObject, cJSON_IsTrue, cJSON_Parse, cJSON_ParseWithLengthOpts, cJSON_ReplaceItemInArray,
    cJSON_ReplaceItemInObjectCaseSensitive, get, ptr, realloc,
};

pub(super) fn parse(raw: &CStr) -> Option<Json> {
    Json::new(unsafe { cJSON_Parse(raw.as_ptr()) })
}
pub(super) fn string(raw: *const c_char) -> Option<Json> {
    if raw.is_null() {
        None
    } else {
        Json::new(unsafe { cJSON_CreateString(raw) })
    }
}
pub(super) fn duplicate(raw: RawJson) -> Option<Json> {
    Json::new(unsafe { cJSON_Duplicate(raw, 1) })
}
pub(super) fn array_empty(raw: RawJson) -> bool {
    unsafe { cJSON_IsArray(raw) != 0 && cJSON_GetArraySize(raw) == 0 }
}
pub(super) fn truth(raw: RawJson) -> bool {
    unsafe { cJSON_IsTrue(raw) != 0 }
}
pub(super) fn borrowed(raw: RawJson) -> ManuallyDrop<Json> {
    ManuallyDrop::new(Json(raw))
}
pub(super) fn replace_array(raw: RawJson, index: c_int, value: i64) -> Option<()> {
    let json = Json::number(value as f64)?;
    if unsafe { cJSON_ReplaceItemInArray(raw, index, json.0) } == 0 {
        return None;
    }
    core::mem::forget(json);
    Some(())
}
pub(super) fn replace_object(raw: RawJson, key: &CStr, json: Json) -> Option<()> {
    if unsafe { cJSON_ReplaceItemInObjectCaseSensitive(raw, key.as_ptr(), json.0) } == 0 {
        return None;
    }
    core::mem::forget(json);
    Some(())
}
pub(super) fn no_chunks(raw: RawJson) -> bool {
    (unsafe { cJSON_IsObject(raw) != 0 })
        && [c"cards", c"notes", c"revlog"].iter().all(|key| {
            let item = get(raw, key);
            item.is_null() || array_empty(item)
        })
}
pub(super) fn make_header(client: &Client) -> Option<Printed> {
    let json = Json::object()?;
    json.add(c"v", Json::number(11.)?)?;
    json.add(c"k", string(client.key)?)?;
    json.add(c"s", string(client.session)?)?;
    json.add(c"c", string(c"InkBoy-dev".as_ptr())?)?;
    Printed::new(&json)
}
unsafe extern "C" fn json_sink(context: *mut c_void, data: *const c_void, length: usize) -> bool {
    let buffer = unsafe { &mut *context.cast::<Buffer>() };
    if length > JSON_LIMIT - buffer.length {
        return false;
    }
    let next = unsafe { realloc(buffer.data.cast(), buffer.length + length + 1) }.cast::<u8>();
    if next.is_null() {
        return false;
    }
    unsafe {
        ptr::copy_nonoverlapping(data.cast::<u8>(), next.add(buffer.length), length);
        next.add(buffer.length + length).write(0);
    }
    buffer.data = next;
    buffer.length += length;
    true
}
pub(super) fn request(client: &Client, method: &CStr, payload: Option<&Json>) -> Option<Json> {
    let header = make_header(client)?;
    let body = match payload {
        Some(payload) => Some(Printed::new(payload)?),
        None => None,
    };
    let json = body.as_ref().map_or(c"{}".as_ptr(), |p| p.0);
    let length = unsafe { CStr::from_ptr(json) }.to_bytes().len();
    let mut response = Buffer {
        data: ptr::null_mut(),
        length: 0,
    };
    if !unsafe {
        anki_wire_request(
            &client.transport,
            method.as_ptr(),
            header.0,
            json,
            length,
            JSON_LIMIT,
            Some(json_sink),
            (&mut response as *mut Buffer).cast(),
        )
    } || response.length == 0
    {
        return None;
    }
    Json::new(unsafe {
        cJSON_ParseWithLengthOpts(
            response.data.cast(),
            response.length + 1,
            ptr::null_mut(),
            1,
        )
    })
}
/// # Safety
/// Client, method and optional payload must be valid for the request.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anki_sync_json(
    client: *mut Client,
    method: *const c_char,
    payload: RawJson,
) -> RawJson {
    if client.is_null() || method.is_null() {
        return ptr::null_mut();
    }
    let payload = borrowed(payload);
    request(
        unsafe { &*client },
        unsafe { CStr::from_ptr(method) },
        (!payload.0.is_null()).then_some(&*payload),
    )
    .map_or(ptr::null_mut(), Json::into_raw)
}
pub(super) fn meta(client: &Client) -> Option<Json> {
    request(
        client,
        c"meta",
        Some(&parse(
            c"{\"v\":11,\"cv\":\"anki,26.11 (InkBoy-dev),linux\"}",
        )?),
    )
}
