# esp-sim emulator compatibility patch

Source: esp-hal 1.2.2 from crates.io, retaining upstream MIT/Apache-2.0 licenses.

Added optional feature `esp-emu-rc2`. Only this feature bypasses the post-completion
SR.RESP_REC check in i2c/master/low_level/mod.rs. The preceding NACK interrupt,
arbitration, and timeout checks remain intact. esp-emu 1.0.0-rc2 delivers bus
transactions but does not set RESP_REC, causing upstream HAL reads to fail before
copying RX FIFO bytes. No emulator errors are suppressed by the app adapter.

Enabled only by the standalone demo firmware's named compatibility feature.
Use `--no-default-features` when building that fixture for hardware. Remove this
patch when the emulator models RESP_REC correctly. The rest of the crate is
unchanged.
