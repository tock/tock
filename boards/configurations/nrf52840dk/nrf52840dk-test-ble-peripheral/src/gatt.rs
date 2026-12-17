// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! The GATT service this board exposes, and the L2CAP and ATT handling to
//! reach it.
//!
//! One vendor service with one characteristic a central can read and write.
//! Everything is fixed: there is no attribute table to walk and no way for
//! anything else to contribute attributes. How Tock should model GATT in
//! general is an open question, so this answers only what the board needs.
//!
//! References are to the Bluetooth Core Specification, Vol 3, Parts A, F
//! and G.

use capsules_extra::ble_connection::DataClient;
use core::cell::Cell;

/// Vendor service, from the range reserved for non-SIG use.
const SERVICE_UUID: u16 = 0xFFF0;
/// The one characteristic in that service.
const CHARACTERISTIC_UUID: u16 = 0xFFF1;

const SERVICE_HANDLE: u16 = 0x0001;
const CHARACTERISTIC_HANDLE: u16 = 0x0002;
const VALUE_HANDLE: u16 = 0x0003;
const LAST_HANDLE: u16 = VALUE_HANDLE;

/// Readable and writable, with a response.
const PROPERTIES: u8 = 0x02 | 0x08;

/// Longest value the characteristic holds, kept inside one ATT payload.
const VALUE_MAX: usize = 20;
const VALUE_INITIAL: [u8; 4] = [0xDE, 0xAD, 0xBE, 0xEF];

/// Fixed channel of the attribute protocol.
const CID_ATT: u16 = 0x0004;
/// A length and a channel identifier.
const L2CAP_HEADER_LEN: usize = 4;

/// The only MTU offered, chosen so an ATT PDU and its L2CAP header fit in one
/// link layer packet and never need fragmenting.
const ATT_MTU: u16 = 23;

const ERROR_RSP: u8 = 0x01;
const EXCHANGE_MTU_REQ: u8 = 0x02;
const EXCHANGE_MTU_RSP: u8 = 0x03;
const FIND_INFORMATION_REQ: u8 = 0x04;
const READ_BY_TYPE_REQ: u8 = 0x08;
const READ_BY_TYPE_RSP: u8 = 0x09;
const READ_REQ: u8 = 0x0A;
const READ_RSP: u8 = 0x0B;
const READ_BY_GROUP_TYPE_REQ: u8 = 0x10;
const READ_BY_GROUP_TYPE_RSP: u8 = 0x11;
const WRITE_REQ: u8 = 0x12;
const WRITE_RSP: u8 = 0x13;
const WRITE_CMD: u8 = 0x52;

const GATT_PRIMARY_SERVICE: u16 = 0x2800;
const GATT_CHARACTERISTIC: u16 = 0x2803;

const ERR_INVALID_HANDLE: u8 = 0x01;
const ERR_WRITE_NOT_PERMITTED: u8 = 0x03;
const ERR_REQUEST_NOT_SUPPORTED: u8 = 0x06;
const ERR_ATTRIBUTE_NOT_FOUND: u8 = 0x0A;
const ERR_INVALID_VALUE_LENGTH: u8 = 0x0D;

/// Smallest response this builds, an error; also the smallest useful reply.
const MIN_RESPONSE_LEN: usize = 9;

pub struct GattServer {
    value: Cell<[u8; VALUE_MAX]>,
    value_len: Cell<usize>,
}

impl GattServer {
    pub fn new() -> Self {
        let mut value = [0; VALUE_MAX];
        value[..VALUE_INITIAL.len()].copy_from_slice(&VALUE_INITIAL);
        GattServer {
            value: Cell::new(value),
            value_len: Cell::new(VALUE_INITIAL.len()),
        }
    }

    /// Answer one ATT request, returning the length written to `out`.
    fn att_request(&self, req: &[u8], out: &mut [u8]) -> Option<usize> {
        let &opcode = req.first()?;
        let limit = out.len().min(ATT_MTU as usize);
        if limit < MIN_RESPONSE_LEN {
            return None;
        }
        let out = &mut out[..limit];

        Some(match opcode {
            EXCHANGE_MTU_REQ => {
                out[0] = EXCHANGE_MTU_RSP;
                out[1..3].copy_from_slice(&ATT_MTU.to_le_bytes());
                3
            }
            READ_BY_GROUP_TYPE_REQ => discover_service(req, out),
            READ_BY_TYPE_REQ => discover_characteristic(req, out),
            READ_REQ => self.read(req, out),
            WRITE_REQ => match self.apply_write(req) {
                Ok(()) => {
                    out[0] = WRITE_RSP;
                    1
                }
                Err(error) => write_error(out, WRITE_REQ, handle_of(req), error),
            },
            // A command is unacknowledged: apply it and say nothing.
            WRITE_CMD => {
                let _ = self.apply_write(req);
                return None;
            }
            // No descriptors are exposed, so there is never anything to find.
            // Saying so ends the client's discovery.
            FIND_INFORMATION_REQ => {
                write_error(out, opcode, handle_of(req), ERR_ATTRIBUTE_NOT_FOUND)
            }
            other => write_error(out, other, handle_of(req), ERR_REQUEST_NOT_SUPPORTED),
        })
    }

    fn read(&self, req: &[u8], out: &mut [u8]) -> usize {
        if req.len() < 3 {
            return write_error(out, READ_REQ, 0, ERR_INVALID_HANDLE);
        }
        let handle = handle_of(req);
        out[0] = READ_RSP;
        match handle {
            SERVICE_HANDLE => {
                out[1..3].copy_from_slice(&SERVICE_UUID.to_le_bytes());
                3
            }
            CHARACTERISTIC_HANDLE => {
                out[1] = PROPERTIES;
                out[2..4].copy_from_slice(&VALUE_HANDLE.to_le_bytes());
                out[4..6].copy_from_slice(&CHARACTERISTIC_UUID.to_le_bytes());
                6
            }
            VALUE_HANDLE => {
                let n = self.value_len.get().min(out.len() - 1);
                out[1..1 + n].copy_from_slice(&self.value.get()[..n]);
                1 + n
            }
            _ => write_error(out, READ_REQ, handle, ERR_INVALID_HANDLE),
        }
    }

    fn apply_write(&self, req: &[u8]) -> Result<(), u8> {
        if req.len() < 3 {
            return Err(ERR_INVALID_HANDLE);
        }
        let handle = handle_of(req);
        if handle != VALUE_HANDLE {
            // Declarations describe the table and are never writable.
            return Err(if handle <= LAST_HANDLE {
                ERR_WRITE_NOT_PERMITTED
            } else {
                ERR_INVALID_HANDLE
            });
        }
        let new = &req[3..];
        if new.len() > VALUE_MAX {
            return Err(ERR_INVALID_VALUE_LENGTH);
        }
        let mut value = [0; VALUE_MAX];
        value[..new.len()].copy_from_slice(new);
        self.value.set(value);
        self.value_len.set(new.len());
        Ok(())
    }
}

/// Service discovery. One service, so either it is in range or discovery ends.
fn discover_service(req: &[u8], out: &mut [u8]) -> usize {
    let Some((start, end, kind)) = typed_range(req) else {
        return write_error(out, READ_BY_GROUP_TYPE_REQ, 0, ERR_INVALID_HANDLE);
    };
    if kind != GATT_PRIMARY_SERVICE || !(start..=end).contains(&SERVICE_HANDLE) {
        return write_error(out, READ_BY_GROUP_TYPE_REQ, start, ERR_ATTRIBUTE_NOT_FOUND);
    }
    out[0] = READ_BY_GROUP_TYPE_RSP;
    out[1] = 6;
    out[2..4].copy_from_slice(&SERVICE_HANDLE.to_le_bytes());
    out[4..6].copy_from_slice(&LAST_HANDLE.to_le_bytes());
    out[6..8].copy_from_slice(&SERVICE_UUID.to_le_bytes());
    8
}

/// Characteristic discovery, likewise.
fn discover_characteristic(req: &[u8], out: &mut [u8]) -> usize {
    let Some((start, end, kind)) = typed_range(req) else {
        return write_error(out, READ_BY_TYPE_REQ, 0, ERR_INVALID_HANDLE);
    };
    if kind != GATT_CHARACTERISTIC || !(start..=end).contains(&CHARACTERISTIC_HANDLE) {
        return write_error(out, READ_BY_TYPE_REQ, start, ERR_ATTRIBUTE_NOT_FOUND);
    }
    out[0] = READ_BY_TYPE_RSP;
    out[1] = 7;
    out[2..4].copy_from_slice(&CHARACTERISTIC_HANDLE.to_le_bytes());
    out[4] = PROPERTIES;
    out[5..7].copy_from_slice(&VALUE_HANDLE.to_le_bytes());
    out[7..9].copy_from_slice(&CHARACTERISTIC_UUID.to_le_bytes());
    9
}

/// The handle a request names, or zero if it is too short to name one.
fn handle_of(req: &[u8]) -> u16 {
    if req.len() < 3 {
        0
    } else {
        u16::from_le_bytes([req[1], req[2]])
    }
}

/// Parse a request of the form opcode, start handle, end handle, 16-bit type.
fn typed_range(req: &[u8]) -> Option<(u16, u16, u16)> {
    if req.len() < 7 {
        return None;
    }
    Some((
        u16::from_le_bytes([req[1], req[2]]),
        u16::from_le_bytes([req[3], req[4]]),
        u16::from_le_bytes([req[5], req[6]]),
    ))
}

fn write_error(out: &mut [u8], opcode: u8, handle: u16, error: u8) -> usize {
    out[0] = ERROR_RSP;
    out[1] = opcode;
    out[2..4].copy_from_slice(&handle.to_le_bytes());
    out[4] = error;
    5
}

impl DataClient for GattServer {
    fn data_received(&self, frame: &[u8], out: &mut [u8]) -> Option<usize> {
        if frame.len() < L2CAP_HEADER_LEN || out.len() <= L2CAP_HEADER_LEN {
            return None;
        }
        let length = usize::from(u16::from_le_bytes([frame[0], frame[1]]));
        let cid = u16::from_le_bytes([frame[2], frame[3]]);
        if cid != CID_ATT {
            return None;
        }
        // Trust the shorter of the declared length and what actually arrived.
        // A frame claiming more than it carries would otherwise hand the
        // request stale bytes from past its end, which a write would store.
        let end = (L2CAP_HEADER_LEN + length).min(frame.len());

        let n = self.att_request(&frame[L2CAP_HEADER_LEN..end], &mut out[L2CAP_HEADER_LEN..])?;
        out[0..2].copy_from_slice(&(n as u16).to_le_bytes());
        out[2..4].copy_from_slice(&CID_ATT.to_le_bytes());
        Some(L2CAP_HEADER_LEN + n)
    }

    fn connection_reset(&self) {
        // The characteristic value is board state and outlives a connection,
        // and the MTU is never negotiated away from the default.
    }
}
