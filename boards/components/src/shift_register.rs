// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Component for the shift register syscall driver.
//!
//! Usage
//! -----
//! ```rust,ignore
//! let shift_register =
//!     components::shift_register::ShiftRegisterComponent::new(sr)
//!     .finalize(components::shift_register_component_static!(
//!         Sr74HC<GpioHw>,
//!         8
//!     ));
//! ```

use capsules_extra::shift_register::ShiftRegisterDriver;
use core::mem::MaybeUninit;
use kernel::component::Component;
use kernel::hil::shift_register::ShiftRegister;

#[macro_export]
macro_rules! shift_register_component_static {
    ($S:ty, $BITS:expr) => {{ kernel::static_buf!(capsules_extra::shift_register::ShiftRegisterDriver<'static, $S, $BITS>) }};
}

pub struct ShiftRegisterComponent<S: 'static + ShiftRegister<BITS>, const BITS: usize> {
    shift_register: &'static S,
}

impl<S: 'static + ShiftRegister<BITS>, const BITS: usize> ShiftRegisterComponent<S, BITS> {
    pub fn new(shift_register: &'static S) -> Self {
        Self { shift_register }
    }
}

impl<S: 'static + ShiftRegister<BITS>, const BITS: usize> Component
    for ShiftRegisterComponent<S, BITS>
{
    type StaticInput = &'static mut MaybeUninit<ShiftRegisterDriver<'static, S, BITS>>;

    type Output = &'static ShiftRegisterDriver<'static, S, BITS>;

    fn finalize(self, static_buffer: Self::StaticInput) -> Self::Output {
        static_buffer.write(ShiftRegisterDriver::new(self.shift_register))
    }
}
