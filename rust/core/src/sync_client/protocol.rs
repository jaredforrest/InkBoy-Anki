use super::{
    Buffer, CStr, Client, JSON_LIMIT, Json, ManuallyDrop, Printed, RawJson, anki_send_request,
    c_char, c_int, c_void, cJSON_CreateString, cJSON_Duplicate, cJSON_GetArraySize, cJSON_IsArray,
    cJSON_IsObject, cJSON_IsTrue, cJSON_Parse, cJSON_ParseWithLengthOpts, cJSON_ReplaceItemInArray,
    cJSON_ReplaceItemInObjectCaseSensitive, get, ptr, realloc,
};

pub(super) fn parse(raw: &CStr) -> Option<Json> {
    // SAFETY: The input is terminated and parsing produces an independent tree.
    Json::new(unsafe { cJSON_Parse(raw.as_ptr()) })
}
pub(super) fn string(raw: *const c_char) -> Option<Json> {
    if raw.is_null() {
        None
    } else {
        // SAFETY: The caller retains the checked C string while cJSON copies its contents.
        Json::new(unsafe { cJSON_CreateString(raw) })
    }
}
pub(super) fn duplicate(raw: RawJson) -> Option<Json> {
    // SAFETY: The source belongs to the current batch and recursion copies its children.
    Json::new(unsafe { cJSON_Duplicate(raw, 1) })
}
pub(super) fn array_empty(raw: RawJson) -> bool {
    // SAFETY: The parent retains the node and the array test guards the size query.
    unsafe { cJSON_IsArray(raw) != 0 && cJSON_GetArraySize(raw) == 0 }
}
pub(super) fn truth(raw: RawJson) -> bool {
    // SAFETY: A missing property yields null, which the cJSON type predicate accepts.
    unsafe { cJSON_IsTrue(raw) != 0 }
}
pub(super) fn borrowed(raw: RawJson) -> ManuallyDrop<Json> {
    ManuallyDrop::new(Json(raw))
}
pub(super) fn replace_array(raw: RawJson, index: c_int, value: i64) -> Option<()> {
    let json = Json::number(value as f64)?;
    // SAFETY: The fresh number transfers to the live array only on replacement success.
    if unsafe { cJSON_ReplaceItemInArray(raw, index, json.0) } == 0 {
        return None;
    }
    core::mem::forget(json);
    Some(())
}
pub(super) fn replace_object(raw: RawJson, key: &CStr, json: Json) -> Option<()> {
    // SAFETY: The key is terminated and only successful replacement transfers the new child.
    if unsafe { cJSON_ReplaceItemInObjectCaseSensitive(raw, key.as_ptr(), json.0) } == 0 {
        return None;
    }
    core::mem::forget(json);
    Some(())
}
pub(super) fn no_chunks(raw: RawJson) -> bool {
    // SAFETY: The response owns raw throughout this type test and subsequent field lookups.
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
    // SAFETY: Each synchronous request lends one local buffer to its serial callbacks.
    let buffer = unsafe { &mut *context.cast::<Buffer>() };
    if length > JSON_LIMIT - buffer.length {
        return false;
    }
    // SAFETY: The prior allocation came from realloc and the limit leaves room for a NUL.
    let next = unsafe { realloc(buffer.data.cast(), buffer.length + length + 1) }.cast::<u8>();
    if next.is_null() {
        return false;
    }
    // SAFETY: Incoming bytes are separate from the resized buffer, which also fits the NUL.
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
    // SAFETY: Both the static fallback and the owned printer output are terminated.
    let length = unsafe { CStr::from_ptr(json) }.to_bytes().len();
    let mut response = Buffer {
        data: ptr::null_mut(),
        length: 0,
    };
    // SAFETY: Body, header and response outlive all synchronous callbacks for this request.
    if !unsafe {
        anki_send_request(
            &client.transport,
            crate::sync_wire::Request {
                method: method.as_ptr(),
                header: header.0,
                json,
                length,
            },
            JSON_LIMIT,
            Some(json_sink),
            (&mut response as *mut Buffer).cast(),
        )
    } || response.length == 0
    {
        return None;
    }
    // SAFETY: A nonempty sink result includes the trailing NUL in the allocated region.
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
        // SAFETY: The client passed the null check and is borrowed for this single request.
        unsafe { &*client },
        // SAFETY: The caller provides a terminated method name which is now known non-null.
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
