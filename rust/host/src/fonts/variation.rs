use anyhow::Context;
use super::{Library, Result, ensure};
use freetype::ffi;
use std::{ptr, slice};

pub(super) fn variation(library: &Library, face: &mut freetype::Face, size: u32) -> Result<()> {
    let raw = face.raw_mut() as *mut _;
    let mut variation = ptr::null_mut();
    // SAFETY: The borrowed face remains live while FreeType fills the descriptor pointer.
    if unsafe { ffi::FT_Get_MM_Var(raw, &mut variation) } != 0 {
        return Ok(());
    }
    // SAFETY: A successful query owns the descriptor and its axis array until FT_Done_MM_Var.
    let descriptor = unsafe { variation.as_ref() }.context("missing FreeType variation descriptor")?;
    if descriptor.num_axis == 0 || descriptor.axis.is_null() {
        // SAFETY: No axis slice exists. The successful query transferred this descriptor to us.
        unsafe { ffi::FT_Done_MM_Var(library.raw(), variation) };
        return Ok(());
    }
    // SAFETY: The nonempty array is owned by the descriptor through coordinate collection.
    let axes = unsafe { slice::from_raw_parts(descriptor.axis, descriptor.num_axis as usize) };
    let coordinates: Vec<_> = axes
        .iter()
        .map(|axis| {
            if axis.tag == u32::from_be_bytes(*b"wght") as ffi::FT_ULong {
                ((if size >= 16 { 550 } else { 600 }) * 65536).clamp(axis.minimum, axis.maximum)
            } else {
                axis.def
            }
        })
        .collect();
    // SAFETY: The coordinate vector has exactly one fixed-point value per reported axis and stays live.
    let error = unsafe {
        ffi::FT_Set_Var_Design_Coordinates(raw, coordinates.len() as _, coordinates.as_ptr())
    };
    // SAFETY: Release the descriptor once with the same library that created the face.
    unsafe {
        ffi::FT_Done_MM_Var(library.raw(), variation);
    }
    ensure!(error == 0, "failed to set font variation");
    Ok(())
}
