# BLE gamepad host

Rust uses the ESP-IDF native esp_hidh API. The GAP adapter in
`rust/core/src/ble_controller/sdk/gap.rs` filters HID advertisements without
retaining SDK buffers or printing scan results to the shared USB console.
The previous adapter used the ESP-IDF v6.1 esp_hid_host example from
Espressif Systems (Unlicense OR CC0-1.0).

The adapter accepts the ESP32 Gamepad name and its existing HID report 3. Buttons
1–8 occupy the first report byte; ID is supplied separately by esp_hidh. Physical
mapping is calibrated and stored by the player. It is not a general gamepad HID
report parser. Report loss releases inputs after two seconds; disconnection
restarts discovery. `ble_gamepad_stop` ends scanning and releases the controller
so that the USB controller can take over; start and stop are idempotent and the
Bluetooth stack stays initialised in between. See the top-level README for
pairing and wiring.
