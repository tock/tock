// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Components for the BME280 Humidity, Pressure and Temperature Sensor.
//!
//! Usage
//! -----
//! ```rust
//!     let bme280 =
//!         Bme280Component::new(mux_i2c, 0x77, mux_alarm).finalize(components::bme280_component_static!(
//!             apollo3::stimer::STimer,
//!             apollo3::iom::Iom,
//!         ));
//!     let temperature = components::temperature::TemperatureComponent::new(
//!         board_kernel,
//!         capsules_extra::temperature::DRIVER_NUM,
//!         bme280,
//!     )
//!     .finalize(components::temperature_component_static!());
//!     let humidity = components::humidity::HumidityComponent::new(
//!         board_kernel,
//!         capsules_extra::humidity::DRIVER_NUM,
//!         bme280,
//!     )
//!     .finalize(components::humidity_component_static!());
//! ```

use capsules_core::virtualizers::virtual_alarm::{MuxAlarm, VirtualMuxAlarm};
use capsules_core::virtualizers::virtual_i2c::{I2CDevice, MuxI2C};
use capsules_extra::bme280::{BUFFER_SIZE, Bme280};
use core::mem::MaybeUninit;
use kernel::component::Component;
use kernel::hil::i2c;
use kernel::hil::i2c::I2CDevice as _;
use kernel::hil::time::Alarm;

// Setup static space for the objects.
#[macro_export]
macro_rules! bme280_component_static {
    ($A:ty, $I:ty $(,)?) => {{
        let i2c_device =
            kernel::static_buf!(capsules_core::virtualizers::virtual_i2c::I2CDevice<'static, $I>);
        let alarm = kernel::static_buf!(
            capsules_core::virtualizers::virtual_alarm::VirtualMuxAlarm<'static, $A>
        );
        let i2c_buffer = kernel::static_buf!([u8; capsules_extra::bme280::BUFFER_SIZE]);
        let bme280 = kernel::static_buf!(
            capsules_extra::bme280::Bme280<
                'static,
                capsules_core::virtualizers::virtual_alarm::VirtualMuxAlarm<'static, $A>,
                capsules_core::virtualizers::virtual_i2c::I2CDevice<$I>,
            >
        );

        (i2c_device, alarm, i2c_buffer, bme280)
    }};
}

pub type Bme280ComponentType<A, I> = capsules_extra::bme280::Bme280<'static, A, I>;

pub struct Bme280Component<A: 'static + Alarm<'static>, I: 'static + i2c::I2CMaster<'static>> {
    i2c_mux: &'static MuxI2C<'static, I>,
    i2c_address: u8,
    alarm_mux: &'static MuxAlarm<'static, A>,
}

impl<A: 'static + Alarm<'static>, I: 'static + i2c::I2CMaster<'static>> Bme280Component<A, I> {
    pub fn new(
        i2c: &'static MuxI2C<'static, I>,
        i2c_address: u8,
        alarm_mux: &'static MuxAlarm<'static, A>,
    ) -> Self {
        Bme280Component {
            i2c_mux: i2c,
            i2c_address,
            alarm_mux,
        }
    }
}

impl<A: 'static + Alarm<'static>, I: 'static + i2c::I2CMaster<'static>> Component
    for Bme280Component<A, I>
{
    type StaticInput = (
        &'static mut MaybeUninit<I2CDevice<'static, I>>,
        &'static mut MaybeUninit<VirtualMuxAlarm<'static, A>>,
        &'static mut MaybeUninit<[u8; BUFFER_SIZE]>,
        &'static mut MaybeUninit<
            Bme280<'static, VirtualMuxAlarm<'static, A>, I2CDevice<'static, I>>,
        >,
    );
    type Output = &'static Bme280<'static, VirtualMuxAlarm<'static, A>, I2CDevice<'static, I>>;

    fn finalize(self, s: Self::StaticInput) -> Self::Output {
        let bme280_i2c = s.0.write(I2CDevice::new(self.i2c_mux, self.i2c_address));
        let bme280_alarm = s.1.write(VirtualMuxAlarm::new(self.alarm_mux));
        bme280_alarm.setup();

        let i2c_buffer = s.2.write([0; BUFFER_SIZE]);

        let bme280 = s.3.write(Bme280::new(bme280_i2c, i2c_buffer, bme280_alarm));

        bme280_alarm.set_alarm_client(bme280);
        bme280_i2c.set_client(bme280);
        bme280.startup();
        bme280
    }
}
