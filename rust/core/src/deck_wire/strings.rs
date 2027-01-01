use super::{CStr, Json, cJSON_CreateString, free, malloc, replace, slice};

fn encoded(length: usize, write: impl FnOnce(&mut [u8])) -> Option<Json> {
    let capacity = length.checked_add(1)?;
    if capacity > isize::MAX as usize {
        return None;
    }
    // SAFETY: reserve space for the complete encoded string and a separate NUL byte.
    let buffer = unsafe { malloc(capacity) }.cast::<u8>();
    if buffer.is_null() {
        return None;
    }
    // SAFETY: initialize all bytes of this exclusive allocation, then
    // expose only the prefix so the writer cannot overwrite its terminator.
    unsafe {
        buffer.write_bytes(0, capacity);
        write(slice::from_raw_parts_mut(buffer, length));
    }
    // SAFETY: cJSON copies this terminated string. Release the temporary
    // malloc base even when allocation of the JSON string failed.
    unsafe {
        let result = Json::new(cJSON_CreateString(buffer.cast()));
        free(buffer.cast());
        result
    }
}

pub(super) fn string(obj: &Json, key: &CStr, bytes: &[u8]) -> Option<()> {
    let item = encoded(bytes.len(), |out| out.copy_from_slice(bytes))?;
    replace(obj, key, item)
}

pub(super) fn deck_name(obj: &Json, bytes: &[u8]) -> Option<()> {
    let separators = bytes.iter().filter(|&&b| b == 31).count();
    let item = encoded(bytes.len().checked_add(separators)?, |out| {
        let mut used = 0;
        for &b in bytes {
            if b == 31 {
                out[used..used + 2].copy_from_slice(b"::");
                used += 2;
            } else {
                out[used] = b;
                used += 1;
            }
        }
    })?;
    replace(obj, c"name", item)
}
