// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Hardware Interface Layer (HIL) for connection-oriented Bluetooth Low Energy.
//!
//! _Experimental: This HIL is a work-in-progress and will likely
//! eventually be merged with [`ble_advertising`](super::ble_advertising)_.
//!
//! A controller interface for directly programmable 2.4 GHz radios,
//! on which the BLE link layer runs in software. Radios that provide
//! a higher-level interface, such as the HCI protocol, should instead
//! use the \[TODO: still no HIL for HCI\] interface directly.

use crate::ErrorCode;
use crate::hil::ble_advertising::RadioChannel;
use crate::hil::time::{Ticks, Time};

/// Parameters of a BLE connection, as carried in the `LLData` field of a
/// `CONNECT_IND` PDU.
///
/// Notably different from the specification[^spec], fields containing
/// durations are encoded in microseconds or milliseconds rather than
/// in the specification's 1.25 ms and 10 ms units.
///
/// [^spec]: Bluetooth Core Specification, Vol 6, Part B, 2.3.3.1.
#[derive(Copy, Clone, Debug)]
pub struct ConnectionParams {
    /// Access address for the connection, chosen by the initiator.
    pub access_address: u32,
    /// Initial value for the 24-bit CRC.
    pub crc_init: u32,
    /// Bitmap of usable data channels: bit `n` set means channel `n` is used.
    ///
    /// Only the low 37 bits are meaningful.
    pub channel_map: u64,
    /// Increment used by channel selection algorithm #1, in the range 5..=16.
    pub hop_increment: u8,
    /// Time between the start of consecutive connection events, in microseconds.
    pub conn_interval_us: u32,
    /// Number of connection events the peripheral may skip.
    pub slave_latency: u16,
    /// Time without a successful exchange after which the link is considered
    /// lost, in milliseconds.
    pub supervision_timeout_ms: u32,
    /// Width of the transmit window for the first connection event, in
    /// microseconds.
    pub win_size_us: u32,
    /// Offset from the end of the transmit window delay to the start of the
    /// transmit window, in microseconds.
    pub win_offset_us: u32,
}

/// A wrapper type for the outstanding and next PDU to send in a
/// connection event.
pub struct TxBuffers {
    /// Transmitted in the previous connection event, and to be
    /// retransmitted until the central acknowledges it.
    ///
    /// Holds an empty PDU when the client has nothing outstanding.
    pub outstanding: &'static mut [u8],
    /// Transmitted as soon as `outstanding` is acknowledged.
    ///
    /// Holds an empty PDU when the client has nothing further to send.
    pub next: &'static mut [u8],
}

/// Bluetooth Low Energy connection driver for low-level radio hardware.
///
/// Radios implement this driver trait to allow clients to configure
/// and then follow a channel hopping, timed connection event sequence
/// with a BLE central. Broadly, clients call
/// [Self::connection_configure] after a `CONNECT_IND` is received on
/// an advertising channel from a central to set the MAC-layer access
/// address and CRC for the connection and initialize the connection
/// timer. Then, before each connection event, the client calls
/// [Self::connection_event_start] with appropriate PDUs, the channel,
/// and start time for the next connection event.
///
/// Implementors of this driver are responsible for timing within a
/// connection event, as well as setting the MAC-layer information and
/// CRC, while clients are responsible for the channel hopping
/// sequence and tracking the timing between connection events.
///
/// The [`Time`] supertrait provides the clock that connection events
/// are scheduled against: a client computes an absolute time from
/// [`Time::now`] and passes it to
/// [`connection_event_start`](Self::connection_event_start).
/// Implementations should provide microsecond resolution. The clock
/// is not required to be running before
/// [`connection_configure`](BleConnectionDriver::connection_configure)
/// is called, so `now()` is only meaningful after that point.
pub trait BleConnectionDriver<'a>: Time {
    /// Prepare the radio for a connection.
    ///
    /// Applies the per-connection access address and CRC initial value and
    /// starts the clock read by [`Time::now`]. Must be called after a
    /// `CONNECT_IND` is received and before the first connection event.
    ///
    /// # Errors
    ///
    /// - `INVAL`: `params` describes a connection the driver cannot support.
    fn connection_configure(&self, params: &ConnectionParams) -> Result<(), ErrorCode>;

    /// Schedule the next connection event.
    ///
    /// The radio begins receiving on `channel` at `open_time` and
    /// replies one inter-frame space later with one of `buffers`:
    /// [TxBuffers::next] if the packet it has just received
    /// acknowledges the outstanding payload, and
    /// [TxBuffers::outstanding] otherwise. See [TxBuffers].
    ///
    /// On `Ok(())` the driver has taken ownership of `buffers` and
    /// [ConnectionEventClient::connection_event_done] will be called, both
    /// when the exchange succeeds and when the central is not heard. On an
    /// error `buffers` is returned to the caller.
    ///
    /// # Errors
    ///
    /// - `BUSY`: a connection event is already in progress.
    /// - `OFF`: [`connection_configure`](Self::connection_configure)
    ///   has not been called.
    ///
    /// # Timing & Interface
    ///
    /// The arguments to this method look possibly odd without
    /// considering the particularities of BLE intra-connect-event
    /// timing.
    ///
    /// A connection event _begins_ with the central sending its PDU
    /// to the peripheral, followed by exactly 150 us gap (T_IFS),
    /// followed by the peripheral sending its PDU. The central only
    /// acknowledges receipt of a PDU from the peripheral on the
    /// _next_ connection event. Until a peripheral has received an
    /// acknowledgement for a PDU it MUST continue sending it at each
    /// connection event.
    ///
    /// Therefore, the perpiheral must determine whether to repeat the
    /// same PDU in the current connection event or a new PDU within
    /// the 150 us span after receiving the central's PDU and before
    /// sending its own. This interface asks the client to provide
    /// both the outstanding and next PDU to allow the driver decide
    /// which to send as quickly as possible without necessitating
    /// superfluous interrupts and/or callbacks.
    fn connection_event_start(
        &self,
        channel: RadioChannel,
        buffers: TxBuffers,
        open_time: Self::Ticks,
    ) -> Result<(), (ErrorCode, TxBuffers)>;

    /// Set the client notified when a connection event completes.
    fn set_connection_event_client(&self, client: &'a dyn ConnectionEventClient<Self::Ticks>);
}

/// Handles completion of a connection event.
///
/// Generic over the driver's tick type, which is how the hardware-captured
/// anchor is reported in the same time base the client schedules against.
pub trait ConnectionEventClient<T: Ticks> {
    /// Called once per connection event, after both the reception and the
    /// reply have finished.
    ///
    /// - `rx` is the central's PDU. It is borrowed from the driver for the
    ///   duration of the call; the driver keeps ownership, because the radio
    ///   receives into the same buffer every event.
    /// - `buffers` are the ones passed to
    ///   [`BleConnectionDriver::connection_event_start`], returned for reuse.
    /// - `result` is `Ok(())` if a packet was received with a valid CRC, and
    ///   `Err(FAIL)` if the central was not heard or the packet was corrupt.
    /// - `anchor` is the time at which the central's access address was
    ///   detected. It is captured in hardware: a timestamp taken in software
    ///   would carry enough jitter to accumulate into a dropped link. Its value
    ///   is meaningless when `result` is an error.
    /// - `tx_acked` reports whether the central acknowledged the payload sent
    ///   in the *previous* connection event, per Bluetooth Core Specification,
    ///   Vol 6, Part B, Section 4.5.9. It is `false` both when the central
    ///   declined to acknowledge and when it was not heard at all; either way
    ///   the payload has to go out again.
    ///
    ///   It is also what tells the client which buffer was transmitted, and so
    ///   when to advance: on `true` the driver sent `next`, which becomes the
    ///   new `outstanding`, freeing the old one for whatever follows.
    fn connection_event_done(
        &self,
        rx: &[u8],
        buffers: TxBuffers,
        result: Result<(), ErrorCode>,
        anchor: T,
        tx_acked: bool,
    );
}

//
// ConnectionSetupClient and DisconnectClient allow advertising and
// connection-oriented capsules to pass responsibility to one another
// without directly depending on each other.
//

/// Receives connection parameters from whichever component accepted the
/// `CONNECT_IND`.
pub trait ConnectionSetupClient {
    /// A `CONNECT_IND` has been received and the connection described by
    /// `params` should be established.
    ///
    /// Called from the radio's interrupt context, promptly enough that the
    /// implementation may read [`Time::now`] itself to establish the reference
    /// point for the first connection event.
    fn connect_ind_received(&self, params: &ConnectionParams);
}

/// Reports that a connection has ended, so that advertising may resume.
pub trait DisconnectClient {
    /// The connection has terminated, either because the central sent
    /// `LL_TERMINATE_IND` or because the supervision timer expired.
    fn connection_lost(&self);
}
