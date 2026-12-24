// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Core Local Interrupt Control peripheral driver.

use clic_registers::Interface as _;
use int_enable_registers::Interface as _;
use int_pend_registers::Interface as _;
use tock_registers_v0::{
    Mmio32, Mmio64, Read, RegisterArray, Write, register_bitfields, register_map,
};

register_map! {
    #![buses(Mmio32, Mmio64)]
    /// CLIC Hart Specific Region
    pub clic_registers {
        /// CLIC Interrupt Pending Registers
        0 => clicintip: int_pend_registers,
        /// CLIC Interrupt Enable Registers
        1024 => clicintie: int_enable_registers,
        /// CLIC Interrupt Configuration Registers
        2048 => clicintcfg: int_config_registers,
        /// CLIC Configuration Registers
        3072 => cliccfg: config_registers,
    }
}

register_map! {
    #![buses(Mmio32, Mmio64)]
    /// Interrupt Pending Registers
    int_pend_registers {
        0 => _: 3,
        /// Machine Software Interrupt
        3 => msip: intpend::Register { Read, Write },
        4 => _: 3,
        /// Machine Timer Interrupt
        7 => mtip: intpend::Register { Read, Write },
        8 => _: 3,
        /// Machine External Interrupt
        11 => meip: intpend::Register { Read, Write },
        /// CLIC Software Interrupt
        12 => csip: intpend::Register { Read, Write },
        13 => _: 3,
        /// Local Interrupt 0-127
        16 => localintpend: [intpend::Register; 128] { Read, Write },
        144 => _: 880,
    }
}

register_map! {
    #![buses(Mmio32, Mmio64)]
    /// Interrupt Enable Registers
    int_enable_registers {
        0 => _: 3,
        /// Machine Software Interrupt
        3 => msip: inten::Register { Read, Write },
        4 => _: 3,
        /// Machine Timer Interrupt
        7 => mtip: inten::Register { Read, Write },
        8 => _: 3,
        /// Machine External Interrupt
        11 => meip: inten::Register { Read, Write },
        /// CLIC Software Interrupt
        12 => csip: inten::Register { Read, Write },
        13 => _: 3,
        /// Local Interrupt 0-127
        16 => localint: [inten::Register; 128] { Read, Write },
        144 => _: 880,
    }
}

register_map! {
    #![buses(Mmio32, Mmio64)]
    /// Interrupt Configuration Registers
    int_config_registers {
        0 => _: 3,
        /// Machine Software Interrupt
        3 => msip: intcon::Register { Read, Write },
        4 => _: 3,
        /// Machine Timer Interrupt
        7 => mtip: intcon::Register { Read, Write },
        8 => _: 3,
        /// Machine External Interrupt
        11 => meip: intcon::Register { Read, Write },
        /// CLIC Software Interrupt
        12 => csip: intcon::Register { Read, Write },
        13 => _: 3,
        /// Local Interrupt 0-127
        16 => localint: [intcon::Register; 128] { Read, Write },
        144 => _: 880,
    }
}

register_map! {
    #![buses(Mmio32, Mmio64)]
    /// Configuration Register
    config_registers {
        0 => cliccfg: conreg::Register { Read, Write },
    }
}

register_bitfields![u8,
    intpend [
        IntPend OFFSET(0) NUMBITS(1) []
    ]
];

register_bitfields![u8,
    inten [
        IntEn OFFSET(0) NUMBITS(1) []
    ]
];

// The data sheet isn't completely clear on this field, but it looks like there
// are four bits for priority and level, and the lowest for bits of the register
// are reserved.
register_bitfields![u8,
    intcon [
        IntCon OFFSET(4) NUMBITS(4) []
    ]
];

register_bitfields![u8,
    conreg [
        nvbits OFFSET(0) NUMBITS(1) [],
        nlbits OFFSET(1) NUMBITS(4) [],
        nmbits OFFSET(5) NUMBITS(2) []
    ]
];

const CLIC_BASE: usize = 0x0280_0000;

pub struct Clic<R: clic_registers::Interface> {
    registers: R,

    /// A 32 bit long bit-vector of interrupts that are actually used on this
    /// platform. This is needed because disabled interrupts can still set their
    /// pending bits, but since they are disabled they do not actually cause the
    /// trap handler to execute. Also, there are interrupts that can fire
    /// without any way in software to disable them (for example with physical
    /// switches wired directly to in-chip interrupt lines). This means that we
    /// cannot rely on just using the pending interrupt bits to determine which
    /// interrupts have fired. However, if we also keep track of which
    /// interrupts this chip actually wants to use, then we can ignore the
    /// pending bits that we cannot control and have no use for.
    in_use_interrupts: u64,
}

macro_rules! new_impl {
    (#[$arch_comment:meta] $mmio:ident) => {
        impl Clic<clic_registers::Real<$mmio>> {
            /// Safety:
            /// 1. This must be a
            #[$arch_comment]
            ///    RISC-V system in kernelspace.
            /// 2. Nothing other than the returned object and disable_interrupt
            ///    interacts with this CLIC.
            pub const unsafe fn new(in_use_interrupts: u64) -> Self {
                let mmio = $mmio::from_addr(CLIC_BASE);
                Self {
                    // Safety:
                    // 1. The caller guaranteed this system has the correct bus
                    //    width. It is a RISC-V system in kernelspace, so
                    //    CLIC_BASE points to a CLIC.
                    // 2. clic_registers was defined correctly.
                    // 3. The only other thing that can interact with the CLIC
                    //    is disable_interrupt, which cannot cause UB.
                    registers: unsafe { clic_registers::Real::new(mmio) },
                    in_use_interrupts,
                }
            }
        }
    };
}

new_impl! {
    /// 32-bit
    Mmio32
}
new_impl! {
    /// 64-bit
    Mmio64
}

impl<R: clic_registers::Interface> Clic<R> {
    /// Clear all pending interrupts.
    pub fn clear_all_pending(&self) {
        let clicintip = self.registers.clicintip();
        clicintip.msip().write(intpend::IntPend::CLEAR);
        clicintip.mtip().write(intpend::IntPend::CLEAR);
        clicintip.meip().write(intpend::IntPend::CLEAR);
        clicintip.csip().write(intpend::IntPend::CLEAR);

        for pending in (0..).map_while(|i| clicintip.localintpend().get(i)) {
            pending.write(intpend::IntPend::CLEAR);
        }
    }

    /// Enable ONLY the interrupts we actually want to use.
    ///
    /// The CLIC allows disabled interrupts to still set the pending bit. Therefore
    /// we have to be very careful about which interrupts we check.
    pub fn enable_all(&self) {
        let clicintie = self.registers.clicintie();
        if self.in_use_interrupts & (1 << 3) > 0 {
            clicintie.msip().write(inten::IntEn::SET);
        } else if self.in_use_interrupts & (1 << 7) > 0 {
            clicintie.mtip().write(inten::IntEn::SET);
        } else if self.in_use_interrupts & (1 << 11) > 0 {
            clicintie.meip().write(inten::IntEn::SET);
        } else if self.in_use_interrupts & (1 << 12) > 0 {
            clicintie.csip().write(inten::IntEn::SET);
        }

        for (i, enable) in (0..).map_while(|i| Some((i, clicintie.localint().get(i)?))) {
            if self.in_use_interrupts & (1 << (i + 16)) > 0 {
                enable.write(inten::IntEn::SET);
            }
        }
    }

    // Disable any interrupt that has its pending bit set. Since the pending bit
    // is how we check which interrupts need to be serviced, this just prevents
    // the interrupt from re-firing until the kernel is able to service it.
    pub fn disable_pending(&self) {
        let clicintie = self.registers.clicintie();
        let clicintip = self.registers.clicintip();
        // Do all of the non-local interrupts.
        if clicintip.msip().is_set(intpend::IntPend) {
            clicintie.msip().write(inten::IntEn::CLEAR);
        } else if clicintip.mtip().is_set(intpend::IntPend) {
            clicintie.mtip().write(inten::IntEn::CLEAR);
        } else if clicintip.meip().is_set(intpend::IntPend) {
            clicintie.meip().write(inten::IntEn::CLEAR);
        } else if clicintip.csip().is_set(intpend::IntPend) {
            clicintie.csip().write(inten::IntEn::CLEAR);
        }

        // Iterate through all interrupts. If the interrupt is enabled and it
        // is pending then disable the interrupt.
        for (i, pending) in (0..).map_while(|i| Some((i, clicintip.localintpend().get(i)?))) {
            let localint_i = clicintie.localint().get(i).unwrap();
            if pending.is_set(intpend::IntPend) && localint_i.is_set(inten::IntEn) {
                localint_i.write(inten::IntEn::CLEAR);
            }
        }
    }

    /// Disable all interrupts.
    pub fn disable_all(&self) {
        let clicintie = self.registers.clicintie();
        clicintie.msip().write(inten::IntEn::CLEAR);
        clicintie.mtip().write(inten::IntEn::CLEAR);
        clicintie.meip().write(inten::IntEn::CLEAR);
        clicintie.csip().write(inten::IntEn::CLEAR);

        for enable in (0..).map_while(|i| clicintie.localint().get(i)) {
            enable.write(inten::IntEn::CLEAR);
        }
    }

    /// Get the index (0-256) of the lowest number pending interrupt, or `None` if
    /// none is pending.
    pub fn next_pending(&self) -> Option<u32> {
        let clicintip = self.registers.clicintip();
        if self.in_use_interrupts & (1 << 3) > 0 && clicintip.msip().is_set(intpend::IntPend) {
            return Some(3);
        } else if self.in_use_interrupts & (1 << 7) > 0 && clicintip.mtip().is_set(intpend::IntPend)
        {
            return Some(7);
        } else if self.in_use_interrupts & (1 << 11) > 0
            && clicintip.meip().is_set(intpend::IntPend)
        {
            return Some(11);
        } else if self.in_use_interrupts & (1 << 12) > 0
            && clicintip.csip().is_set(intpend::IntPend)
        {
            return Some(12);
        }

        for (i, pending) in (0..).map_while(|i| Some((i, clicintip.localintpend().get(i)?))) {
            if self.in_use_interrupts & (1 << (i + 16)) > 0 && pending.is_set(intpend::IntPend) {
                return Some((i + 16) as u32);
            }
        }
        None
    }

    /// Signal that an interrupt is finished being handled. In Tock, this should
    /// be called from the normal main loop (not the interrupt handler). This
    /// marks the interrupt as no longer pending and re-enables it.
    pub fn complete(&self, index: u32) {
        let clicintip = self.registers.clicintip();
        match index {
            3 => {
                clicintip.msip().write(intpend::IntPend::CLEAR);
                self.registers.clicintie().msip().write(inten::IntEn::SET);
            }
            7 => {
                clicintip.mtip().write(intpend::IntPend::CLEAR);
                self.registers.clicintie().mtip().write(inten::IntEn::SET);
            }
            11 => {
                clicintip.meip().write(intpend::IntPend::CLEAR);
                self.registers.clicintie().meip().write(inten::IntEn::SET);
            }
            12 => {
                clicintip.csip().write(intpend::IntPend::CLEAR);
                self.registers.clicintie().csip().write(inten::IntEn::SET);
            }
            16..=144 => {
                clicintip
                    .localintpend()
                    .get((index as usize) - 16)
                    .unwrap()
                    .write(intpend::IntPend::CLEAR);
                self.registers
                    .clicintie()
                    .localint()
                    .get((index as usize) - 16)
                    .unwrap()
                    .write(inten::IntEn::SET);
            }
            _ => {}
        }
    }

    /// Return `true` if there are any pending interrupts in the CLIC, `false`
    /// otherwise.
    pub fn has_pending(&self) -> bool {
        self.next_pending().is_some()
    }
}

/// Helper function to disable a specific interrupt.
///
/// This is outside of the `Clic` struct because it has to be called from the
/// trap handler which does not have a reference to the CLIC object.
///
/// # Safety
/// 1. This must be a RISC-V system in kernelspace.
/// 2. No code outside this module may access the CLIC.
// TODO: This is a bit of a hack, being hardcoded to Mmio32. That works for now
// because this is only used from a 32-bit chip, but once
// https://github.com/tock/tock-registers/issues/106 is resolved we should make
// this generic.
pub unsafe fn disable_interrupt(index: u32) {
    let mmio = Mmio32::from_addr(CLIC_BASE);
    // Safety:
    // 1. This is a RISC-V system in kernelspace, so it has a CLIC at CLIC_BASE.
    //    Technically the bus doesn't match, but clic_registers does not contain
    //    any address/pointer-width registers so Mmio32 and Mmio64 are
    //    equivalent here.
    // 2. clic_registers is defined correctly.
    // 3. Disabling interrupts cannot cause UB even when racing with other code.
    let regs = unsafe { clic_registers::Real::new(mmio) };

    match index {
        3 => regs.clicintie().msip().write(inten::IntEn::CLEAR),
        7 => regs.clicintie().mtip().write(inten::IntEn::CLEAR),
        11 => regs.clicintie().meip().write(inten::IntEn::CLEAR),
        12 => regs.clicintie().csip().write(inten::IntEn::CLEAR),
        16..=144 => regs
            .clicintie()
            .localint()
            .get((index as usize) - 16)
            .unwrap()
            .write(inten::IntEn::CLEAR),
        _ => {}
    }
}
