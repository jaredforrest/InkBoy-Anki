//! Bounded reader for the small protobuf messages stored in Anki SQLite.
use core::{
    ffi::{c_int, c_uint},
    ptr, slice,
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
            let byte = unsafe { *self.cursor };
            self.cursor = unsafe { self.cursor.add(1) };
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
        *field = Field {
            field: 0,
            wire: 0,
            integer: 0,
            bytes: ptr::null(),
            length: 0,
        };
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
                let Some(value) = (unsafe { self.varint() }) else {
                    return -1;
                };
                field.integer = value;
                return 1;
            }
            1 => 8,
            2 => {
                let Some(value) = (unsafe { self.varint() }) else {
                    return -1;
                };
                value
            }
            5 => 4,
            _ => return -1,
        };
        let remaining = unsafe { self.end.offset_from(self.cursor) };
        if remaining < 0 || length > remaining as u64 {
            return -1;
        }
        field.bytes = self.cursor;
        field.length = length as usize;
        self.cursor = unsafe { self.cursor.add(field.length) };
        1
    }
}

/// # Safety
/// Reader must describe a valid contiguous byte range; field must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn proto_next(reader: *mut Reader, field: *mut Field) -> c_int {
    if reader.is_null() || field.is_null() {
        return -1;
    }
    unsafe { (*reader).next(&mut *field) }
}

/// # Safety
/// Non-null field and value must point to valid objects. A fixed32 field must have four readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn proto_float(field: *const Field, value: *mut f32) -> bool {
    let Some(field) = (unsafe { field.as_ref() }) else {
        return false;
    };
    if value.is_null() || field.wire != 5 || field.length != 4 || field.bytes.is_null() {
        return false;
    }
    let bytes = unsafe { slice::from_raw_parts(field.bytes, 4) };
    let float = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    unsafe { value.write(float) };
    float.is_finite()
}
