// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Support for the 32-bit RISC-V architecture.

#![no_std]

pub mod machine_timer;

// Re-export shared libraries so that dependent crates do not have to have
// both rv32i and riscv as dependencies.
pub use riscv::PermissionMode;
pub use riscv::clic;
pub use riscv::create_trap_handler_active_global;
pub use riscv::csr;
pub use riscv::dma_fence;
pub use riscv::initialize_ram_jump_to_main;
pub use riscv::interrupt_controller;
pub use riscv::pmp;
pub use riscv::print_mcause;
pub use riscv::print_riscv_state;
pub use riscv::semihost_command;
pub use riscv::start_trap;
pub use riscv::support;
pub use riscv::syscall;
pub use riscv::thread_id;
