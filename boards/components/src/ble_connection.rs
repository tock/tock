// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Component for a BLE link layer connection manager.
//!
//! Builds the capsule that maintains a connection once one is accepted. The
//! board still has to say what the connection carries, by giving the manager a
//! data client, and has to point the advertising driver at it so that an
//! accepted connection is handed over.
//!
//! Usage
//! -----
//! ```rust
//! let conn = BleConnectionComponent::new(&base_peripherals.ble_radio)
//!     .finalize(ble_connection_component_static!(BleHw));
//! conn.set_data_client(l2cap);
//! conn.set_disconnect_client(ble_radio);
//! ble_radio.set_connection_client(conn);
//! ```

use capsules_extra::ble_connection::{ConnectionManager, MAX_PDU_LEN};
use core::mem::MaybeUninit;
use kernel::component::Component;
use kernel::hil::ble_connection::BleConnectionDriver;

#[macro_export]
macro_rules! ble_connection_component_static {
    ($B:ty $(,)?) => {{
        let manager =
            kernel::static_buf!(capsules_extra::ble_connection::ConnectionManager<'static, $B>);
        // Two: the payload awaiting acknowledgement, and the one behind it.
        let outstanding = kernel::static_buf!([u8; capsules_extra::ble_connection::MAX_PDU_LEN]);
        let next = kernel::static_buf!([u8; capsules_extra::ble_connection::MAX_PDU_LEN]);
        (manager, outstanding, next)
    }};
}

pub type BleConnectionComponentType<B> = ConnectionManager<'static, B>;

pub struct BleConnectionComponent<B: BleConnectionDriver<'static> + 'static> {
    radio: &'static B,
}

impl<B: BleConnectionDriver<'static> + 'static> BleConnectionComponent<B> {
    pub fn new(radio: &'static B) -> Self {
        BleConnectionComponent { radio }
    }
}

impl<B: BleConnectionDriver<'static> + 'static> Component for BleConnectionComponent<B> {
    type StaticInput = (
        &'static mut MaybeUninit<BleConnectionComponentType<B>>,
        &'static mut MaybeUninit<[u8; MAX_PDU_LEN]>,
        &'static mut MaybeUninit<[u8; MAX_PDU_LEN]>,
    );
    type Output = &'static BleConnectionComponentType<B>;

    fn finalize(self, static_buffer: Self::StaticInput) -> Self::Output {
        let outstanding = static_buffer.1.write([0; MAX_PDU_LEN]);
        let next = static_buffer.2.write([0; MAX_PDU_LEN]);
        let manager = static_buffer
            .0
            .write(ConnectionManager::new(self.radio, outstanding, next));

        manager.set_driver_client();
        manager
    }
}
