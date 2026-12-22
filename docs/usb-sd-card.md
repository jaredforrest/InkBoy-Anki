# USB SD card access

Open **Settings → USB SD CARD** and confirm **ENTER USB MODE**. InkBoy saves
the current game and restarts into USB storage mode. Connect the board to a
computer with a USB-C data cable. The SD card should appear as a removable
drive and can be read and written using the computer's file manager.

Eject the drive using the computer and disconnect the cable before leaving
this mode. Then hold BOOT
for two seconds and release it to restart InkBoy. If the computer has not
connected yet, the same button gesture exits immediately after the hold.
If the host does not report an eject or disconnect to the board, power-cycle
the board after safely ejecting the drive. Unplugging USB alone may leave a
battery-powered board running.

The game and Anki features are unavailable while USB storage is active.
The firmware does not format the card. Keep a backup before experimenting
with writes and always eject before disconnecting.

USB storage temporarily owns the native USB port, so the USB controller and
Serial-JTAG console are unavailable in this mode. Normal boot restores the
saved controller setting. For flashing recovery see [USB access](flashing.md).

## Hardware checks

1. With a spare card containing a known file, enter USB SD CARD mode.
2. Check that the drive appears and the file can be copied to the computer.
3. Copy a small test file onto the drive, eject it, and hold BOOT to exit.
4. Re-enter the mode and verify the file, then eject and return to InkBoy.
5. Check ROM browsing, save loading and the selected controller after exit.
6. Repeat with no card inserted and verify the error screen and BOOT recovery.
