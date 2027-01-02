use super::{
    CStr, Entry, Label, MaybeUninit, Preset, Write, activate, active_preset, confirm,
    display_preset_default, menu_select_rows, name, preset_store_list, preset_store_load,
    preset_store_overwrite, preset_store_save_new, ptr, report,
};

pub(super) fn load(mode: u32, status: &mut Label) {
    let mut entries = [Entry {
        file: [0; 32],
        name: [0; 21],
    }; 16];
    let mut count = 0;
    // SAFETY: The list ABI writes at most sixteen entries and receives a separate count slot.
    let result = unsafe { preset_store_list(mode, entries.as_mut_ptr(), &mut count) };
    if result != 0 {
        report(result, None, false);
        count = 0;
    }
    let mut items = [ptr::null(); 18];
    items[0] = c"DEFAULT".as_ptr();
    if count as usize > entries.len() {
        return;
    }
    for i in 0..count as usize {
        items[i + 1] = entries[i].name.as_ptr();
    }
    items[count as usize + 1] = c"\x1bBACK".as_ptr();
    let mut subtitle = Label::new();
    let _ = write!(subtitle, "{count} SAVED PRESETS ON CARD");
    let mut selected = 0;
    // SAFETY: The entry array and labels outlive selection. The optional direction output is unused.
    let choice = unsafe {
        menu_select_rows(
            c"LOAD PRESET".as_ptr(),
            subtitle.ptr(),
            crate::menu_transfer::MenuRows::prefix(items.as_ptr(), count + 2),
            &mut selected,
            ptr::null_mut(),
        )
    };
    if choice < 0 || choice as u32 > count {
        return;
    }
    // SAFETY: The default getter returns a static preset or null for an unknown display mode.
    let Some(default) = (unsafe { display_preset_default(mode).as_ref() }) else {
        return;
    };
    let mut preset = *default;
    if choice > 0 {
        let entry = &entries[choice as usize - 1];
        // SAFETY: The bounded store entry retains its terminated filename and preset is a separate writable copy.
        let result = unsafe { preset_store_load(mode, entry.file.as_ptr(), &mut preset) };
        if result != 0 {
            report(
                result,
                // SAFETY: The selected entry was initialized by the list operation with a terminated filename.
                Some(unsafe { CStr::from_ptr(entry.file.as_ptr()) }),
                false,
            );
            return;
        }
    }
    if activate(&preset, false) {
        let _ = write!(status, "LOADED {}", name(&preset));
    }
}
pub(super) fn save_new(mode: u32, status: &mut Label) {
    let mut saved = MaybeUninit::<Preset>::uninit();
    let Some(preset) = active_preset(mode) else {
        return;
    };
    // SAFETY: The caller reserves full uninitialized preset storage for the successful save result.
    let result = unsafe { preset_store_save_new(&preset, saved.as_mut_ptr()) };
    if result != 0 {
        report(result, None, true);
        return;
    }
    // SAFETY: Only success reaches this point and the store wrote the complete named preset.
    let saved = unsafe { saved.assume_init() };
    if activate(&saved, false) {
        let _ = write!(status, "SAVED AS {}", name(&saved));
    }
}
pub(super) fn save_over(mode: u32, status: &mut Label) {
    let Some(preset) = active_preset(mode) else {
        return;
    };
    let mut question = Label::new();
    let _ = write!(question, "OVERWRITE {}?", name(&preset));
    if !confirm(c"SAVE PRESET", question.as_c_str(), c"OVERWRITE") {
        return;
    }
    // SAFETY: The active preset copy retains its name and settings throughout overwrite.
    let result = unsafe { preset_store_overwrite(&preset) };
    if result != 0 {
        report(result, None, true);
        return;
    }
    if activate(&preset, false) {
        let _ = write!(status, "SAVED {}", name(&preset));
    }
}
pub(super) fn restore(mode: u32, status: &mut Label) {
    if !confirm(
        c"RESTORE DEFAULT",
        c"REPLACE CURRENT SETTINGS?",
        c"RESTORE DEFAULT",
    ) {
        return;
    }
    // SAFETY: The default getter returns a static preset for supported modes and null otherwise.
    if let Some(preset) = unsafe { display_preset_default(mode).as_ref() }
        && activate(preset, false)
    {
        let _ = write!(status, "RESTORED DEFAULT");
    }
}
