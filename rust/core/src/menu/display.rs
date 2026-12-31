use super::{
    BLE_WAIT, CStr, PC_AWAKE_US, USB_PC, USB_WAIT, c_char, c_void, controller_menu_deadline,
    controller_menu_service, controller_parked, controller_remote_connected, controller_status,
    esp_timer_get_time, free, inkboy_menu_log_selection, input_wait, malloc, mem, menu_idle_wait,
    screen_draw_controller_status, screen_draw_menu, screen_draw_value_menu, screen_panel,
    screen_present, screen_service, screen_service_deadline, slice,
};

pub(super) struct Visible {
    data: *mut c_void,
    pointers: *mut *const c_char,
    indices: *mut u32,
    count: usize,
}

impl Visible {
    pub(super) fn new(items: &[*const c_char]) -> Option<Self> {
        if items.is_empty() {
            return None;
        }
        let pointer_bytes = items.len().checked_mul(mem::size_of::<*const c_char>())?;
        let index_bytes = items.len().checked_mul(mem::size_of::<u32>())?;
        let size = pointer_bytes.checked_add(index_bytes)?;
        let data = unsafe { malloc(size) };
        if data.is_null() {
            return None;
        }
        let mut visible = Self {
            data,
            pointers: data.cast(),
            indices: unsafe { data.cast::<u8>().add(pointer_bytes).cast() },
            count: 0,
        };
        for (i, &item) in items.iter().enumerate() {
            if item.is_null() || unsafe { *item } as u8 == 27 {
                continue;
            }
            unsafe {
                visible.pointers.add(visible.count).write(item);
                visible.indices.add(visible.count).write(i as u32);
            }
            visible.count += 1;
        }
        Some(visible)
    }
    pub(super) fn indices(&self) -> &[u32] {
        unsafe { slice::from_raw_parts(self.indices, self.count) }
    }
}
impl Drop for Visible {
    fn drop(&mut self) {
        unsafe { free(self.data) };
    }
}

fn controller_deadline(now: i64, badge: bool, status_check: i64) -> i64 {
    unsafe {
        if controller_remote_connected() {
            return now + 10000;
        }
        if !matches!(controller_status(), BLE_WAIT | USB_WAIT) || controller_parked() {
            return i64::MAX;
        }
    }
    if badge { status_check } else { now + 200000 }
}

pub(super) struct Display<'a> {
    title: *const c_char,
    subtitle: *const c_char,
    value: *const c_char,
    visible: &'a Visible,
    badge: bool,
    status: u32,
    status_check: i64,
    pub(super) idle_since: i64,
    pub(super) redraw: bool,
}

impl<'a> Display<'a> {
    pub(super) unsafe fn new(
        title: *const c_char,
        subtitle: *const c_char,
        value: *const c_char,
        visible: &'a Visible,
    ) -> Self {
        let title_bytes = unsafe { CStr::from_ptr(title) }.to_bytes();
        let badge = value.is_null() && matches!(title_bytes, b"HOME" | b"CONTROLLER");
        Self {
            title,
            subtitle,
            value,
            visible,
            badge,
            status: unsafe { controller_status() },
            status_check: 0,
            idle_since: 0,
            redraw: true,
        }
    }

    pub(super) fn refresh_status(&mut self) {
        self.status = unsafe { controller_status() };
        self.redraw = true;
    }

    pub(super) unsafe fn draw(
        &mut self,
        cursor: usize,
        selected: &u32,
        items: &[*const c_char],
    ) -> bool {
        if unsafe { controller_menu_service() } {
            self.status_check = 0;
        }
        if self.badge && unsafe { esp_timer_get_time() } >= self.status_check {
            let next = unsafe { controller_status() };
            if next != self.status {
                self.status = next;
                self.redraw = true;
            }
            self.status_check = unsafe { esp_timer_get_time() } + 200000;
        }
        if self.redraw {
            unsafe {
                if self.value.is_null() {
                    screen_draw_menu(
                        screen_panel(),
                        self.title,
                        self.subtitle,
                        self.visible.pointers,
                        self.visible.count as u32,
                        cursor as u32,
                    );
                } else {
                    screen_draw_value_menu(
                        screen_panel(),
                        self.value,
                        self.visible.pointers,
                        cursor as u32,
                    );
                }
                if self.badge {
                    screen_draw_controller_status(screen_panel(), self.status);
                }
                if !screen_present(true) {
                    return false;
                }
                self.redraw = false;
                self.idle_since = esp_timer_get_time();
                inkboy_menu_log_selection(self.title, *selected, items[*selected as usize]);
            }
        }
        true
    }
    pub(super) fn wait(&self) -> bool {
        let busy = unsafe { screen_service() };
        if busy < 0 {
            return false;
        }
        if busy != 0 {
            return true;
        }
        let now = unsafe { esp_timer_get_time() };
        let deadline = unsafe { screen_service_deadline().min(controller_menu_deadline()) }
            .min(controller_deadline(now, self.badge, self.status_check));
        unsafe {
            if controller_status() == USB_PC && now - self.idle_since < PC_AWAKE_US {
                input_wait(deadline.min(self.idle_since + PC_AWAKE_US));
            } else {
                menu_idle_wait(deadline);
            }
        }
        true
    }
}
