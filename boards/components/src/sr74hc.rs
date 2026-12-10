// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Component for the 74HC595 shift register.
//!
//! Usage
//! -----
//! ```rust
//! let sr = components::sr74hc::Sr74HCComponent::new(
//!     latch,
//!     clock,
//!     data,
//! )
//! .finalize(components::sr74hc_component_static!(
//!     GpioHw
//! ));
//! ```

use core::mem::MaybeUninit;
use kernel::component::Component;
use kernel::hil::gpio::{Configure, Output};

use capsules_extra::sr74hc::Sr74HC;

#[macro_export]
macro_rules! sr74hc_component_static {
    ($P:ty $(,)?) => {{
        let shift_register = kernel::static_buf!(capsules_extra::sr74hc::Sr74HC<$P>);
        shift_register
    }};
}

pub struct Sr74HCComponent<P: 'static + Configure + Output> {
    latch: P,
    clock: P,
    data: P,
}

impl<P: 'static + Configure + Output> Sr74HCComponent<P> {
    pub fn new(latch: P, clock: P, data: P) -> Self {
        Self { latch, clock, data }
    }
}

impl<P: 'static + Configure + Output> Component for Sr74HCComponent<P> {
    type StaticInput = &'static mut MaybeUninit<Sr74HC<P>>;

    type Output = &'static Sr74HC<P>;

    fn finalize(self, static_buffer: Self::StaticInput) -> Self::Output {
        let shift_register = static_buffer.write(Sr74HC::new(self.latch, self.clock, self.data));

        shift_register
    }
}
