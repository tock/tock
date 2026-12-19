// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

use core::cell::Cell;

use kernel::ErrorCode;
use kernel::hil::adc;
use kernel::hil::gpio;
use kernel::hil::sensors::{SoundPressure, SoundPressureClient};
use kernel::utilities::cells::{OptionalCell, TakeCell};

#[derive(Copy, Clone, PartialEq)]
enum State {
    Idle,
    ReadingSPL,
}

pub struct AdcMicrophone<'a, P: gpio::Pin> {
    adc: &'a dyn adc::AdcChannel<'a>,
    enable_pin: Option<&'a P>,
    spl_client: OptionalCell<&'a dyn SoundPressureClient>,
    spl_buffer: TakeCell<'a, [u16]>,
    spl_pos: Cell<usize>,
    state: Cell<State>,
}

impl<'a, P: gpio::Pin> AdcMicrophone<'a, P> {
    pub fn new(
        adc: &'a dyn adc::AdcChannel<'a>,
        enable_pin: Option<&'a P>,
        spl_buffer: &'a mut [u16],
    ) -> AdcMicrophone<'a, P> {
        enable_pin.map(|pin| pin.make_output());
        AdcMicrophone {
            adc,
            enable_pin,
            spl_client: OptionalCell::empty(),
            spl_buffer: TakeCell::new(spl_buffer),
            spl_pos: Cell::new(0),
            state: Cell::new(State::Idle),
        }
    }

    fn compute_spl(&self) -> u8 {
        self.spl_buffer.map_or(0, |buffer| {
            let avg = (buffer.iter().fold(0usize, |a, v| a + *v as usize) / buffer.len()) as u16;
            let max = buffer
                .iter()
                .map(|v| if *v > avg { v - avg } else { 0 })
                .fold(0, |a, v| if a > v { a } else { v });
            max_above_avg_to_spl(max)
        })
    }
}

impl<'a, P: gpio::Pin> SoundPressure<'a> for AdcMicrophone<'a, P> {
    fn read_sound_pressure(&self) -> Result<(), ErrorCode> {
        if self.state.get() == State::Idle {
            // self.enable_pin.map (|pin| pin.set ());
            self.state.set(State::ReadingSPL);
            self.spl_pos.set(0);
            let _ = self.adc.sample();
            Ok(())
        } else {
            Err(ErrorCode::BUSY)
        }
    }

    fn set_client(&self, client: &'a dyn SoundPressureClient) {
        self.spl_client.set(client);
    }

    fn enable(&self) -> Result<(), ErrorCode> {
        self.enable_pin.map(|pin| pin.set());
        Ok(())
    }

    fn disable(&self) -> Result<(), ErrorCode> {
        self.enable_pin.map(|pin| pin.clear());
        Ok(())
    }
}

impl<P: gpio::Pin> adc::Client for AdcMicrophone<'_, P> {
    fn sample_ready(&self, sample: u16) {
        if self.state.get() == State::ReadingSPL {
            if self.spl_buffer.map_or(false, |buffer| {
                if self.spl_pos.get() < buffer.len() {
                    buffer[self.spl_pos.get()] = sample;
                    self.spl_pos.set(self.spl_pos.get() + 1);
                }
                if self.spl_pos.get() < buffer.len() {
                    let _ = self.adc.sample();
                    false
                } else {
                    self.state.set(State::Idle);
                    true
                }
            }) {
                // self.enable_pin.map (|pin| pin.clear ());
                let spl = self.compute_spl();
                self.spl_client.map(|client| client.callback(Ok(()), spl));
            }
        }
    }
}

/// Given the max reading minus the average reading, returns the SPL.
// This calculation normally involves several floating-point operations,
// including a logarithm. Currently, logarithms are not provided by Rust's core
// library on no_std targets. This instead replicates the calculation using
// tables.
fn max_above_avg_to_spl(max_above_avg: u16) -> u8 {
    // For the first 13 values, the SPL value increases faster than
    // max_above_avg. We use a lookup table for this section.
    const SMALL: [u8; 13] = [0, 22, 28, 32, 34, 36, 38, 39, 40, 41, 42, 43, 44];
    if let Some(&spl) = SMALL.get(usize::from(max_above_avg)) {
        return spl;
    }

    // Past this, max_above_avg increases much faster than the SPL value. This
    // table contains every max_above_avg value at which the SPL increments.
    const INCREMENT_VALS: [u16; 74] = [
        15, 17, 19, 21, 24, 26, 29, 33, 37, 41, 46, 52, 58, 65, 73, 82, 92, 103, 116, 130, 146,
        164, 183, 206, 231, 259, 290, 326, 365, 410, 460, 516, 579, 649, 729, 818, 917, 1029, 1155,
        1295, 1453, 1631, 1830, 2053, 2303, 2584, 2899, 3253, 3650, 4095, 4595, 5155, 5784, 6490,
        7282, 8171, 9167, 10286, 11541, 12949, 14529, 16302, 18291, 20523, 23027, 25836, 28989,
        32526, 36495, 40948, 45944, 51550, 57840, 64897,
    ];
    // Scan to count how many SPL increments happen before max_above_avg.
    INCREMENT_VALS
        .iter()
        .take_while(|&&v| v <= max_above_avg)
        .count() as u8
        + 45
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies max_above_avg_to_spl is correct by comparing its output with
    /// the original float-point code for every possible input value.
    #[test]
    fn max_above_avg_to_spl_test() {
        for max_above_avg in 0..=u16::MAX {
            let mut conv = (max_above_avg as f32) / (((1 << 15) - 1) as f32) * 9_f32;
            conv = 20f32 * (conv / 0.00002f32).log10();
            let spl = conv as u8;
            assert_eq!(max_above_avg_to_spl(max_above_avg), spl);
        }
    }
}
