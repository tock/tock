// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Userspace interface for shift registers.
//!
//! ### `command_number`
//!
//! - `0`: Check if the driver is present.
//! - `1`: Write a value to the shift register. Returns `ErrorCode::SIZE` if the value exceeds the supported bit width.
//! - `2`: Return the number of bits supported by the shift register.

use kernel::hil::shift_register::ShiftRegister;

use kernel::ErrorCode;
use kernel::process::{Error, ProcessId};
use kernel::syscall::{CommandReturn, SyscallDriver};

use capsules_core::driver;
pub const DRIVER_NUM: usize = driver::NUM::ShiftRegister as usize;

pub struct ShiftRegisterDriver<'a, S: ShiftRegister<BITS>, const BITS: usize> {
    shift_register: &'a S,
}

impl<'a, S: ShiftRegister<BITS>, const BITS: usize> ShiftRegisterDriver<'a, S, BITS> {
    pub fn new(shift_register: &'a S) -> Self {
        Self { shift_register }
    }
}

impl<S: ShiftRegister<BITS>, const BITS: usize> SyscallDriver for ShiftRegisterDriver<'_, S, BITS> {
    fn command(
        &self,
        command_number: usize,
        r2: usize,
        _r3: usize,
        _process_id: ProcessId,
    ) -> CommandReturn {
        match command_number {
            0 => CommandReturn::success(),

            1 => {
                if BITS > usize::BITS as usize
                    || (BITS < usize::BITS as usize && r2 >= (1usize << BITS))
                {
                    return CommandReturn::failure(ErrorCode::SIZE);
                }
                self.shift_register.write(r2);
                CommandReturn::success()
            }

            2 => CommandReturn::success_u32(BITS as u32),

            _ => CommandReturn::failure(ErrorCode::NOSUPPORT),
        }
    }

    fn allocate_grant(&self, _process_id: ProcessId) -> Result<(), Error> {
        Ok(())
    }
}
