# Boot and port

MCUboot or the ESP-IDF bootloader checks the kernel image only. It does not check app slots. `bereg-port` then copies `.data`, zeroes `.bss`, programs the MPU seatbelt once, owns the vectors and the watchdog, and starts the executor. There are no page tables on Cortex-M. The ESP32 flash-cache map was already built by its bootloader.

The host port skips the seatbelt and the bootloader. A Mac test calls the loader on a flash file, advances a mock clock, and reads a pin log. The Cortex-M port and the ESP32 port run that same executor. On Cortex-M, RTIC keeps hardware interrupts above the executor, and Embassy runs at the lowest priority. On the ESP32, one FreeRTOS task on the application core runs the executor and the network stack. The protocol core runs the Wi-Fi and Bluetooth drivers when the board uses them, and it does not run apps.

The chip watchdog resets the device when interrupts stay disabled, so the timer cannot enter. Apps have no call that disables interrupts. Per-app stall detection stays in [process management](process.md).

Renode and QEMU are steps 10 through 12 of the [implementation plan](../implementation-plan.md). They boot this kernel. They are not a separate area.

## Related

- [Boot and the ports](../architecture.md#boot-and-the-ports), including the host simulator
- [If the timer cannot enter](process.md#if-the-timer-cannot-enter)
- [On the Mac](process.md#on-the-mac)
- [Cortex-M kernel on Renode](../implementation-plan.md#step-10-cortex-m-kernel-on-renode)
- [Several slots on Renode](../implementation-plan.md#step-11-several-slots-on-renode)
- [ESP32 kernel on QEMU](../implementation-plan.md#step-12-esp32-kernel-on-qemu)
