// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use core::cell::Cell;
use core::cmp;
use kernel::ErrorCode;
use kernel::utilities::cells::MapCell;
use kernel::utilities::leasable_buffer::SubSliceMut;

use kernel::hil;
use kernel::hil::spi::{self, ClockPhase, ClockPolarity, SpiMasterClient};
use kernel::platform::chip::ClockInterface;
use kernel::utilities::StaticRef;
use kernel::utilities::cells::OptionalCell;
use tock_registers_v0::interfaces::{ReadWriteable, Readable, Writeable};
use tock_registers_v0::registers::{ReadOnly, ReadWrite};
use tock_registers_v0::{register_bitfields, register_structs};

use crate::clocks::Stm32wl5xClocks;
use crate::clocks::phclk;

const SPI_READ_IN_PROGRESS: u8 = 0b001;
const SPI_WRITE_IN_PROGRESS: u8 = 0b010;
const SPI_IN_PROGRESS: u8 = 0b100;
const SPI_IDLE: u8 = 0b000;

register_structs! {
    /// Serial peripheral interface
    SpiRegisters {
        /// control register 1
        (0x000 => cr1: ReadWrite<u32, CR1::Register>),
        /// control register 2
        (0x004 => cr2: ReadWrite<u32, CR2::Register>),
        /// status register
        (0x008 => sr: ReadWrite<u32, SR::Register>),
        /// data register
        (0x00C => dr: ReadWrite<u8, DR::Register>),
        (0x00D => _implicit_padding0),
        /// CRC polynomial register
        (0x010 => crcpr: ReadWrite<u32, CRCPR::Register>),
        /// RX CRC register
        (0x014 => rxcrcr: ReadOnly<u32, RXCRCR::Register>),
        /// TX CRC register
        (0x018 => txcrcr: ReadOnly<u32, TXCRCR::Register>),
        /// I2S configuration register
        (0x01C => i2scfgr: ReadWrite<u32, I2SCFGR::Register>),
        /// I2S prescaler register
        (0x020 => i2spr: ReadWrite<u32, I2SPR::Register>),
        (0x024 => @END),
    }
}

register_bitfields![u8,
    DR [
        /// 8-bit data register
        DR OFFSET(0) NUMBITS(8) []
    ]
];

register_bitfields![u32,
    CR1 [
        /// Bidirectional data mode enable
        BIDIMODE OFFSET(15) NUMBITS(1) [],
        /// Output enable in bidirectional mode
        BIDIOE OFFSET(14) NUMBITS(1) [],
        /// Hardware CRC calculation enable
        CRCEN OFFSET(13) NUMBITS(1) [],
        /// CRC transfer next
        CRCNEXT OFFSET(12) NUMBITS(1) [],
        /// CRC length
        CRCL OFFSET(11) NUMBITS(1) [],
        /// Receive only
        RXONLY OFFSET(10) NUMBITS(1) [],
        /// Software slave management
        SSM OFFSET(9) NUMBITS(1) [],
        /// Internal slave select
        SSI OFFSET(8) NUMBITS(1) [],
        /// Frame format
        LSBFIRST OFFSET(7) NUMBITS(1) [],
        /// SPI enable
        SPE OFFSET(6) NUMBITS(1) [],
        /// Baud rate control
        BR OFFSET(3) NUMBITS(3) [],
        /// Master selection
        MSTR OFFSET(2) NUMBITS(1) [],
        /// Clock polarity
        CPOL OFFSET(1) NUMBITS(1) [],
        /// Clock phase
        CPHA OFFSET(0) NUMBITS(1) []
    ],
    CR2 [
        /// Last DMA transfer for transmission
        LDMA_TX OFFSET(14) NUMBITS(1) [],
        /// Last DMA transfer for reception
        LDMA_RX OFFSET(13) NUMBITS(1) [],
        /// FIFO reception threshold
        FRXTH OFFSET(12) NUMBITS(1) [],
        /// Data size
        DS OFFSET(8) NUMBITS(4) [],
        /// Tx buffer empty interrupt enable
        TXEIE OFFSET(7) NUMBITS(1) [],
        /// RX buffer not empty interrupt enable
        RXNEIE OFFSET(6) NUMBITS(1) [],
        /// Error interrupt enable
        ERRIE OFFSET(5) NUMBITS(1) [],
        /// Frame format
        FRF OFFSET(4) NUMBITS(1) [],
        /// NSS pulse management
        NSS OFFSET(3) NUMBITS(1) [],
        /// SS output enable
        SSOE OFFSET(2) NUMBITS(1) [],
        /// Tx buffer DMA enable
        TXDMAEN OFFSET(1) NUMBITS(1) [],
        /// Rx buffer DMA enable
        RXDMAEN OFFSET(0) NUMBITS(1) []
    ],
    SR [
        /// FIFO transmission level
        FTLVL OFFSET(11) NUMBITS(2) [],
        /// FIFO reception level
        FRLVL OFFSET(9) NUMBITS(2) [],
        /// TI frame format error
        FRE OFFSET(8) NUMBITS(1) [],
        /// Busy flag
        BSY OFFSET(7) NUMBITS(1) [],
        /// Overrun flag
        OVR OFFSET(6) NUMBITS(1) [],
        /// Mode fault
        MODF OFFSET(5) NUMBITS(1) [],
        /// CRC error flag
        CRCERR OFFSET(4) NUMBITS(1) [],
        /// Underrun flag
        UDR OFFSET(3) NUMBITS(1) [],
        /// Channel side
        CHSIDE OFFSET(2) NUMBITS(1) [],
        /// Transmit buffer empty
        TXE OFFSET(1) NUMBITS(1) [],
        /// Receive buffer not empty
        RXNE OFFSET(0) NUMBITS(1) []
    ],
    CRCPR [
        /// CRC polynomial register
        CRCPOLY OFFSET(0) NUMBITS(16) []
    ],
    RXCRCR [
        /// Rx CRC register
        RXCRC OFFSET(0) NUMBITS(16) []
    ],
    TXCRCR [
        /// Tx CRC register
        TXCRC OFFSET(0) NUMBITS(16) []
    ],
    I2SCFGR [
        /// I2S mode selection
        I2SMOD OFFSET(11) NUMBITS(1) [],
        /// I2S Enable
        I2SE OFFSET(10) NUMBITS(1) [],
        /// I2S configuration mode
        I2SCFG OFFSET(8) NUMBITS(2) [],
        /// PCM frame synchronization
        PCMSYNC OFFSET(7) NUMBITS(1) [],
        /// I2S standard selection
        I2SSTD OFFSET(4) NUMBITS(2) [],
        /// Steady state clock polarity
        CKPOL OFFSET(3) NUMBITS(1) [],
        /// Data length to be transferred
        DATLEN OFFSET(1) NUMBITS(2) [],
        /// Channel length (number of bits per audio channel)
        CHLEN OFFSET(0) NUMBITS(1) []
    ],
    I2SPR [
        /// Master clock output enable
        MCKOE OFFSET(9) NUMBITS(1) [],
        /// Odd factor for the prescaler
        ODD OFFSET(8) NUMBITS(1) [],
        /// I2S Linear prescaler
        I2SDIV OFFSET(0) NUMBITS(8) []
    ]
];

const SPI1_BASE: StaticRef<SpiRegisters> =
    unsafe { StaticRef::new(0x4001_3000 as *const SpiRegisters) };

const SPI2S2_BASE: StaticRef<SpiRegisters> =
    unsafe { StaticRef::new(0x4000_3800 as *const SpiRegisters) };

const SUBGHZSPI: StaticRef<SpiRegisters> =
    unsafe { StaticRef::new(0x5801_0000 as *const SpiRegisters) };

pub struct Spi<'a> {
    registers: StaticRef<SpiRegisters>,
    clock: SpiClock<'a>,

    // SPI slave support not yet implemented
    master_client: OptionalCell<&'a dyn hil::spi::SpiMasterClient>,

    active_slave: OptionalCell<spi::cs::ChipSelectPolar<'a, crate::gpio::Pin<'a>>>,

    tx_buffer: MapCell<SubSliceMut<'static, u8>>,
    tx_position: Cell<usize>,

    rx_buffer: MapCell<SubSliceMut<'static, u8>>,
    rx_position: Cell<usize>,
    len: Cell<usize>,

    transfers: Cell<u8>,

    active_after: Cell<bool>,
    nss: OptionalCell<&'a crate::pwr::Pwr>,
}

impl<'a> Spi<'a> {
    fn new(base_addr: StaticRef<SpiRegisters>, clock: SpiClock<'a>) -> Self {
        Self {
            registers: base_addr,
            clock,

            master_client: OptionalCell::empty(),
            active_slave: OptionalCell::empty(),

            tx_buffer: MapCell::empty(),
            tx_position: Cell::new(0),

            rx_buffer: MapCell::empty(),
            rx_position: Cell::new(0),

            len: Cell::new(0),

            transfers: Cell::new(SPI_IDLE),

            active_after: Cell::new(false),

            nss: OptionalCell::empty(),
        }
    }

    pub fn new_spi1(rcc: &'a dyn Stm32wl5xClocks) -> Self {
        Self::new(
            SPI1_BASE,
            SpiClock(phclk::PeripheralClock::new(
                phclk::PeripheralClockType::APB2(phclk::PCLK2::SPI1),
                rcc,
            )),
        )
    }

    pub fn new_spi2s2(rcc: &'a dyn Stm32wl5xClocks) -> Self {
        Self::new(
            SPI2S2_BASE,
            SpiClock(phclk::PeripheralClock::new(
                phclk::PeripheralClockType::APB1(phclk::PCLK1::SPI2S2),
                rcc,
            )),
        )
    }

    pub fn new_subghzspi(rcc: &'a dyn Stm32wl5xClocks) -> Self {
        Self::new(
            SUBGHZSPI,
            SpiClock(phclk::PeripheralClock::new(
                phclk::PeripheralClockType::APB3(phclk::PCLK3::SUBGHZSPI),
                rcc,
            )),
        )
    }

    pub fn is_enabled_clock(&self) -> bool {
        self.clock.is_enabled()
    }

    pub fn enable_clock(&self) {
        self.clock.enable();
    }

    pub fn set_nss(&self, nss: &'a crate::pwr::Pwr) {
        self.nss.replace(nss);
    }

    pub fn disable_clock(&self) {
        self.clock.disable();
    }

    pub fn handle_interrupt(&self) {
        if self.registers.sr.is_set(SR::TXE) {
            // kernel::debug!("spi TXE interrupt");
            if self.tx_buffer.is_some() && self.tx_position.get() < self.len.get() {
                self.tx_buffer.map(|buf| {
                    self.registers
                        .dr
                        .write(DR::DR.val(buf[self.tx_position.get()]));
                    self.tx_position.set(self.tx_position.get() + 1);
                });
            } else {
                self.registers.cr2.modify(CR2::TXEIE::CLEAR);
                self.transfers
                    .set(self.transfers.get() & !SPI_WRITE_IN_PROGRESS);
            }
        }

        if self.registers.sr.is_set(SR::RXNE) {
            while self.registers.sr.read(SR::FRLVL) > 0 {
                let byte = self.registers.dr.read(DR::DR);
                if self.rx_buffer.is_some() && self.rx_position.get() < self.len.get() {
                    self.rx_buffer.map(|buf| {
                        buf[self.rx_position.get()] = byte;
                    });
                }
                self.rx_position.set(self.rx_position.get() + 1);
            }

            if self.rx_position.get() >= self.len.get() {
                self.transfers
                    .set(self.transfers.get() & !SPI_READ_IN_PROGRESS);
            }
        }

        if self.transfers.get() == SPI_IN_PROGRESS {
            // we release the line and put the SPI in IDLE as the client might
            // initiate another SPI transfer right away
            if !self.active_after.get() {
                self.nss.map(|nss| {
                    nss.set_nss();
                });
                self.active_slave.map(|p| {
                    p.deactivate();
                });
            }
            self.transfers.set(SPI_IDLE);
            self.master_client.map(|client| {
                self.tx_buffer.take().map(|buf| {
                    client.read_write_done(buf, self.rx_buffer.take(), Ok(self.len.get()))
                })
            });
            self.transfers.set(SPI_IDLE);
        }
    }

    fn set_cr<F>(&self, f: F)
    where
        F: FnOnce(),
    {
        self.registers.cr1.modify(CR1::SPE::CLEAR);
        f();
        self.registers.cr1.modify(CR1::SPE::SET);
    }

    // IdleLow  = CPOL = 0
    // IdleHigh = CPOL = 1
    fn set_polarity(&self, polarity: ClockPolarity) {
        self.set_cr(|| match polarity {
            ClockPolarity::IdleLow => self.registers.cr1.modify(CR1::CPOL::CLEAR),
            ClockPolarity::IdleHigh => self.registers.cr1.modify(CR1::CPOL::SET),
        });
    }

    fn get_polarity(&self) -> ClockPolarity {
        if !self.registers.cr1.is_set(CR1::CPOL) {
            ClockPolarity::IdleLow
        } else {
            ClockPolarity::IdleHigh
        }
    }

    // SampleLeading  = CPHA = 0
    // SampleTrailing = CPHA = 1
    fn set_phase(&self, phase: ClockPhase) {
        self.set_cr(|| match phase {
            ClockPhase::SampleLeading => self.registers.cr1.modify(CR1::CPHA::CLEAR),
            ClockPhase::SampleTrailing => self.registers.cr1.modify(CR1::CPHA::SET),
        });
    }

    fn get_phase(&self) -> ClockPhase {
        if !self.registers.cr1.is_set(CR1::CPHA) {
            ClockPhase::SampleLeading
        } else {
            ClockPhase::SampleTrailing
        }
    }

    fn read_write_bytes(
        &self,
        write_buffer: SubSliceMut<'static, u8>,
        read_buffer: Option<SubSliceMut<'static, u8>>,
    ) -> Result<
        (),
        (
            ErrorCode,
            SubSliceMut<'static, u8>,
            Option<SubSliceMut<'static, u8>>,
        ),
    > {
        if self.transfers.get() == 0 {
            self.registers.cr2.modify(CR2::RXNEIE::CLEAR);
            self.nss.map(|nss| {
                nss.clear_nss();
            });
            self.active_slave.map(|p| {
                p.activate();
            });

            self.transfers.set(self.transfers.get() | SPI_IN_PROGRESS);

            let mut count: usize = write_buffer.len();
            read_buffer
                .as_ref()
                .map(|buf| count = cmp::min(count, buf.len()));

            self.transfers
                .set(self.transfers.get() | SPI_WRITE_IN_PROGRESS);

            if read_buffer.is_some() {
                self.transfers
                    .set(self.transfers.get() | SPI_READ_IN_PROGRESS);
            }

            self.rx_position.set(0);

            read_buffer.map(|buf| {
                self.rx_buffer.replace(buf);
                self.len.set(count);
            });

            self.registers.cr2.modify(CR2::RXNEIE::SET);

            self.tx_buffer.replace(write_buffer);
            self.len.set(count);
            self.tx_position.set(0);
            self.registers.cr2.modify(CR2::TXEIE::SET);

            Ok(())
        } else {
            Err((ErrorCode::BUSY, write_buffer, read_buffer))
        }
    }
}

impl<'a> spi::SpiMaster<'a> for Spi<'a> {
    type ChipSelect = spi::cs::ChipSelectPolar<'a, crate::gpio::Pin<'a>>;

    fn set_client(&self, client: &'a dyn SpiMasterClient) {
        self.master_client.set(client);
    }

    fn init(&self) -> Result<(), ErrorCode> {
        // enable error interrupt (used only for debugging)
        // self.registers.cr2.modify(CR2::ERRIE::SET);

        // Set 8 bit mode
        // Set FIFO level at 1/4
        self.registers
            .cr2
            .modify(CR2::DS.val(0b0111) + CR2::FRXTH::SET);

        // 2 line unidirectional mode
        // Select as master
        // Software slave management
        // Enable
        self.registers.cr1.modify(
            CR1::BIDIMODE::CLEAR + CR1::MSTR::SET + CR1::SSM::SET + CR1::SSI::SET + CR1::SPE::SET,
        );
        Ok(())
    }

    fn is_busy(&self) -> bool {
        self.registers.sr.is_set(SR::BSY)
    }

    fn read_write_bytes(
        &self,
        write_buffer: SubSliceMut<'static, u8>,
        read_buffer: Option<SubSliceMut<'static, u8>>,
    ) -> Result<
        (),
        (
            ErrorCode,
            SubSliceMut<'static, u8>,
            Option<SubSliceMut<'static, u8>>,
        ),
    > {
        // If busy, don't start
        if self.is_busy() {
            return Err((ErrorCode::BUSY, write_buffer, read_buffer));
        }

        if let Err((err, write_buffer, read_buffer)) =
            self.read_write_bytes(write_buffer, read_buffer)
        {
            Err((err, write_buffer, read_buffer))
        } else {
            Ok(())
        }
    }

    /// Set the highest rate that does not exceed `rate`, or the lowest rate
    /// supported if `rate` is below it. Returns the actual rate.
    fn set_rate(&self, rate: u32) -> Result<u32, ErrorCode> {
        let clock = self.clock.0.get_frequency();
        // The rate is the peripheral clock divided by 2^(BR + 1).
        let br = (0..7).find(|br| clock >> (br + 1) <= rate).unwrap_or(7);
        self.set_cr(|| {
            self.registers.cr1.modify(CR1::BR.val(br));
        });

        Ok(clock >> (br + 1))
    }

    fn get_rate(&self) -> u32 {
        self.clock.0.get_frequency() >> (self.registers.cr1.read(CR1::BR) + 1)
    }

    fn set_polarity(&self, polarity: ClockPolarity) -> Result<(), ErrorCode> {
        self.set_polarity(polarity);
        Ok(())
    }

    fn get_polarity(&self) -> ClockPolarity {
        self.get_polarity()
    }

    fn set_phase(&self, phase: ClockPhase) -> Result<(), ErrorCode> {
        self.set_phase(phase);
        Ok(())
    }

    fn get_phase(&self) -> ClockPhase {
        self.get_phase()
    }

    fn hold_low(&self) {
        self.active_after.set(true);
    }

    fn release_low(&self) {
        self.active_after.set(false);
    }

    fn specify_chip_select(&self, cs: Self::ChipSelect) -> Result<(), ErrorCode> {
        self.active_slave.set(cs);
        Ok(())
    }
}

struct SpiClock<'a>(phclk::PeripheralClock<'a>);

impl ClockInterface for SpiClock<'_> {
    fn is_enabled(&self) -> bool {
        self.0.is_enabled()
    }

    fn enable(&self) {
        self.0.enable();
    }

    fn disable(&self) {
        self.0.disable();
    }
}
