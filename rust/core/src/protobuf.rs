//! Bounded reader for the small protobuf messages stored in Anki SQLite.
use core::{
    ffi::{c_int, c_uint},
    slice,
};

#[repr(C)]
pub struct Reader {
    pub(crate) cursor: *const u8,
    pub(crate) end: *const u8,
}
crate::target_abi::layout!(Reader, PROTO_READER_T_SIZE, PROTO_READER_T_ALIGN,
    cursor => PROTO_READER_T_cursor,
    end => PROTO_READER_T_end,
);

#[repr(C)]
#[derive(Default)]
pub struct Field {
    pub(crate) field: c_uint,
    pub(crate) wire: c_uint,
    pub(crate) integer: u64,
    pub(crate) bytes: *const u8,
    pub(crate) length: usize,
}
crate::target_abi::layout!(Field, PROTO_FIELD_T_SIZE, PROTO_FIELD_T_ALIGN,
    field => PROTO_FIELD_T_field,
    wire => PROTO_FIELD_T_wire,
    integer => PROTO_FIELD_T_integer,
    bytes => PROTO_FIELD_T_bytes,
    length => PROTO_FIELD_T_length,
);

impl Reader {
    unsafe fn varint(&mut self) -> Option<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            if self.cursor == self.end {
                return None;
            }
            // SAFETY: the cursor starts in the supplied range and we checked
            // that at least one byte remains. The advance can reach end.
            let byte = unsafe {
                let byte = *self.cursor;
                self.cursor = self.cursor.add(1);
                byte
            };
            if shift == 63 && byte > 1 {
                return None;
            }
            value |= u64::from(byte & 127) << shift;
            if byte & 128 == 0 {
                return Some(value);
            }
        }
        None
    }

    pub(crate) unsafe fn next(&mut self, field: &mut Field) -> c_int {
        if self.cursor == self.end {
            return 0;
        }
        *field = Field::default();
        // SAFETY: next receives a live contiguous range. varint checks end before every read.
        let Some(key) = (unsafe { self.varint() }) else {
            return -1;
        };
        if key >> 3 == 0 || key >> 3 > 0x1fffffff {
            return -1;
        }
        field.field = (key >> 3) as c_uint;
        field.wire = (key & 7) as c_uint;
        let length = match field.wire {
            0 => {
                // SAFETY: the key stopped at or before end. Decode the integer in the same range.
                let Some(value) = (unsafe { self.varint() }) else {
                    return -1;
                };
                field.integer = value;
                return 1;
            }
            1 => 8,
            2 => {
                // SAFETY: the length prefix follows the key within the same live message.
                let Some(value) = (unsafe { self.varint() }) else {
                    return -1;
                };
                value
            }
            5 => 4,
            _ => return -1,
        };
        // SAFETY: both pointers lie in the original message or one past it.
        let remaining = unsafe { self.end.offset_from(self.cursor) };
        if remaining < 0 || length > remaining as u64 {
            return -1;
        }
        field.bytes = self.cursor;
        field.length = length as usize;
        // SAFETY: remaining bounded the complete fixed-width or length-delimited payload.
        self.cursor = unsafe { self.cursor.add(field.length) };
        1
    }
}

/// # Safety
/// Reader must describe a live contiguous byte range. The reader and
/// field slots must be exclusively writable and disjoint from that range.
/// The field slot may be uninitialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn proto_next(reader: *mut Reader, field: *mut Field) -> c_int {
    if reader.is_null() || field.is_null() {
        return -1;
    }
    let mut parsed = Field::default();
    // SAFETY: the caller supplies an initialized cursor and live byte range.
    let status = unsafe { (*reader).next(&mut parsed) };
    if status != 0 {
        // SAFETY: the separate output slot is writable. Never borrow it
        // before initialization, and preserve the previous field at EOF.
        unsafe { field.write(parsed) };
    }
    status
}

/// # Safety
/// Non-null field and value must point to valid objects. A fixed32 field must have four readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn proto_float(field: *const Field, value: *mut f32) -> bool {
    // SAFETY: a non-null field is an initialized descriptor borrowed only for this conversion.
    let Some(field) = (unsafe { field.as_ref() }) else {
        return false;
    };
    if value.is_null() || field.wire != 5 || field.length != 4 || field.bytes.is_null() {
        return false;
    }
    // SAFETY: the checked fixed32 descriptor provides four readable bytes with no alignment requirement.
    let bytes = unsafe { slice::from_raw_parts(field.bytes, 4) };
    let float = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    // SAFETY: the input has been consumed and the caller provided one writable float slot.
    unsafe { value.write(float) };
    float.is_finite()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    #[test]
    fn next_accepts_uninitialized_output_and_keeps_the_last_field_at_eof() {
        let message = [8u8, 150, 1];
        let mut reader = Reader {
            cursor: message.as_ptr(),
            end: message.as_ptr_range().end,
        };
        let mut output = MaybeUninit::<Field>::uninit();
        // SAFETY: message remains live, both outputs have separate storage,
        // and only a successful field decode is assumed initialized.
        unsafe {
            assert_eq!(proto_next(&mut reader, output.as_mut_ptr()), 1);
            assert_eq!(proto_next(&mut reader, output.as_mut_ptr()), 0);
            assert_eq!(output.assume_init().integer, 150);
        }
    }
}
