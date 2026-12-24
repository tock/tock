// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Board file for the NUCLEO-WL55JC development board.
//!
//! - <https://www.st.com/en/evaluation-tools/nucleo-wl55jc.html>

#![no_std]
#![no_main]
#![deny(missing_docs)]

use core::ptr::addr_of_mut;

use capsules_core::virtualizers::virtual_alarm::VirtualMuxAlarm;
use kernel::capabilities;
use kernel::component::Component;
use kernel::debug::PanicResources;
use kernel::hil::led::LedHigh;
use kernel::hil::time::Counter;
use kernel::platform::chip::Chip;
use kernel::platform::{KernelResources, SyscallDriverLookup};
use kernel::utilities::single_thread_value::SingleThreadValue;
use kernel::{create_capability, debug, static_init};
use stm32wl5x::chip_specific::Stm32wl5xSpecs;
use stm32wl5x::clocks::pll::PllTargets;
use stm32wl5x::exti::LineId;
use stm32wl5x::gpio::{AlternateFunction, Mode, PinId, PortId};
use stm32wl5x::rcc::pll::PllSource;
use stm32wl5x::rcc::system_clock::SysClockSource;

/// Support routines for debugging I/O.
pub mod io;

type Peripherals = stm32wl5x::chip::Stm32wl5xDefaultPeripherals<'static, Stm32wl5xSpecs>;

/// This platform's chip type:
pub type ChipHw = stm32wl5x::chip::Stm32wl5x<'static, Peripherals>;

/// Frequency of the system clock
const SYS_CLOCK_MHZ: u32 = 48;

// Number of concurrent processes this platform supports.
const NUM_PROCS: usize = 4;

type ProcessPrinterInUse = capsules_system::process_printer::ProcessPrinterText;

type SchedulerInUse = components::sched::round_robin::RoundRobinComponentType;
type SchedulerTimerInUse = cortexm4::systick::SysTick<cortexm4::systick::FixedMhz<SYS_CLOCK_MHZ>>;

/// Resources for when a board panics used by io.rs.
static PANIC_RESOURCES: SingleThreadValue<PanicResources<ChipHw, ProcessPrinterInUse>> =
    SingleThreadValue::new();

// How should the kernel respond when a process faults.
const FAULT_RESPONSE: capsules_system::process_policies::PanicFaultPolicy =
    capsules_system::process_policies::PanicFaultPolicy {};

kernel::stack_size! {0x2000}

/// A structure representing this platform that holds references to all
/// capsules for this platform.
struct NucleoWl55jc {
    scheduler: &'static SchedulerInUse,
    systick: SchedulerTimerInUse,
    console: &'static capsules_core::console::Console<'static>,
    led: &'static capsules_core::led::LedDriver<
        'static,
        LedHigh<'static, stm32wl5x::gpio::Pin<'static>>,
        3,
    >,
    button: &'static capsules_core::button::Button<'static, stm32wl5x::gpio::Pin<'static>>,
    alarm: &'static capsules_core::alarm::AlarmDriver<
        'static,
        VirtualMuxAlarm<'static, stm32wl5x::tim2::Tim2<'static>>,
    >,
}

/// Mapping of integer syscalls to objects that implement syscalls.
impl SyscallDriverLookup for NucleoWl55jc {
    fn with_driver<F, R>(&self, driver_num: usize, f: F) -> R
    where
        F: FnOnce(Option<&dyn kernel::syscall::SyscallDriver>) -> R,
    {
        match driver_num {
            capsules_core::console::DRIVER_NUM => f(Some(self.console)),
            capsules_core::led::DRIVER_NUM => f(Some(self.led)),
            capsules_core::button::DRIVER_NUM => f(Some(self.button)),
            capsules_core::alarm::DRIVER_NUM => f(Some(self.alarm)),
            _ => f(None),
        }
    }
}

impl KernelResources<ChipHw> for NucleoWl55jc {
    type SyscallDriverLookup = Self;
    type SyscallFilter = ();
    type ProcessFault = ();
    type Scheduler = SchedulerInUse;
    type SchedulerTimer = SchedulerTimerInUse;
    type WatchDog = ();
    type ContextSwitchCallback = ();

    fn syscall_driver_lookup(&self) -> &Self::SyscallDriverLookup {
        self
    }
    fn syscall_filter(&self) -> &Self::SyscallFilter {
        &()
    }
    fn process_fault(&self) -> &Self::ProcessFault {
        &()
    }
    fn scheduler(&self) -> &Self::Scheduler {
        self.scheduler
    }
    fn scheduler_timer(&self) -> &Self::SchedulerTimer {
        &self.systick
    }
    fn watchdog(&self) -> &Self::WatchDog {
        &()
    }
    fn context_switch_callback(&self) -> &Self::ContextSwitchCallback {
        &()
    }
}

/// Run the system clock at 48 MHz, from HSI16 and the PLL.
fn setup_clocks(peripherals: &Peripherals) {
    let clocks = peripherals.clocks;

    clocks.hsi.enable().unwrap();
    clocks
        .pll
        .configure(
            PllSource::HSI16,
            PllTargets {
                r_mhz: Some(SYS_CLOCK_MHZ),
                ..Default::default()
            },
            0,
        )
        .unwrap();
    clocks
        .set_sys_clock_source(SysClockSource::PLLRCLK)
        .unwrap();
}

/// Enable the clocks of the peripherals and configure the pins.
///
/// The system clock must not be changed after calling this function.
fn setup_peripherals(peripherals: &'static Peripherals) {
    let gpio_ports = &peripherals.gpio_ports;
    gpio_ports.get_port_from_port_id(PortId::A).enable_clock();
    gpio_ports.get_port_from_port_id(PortId::B).enable_clock();
    gpio_ports.get_port_from_port_id(PortId::C).enable_clock();

    // USART2, connected to the virtual COM port of the ST-LINK: PA2=TX, PA3=RX
    for pin in [PinId::PA02, PinId::PA03] {
        gpio_ports.get_pin(pin).map(|pin| {
            pin.set_mode(Mode::AlternateFunctionMode);
            pin.set_alternate_function(AlternateFunction::AF7);
        });
    }
    peripherals.usart2.enable_clock();
    cortexm4::nvic::Nvic::new(stm32wl5x::nvic::USART2).enable();

    // Buttons
    for (pin, line, interrupt) in [
        (PinId::PA00, LineId::Exti0, stm32wl5x::nvic::EXTI0),
        (PinId::PA01, LineId::Exti1, stm32wl5x::nvic::EXTI1),
        (PinId::PC06, LineId::Exti6, stm32wl5x::nvic::EXTI9_5),
    ] {
        gpio_ports.get_pin(pin).map(|pin| {
            peripherals.exti.associate_line_gpiopin(line, pin);
        });
        cortexm4::nvic::Nvic::new(interrupt).enable();
    }

    peripherals.tim2.enable_clock();
    peripherals.tim2.start().unwrap();
    cortexm4::nvic::Nvic::new(stm32wl5x::nvic::TIM2).enable();
}

/// Statically initialize the core peripherals for the chip.
///
/// This is in a separate, inline(never) function so that its stack frame is
/// removed when this function returns. Otherwise, the stack space used for
/// these static_inits is wasted.
#[inline(never)]
unsafe fn create_peripherals() -> &'static Peripherals {
    let rcc = static_init!(stm32wl5x::rcc::Rcc, stm32wl5x::rcc::Rcc::new());

    let clocks = static_init!(
        stm32wl5x::clocks::Clocks<Stm32wl5xSpecs>,
        stm32wl5x::clocks::Clocks::new(rcc)
    );

    let syscfg = static_init!(stm32wl5x::syscfg::Syscfg, stm32wl5x::syscfg::Syscfg::new());

    let exti = static_init!(stm32wl5x::exti::Exti, stm32wl5x::exti::Exti::new(syscfg));

    static_init!(Peripherals, Peripherals::new(clocks, exti, syscfg))
}

/// Main function
///
/// This is called after RAM initialization is complete.
///
/// # Safety
///
/// ## `no_mangle`
///
/// We use `main` as a symbol in the arch crate's initialization routine to jump
/// here. We guarantee no other symbol has the same name.
///
/// Note: this requires a global/uniqueness guarantee.
/// See <https://github.com/tock/tock/issues/5250>.
#[unsafe(no_mangle)]
pub unsafe fn main() {
    // Initialize deferred calls very early.
    kernel::deferred_call::initialize_deferred_call_state::<
        <ChipHw as kernel::platform::chip::Chip>::ThreadIdProvider,
    >();

    // Bind global variables to this thread.
    let _ = PANIC_RESOURCES
        .bind_to_thread::<<ChipHw as kernel::platform::chip::Chip>::ThreadIdProvider>(
            PanicResources::new(),
        );

    ChipHw::init();

    let peripherals = create_peripherals();
    peripherals.setup_circular_deps();
    setup_clocks(peripherals);
    setup_peripherals(peripherals);

    // Create an array to hold process references.
    let processes = components::process_array::ProcessArrayComponent::new()
        .finalize(components::process_array_component_static!(NUM_PROCS));
    PANIC_RESOURCES.get().map(|resources| {
        resources.processes.put(processes.as_slice());
    });

    // Setup space to store the core kernel data structure.
    let board_kernel = static_init!(kernel::Kernel, kernel::Kernel::new(processes.as_slice()));

    let chip = static_init!(ChipHw, ChipHw::new(peripherals));
    PANIC_RESOURCES.get().map(|resources| {
        resources.chip.put(chip);
    });

    // Create capabilities that the board needs to call certain protected kernel
    // functions.
    let main_loop_capability = create_capability!(capabilities::MainLoopCapability);
    let process_management_capability =
        create_capability!(capabilities::ProcessManagementCapability);

    let gpio_ports = &peripherals.gpio_ports;

    //--------------------------------------------------------------------
    // USART
    //--------------------------------------------------------------------
    let uart_mux = components::console::UartMuxComponent::new(&peripherals.usart2, 115200)
        .finalize(components::uart_mux_component_static!());

    (*addr_of_mut!(io::WRITER)).set_initialized();

    //--------------------------------------------------------------------
    // Alarm
    //--------------------------------------------------------------------
    let tim2 = &peripherals.tim2;
    let mux_alarm = components::alarm::AlarmMuxComponent::new(tim2).finalize(
        components::alarm_mux_component_static!(stm32wl5x::tim2::Tim2),
    );

    let alarm = components::alarm::AlarmDriverComponent::new(
        board_kernel,
        capsules_core::alarm::DRIVER_NUM,
        mux_alarm,
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::alarm_component_static!(stm32wl5x::tim2::Tim2));

    //--------------------------------------------------------------------
    // Console.
    //--------------------------------------------------------------------
    let console = components::console::ConsoleComponent::new(
        board_kernel,
        capsules_core::console::DRIVER_NUM,
        uart_mux,
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::console_component_static!());

    // Create the debugger object that handles calls to `debug!()`.
    components::debug_writer::DebugWriterComponent::new::<
        <ChipHw as kernel::platform::chip::Chip>::ThreadIdProvider,
    >(
        uart_mux,
        create_capability!(capabilities::SetDebugWriterCapability),
    )
    .finalize(components::debug_writer_component_static!());

    let process_printer = components::process_printer::ProcessPrinterTextComponent::new()
        .finalize(components::process_printer_text_component_static!());
    PANIC_RESOURCES.get().map(|resources| {
        resources.printer.put(process_printer);
    });

    //--------------------------------------------------------------------
    // LED
    //--------------------------------------------------------------------
    let led = components::led::LedsComponent::new().finalize(components::led_component_static!(
        LedHigh<'static, stm32wl5x::gpio::Pin>,
        LedHigh::new(gpio_ports.get_pin(PinId::PB15).unwrap()),
        LedHigh::new(gpio_ports.get_pin(PinId::PB09).unwrap()),
        LedHigh::new(gpio_ports.get_pin(PinId::PB11).unwrap()),
    ));

    //--------------------------------------------------------------------
    // BUTTONS
    //--------------------------------------------------------------------
    let button = components::button::ButtonComponent::new(
        board_kernel,
        capsules_core::button::DRIVER_NUM,
        components::button_component_helper!(
            stm32wl5x::gpio::Pin,
            (
                gpio_ports.get_pin(PinId::PA00).unwrap(),
                kernel::hil::gpio::ActivationMode::ActiveLow,
                kernel::hil::gpio::FloatingState::PullUp
            ),
            (
                gpio_ports.get_pin(PinId::PA01).unwrap(),
                kernel::hil::gpio::ActivationMode::ActiveLow,
                kernel::hil::gpio::FloatingState::PullUp
            ),
            (
                gpio_ports.get_pin(PinId::PC06).unwrap(),
                kernel::hil::gpio::ActivationMode::ActiveLow,
                kernel::hil::gpio::FloatingState::PullUp
            )
        ),
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::button_component_static!(stm32wl5x::gpio::Pin));

    //--------------------------------------------------------------------
    // PROCESS CONSOLE
    //--------------------------------------------------------------------
    kernel::create_typed_capability!(process_console_cap, ProcessConsoleCap:
        kernel::capabilities::ProcessManagementCapability,
        kernel::capabilities::ProcessStartCapability
    );
    let process_console = components::process_console::ProcessConsoleComponent::new(
        board_kernel,
        uart_mux,
        mux_alarm,
        process_printer,
        Some(|| {
            cortexm4::support::reset(&kernel::create_capability!(
                kernel::capabilities::CpuStateControlCapability
            ))
        }),
        Some(|| {
            cortexm4::support::hardfault(&kernel::create_capability!(
                kernel::capabilities::CpuStateControlCapability
            ))
        }),
        process_console_cap,
    )
    .finalize(components::process_console_component_static!(
        stm32wl5x::tim2::Tim2,
        ProcessConsoleCap
    ));
    let _ = process_console.start();

    let scheduler = components::sched::round_robin::RoundRobinComponent::new(processes)
        .finalize(components::round_robin_component_static!(NUM_PROCS));

    let nucleo_wl55jc = NucleoWl55jc {
        scheduler,
        systick: cortexm4::systick::SysTick::new_fixed_mhz(),
        console,
        led,
        button,
        alarm,
    };

    debug!("Initialization complete. Entering main loop...");
    // These symbols are defined in the linker script.
    extern "C" {
        /// Beginning of the ROM region containing app images.
        static _sapps: u8;
        /// End of the ROM region containing app images.
        static _eapps: u8;
        /// Beginning of the RAM region for app memory.
        static mut _sappmem: u8;
        /// End of the RAM region for app memory.
        static _eappmem: u8;
    }

    kernel::process::load_processes(
        board_kernel,
        chip,
        core::slice::from_raw_parts(
            core::ptr::addr_of!(_sapps),
            core::ptr::addr_of!(_eapps) as usize - core::ptr::addr_of!(_sapps) as usize,
        ),
        core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(_sappmem),
            core::ptr::addr_of!(_eappmem) as usize - core::ptr::addr_of!(_sappmem) as usize,
        ),
        &FAULT_RESPONSE,
        &process_management_capability,
    )
    .unwrap_or_else(|err| {
        debug!("Error loading processes!");
        debug!("{:?}", err);
    });

    board_kernel.kernel_loop(
        &nucleo_wl55jc,
        chip,
        None::<&kernel::ipc::IPC<2>>,
        &main_loop_capability,
    );
}
