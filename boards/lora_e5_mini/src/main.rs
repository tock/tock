// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Board file for STM32WLE5JC Seeed Studio LoRa E5 HF mini development board.
//!
//! - <https://wiki.seeedstudio.com/LoRa_E5_mini/>

#![no_std]
// Disable this attribute when documenting, as a workaround for
// https://github.com/rust-lang/rust/issues/62184.
#![cfg_attr(not(doc), no_main)]
#![deny(missing_docs)]

#[cfg(feature = "debug-macro")]
use core::ptr::addr_of_mut;

use capsules_core::virtualizers::virtual_alarm::VirtualMuxAlarm;
use capsules_extra::sdi12_ents::Sdi12Ents;
use components::gpio::GpioComponent;
use kernel::capabilities;
use kernel::capabilities::ProcessRestartCapability;
use kernel::component::Component;
use kernel::debug::PanicResources;
use kernel::hil::gpio::{Configure as GpioConfigure, Output};
use kernel::hil::led::LedLow;
use kernel::hil::time::Alarm;
use kernel::hil::time::Counter;
use kernel::hil::uart::{self, Configure as UartConfigure, Receive, Transmit};
use kernel::platform::{KernelResources, SyscallDriverLookup};
use kernel::utilities::single_thread_value::SingleThreadValue;
use kernel::{create_capability, debug, static_init};
use stm32wle5jc::chip_specs::Stm32wle5jcSpecs;
use stm32wle5jc::clocks::Stm32wle5xxClocks;
use stm32wle5jc::device_signature::Uid64;
use stm32wle5jc::gpio::{PinId, PortId};
use stm32wle5jc::interrupt_service::Stm32wle5jcDefaultPeripherals;
use stm32wle5jc::pwr::VoltageScale;
use stm32wle5jc::rcc::{
    AHBPrescaler, APBPrescaler, I2cClockSource, LseDrive, MsiRange, SysClockSource,
    UsartClockSource, WakeupStopClock,
};
use stm32wle5jc::subghz_radio::SubGhzRadioVirtualGpio;

/// Support routines for debugging I/O.
pub mod io;

#[allow(dead_code)]
mod test;

///This platform's chip type:
pub type ChipHw = stm32wle5jc::chip::Stm32wle5xx<
    'static,
    stm32wle5jc::interrupt_service::Stm32wle5jcDefaultPeripherals<'static>,
>;

// Number of concurrent processes this platform supports.
const NUM_PROCS: usize = 4;

type ProcessPrinterInUse = capsules_system::process_printer::ProcessPrinterText;

type SchedulerInUse = components::sched::round_robin::RoundRobinComponentType;

/// Capability for restarting processes needed for the app software watchdog.
struct PRCapability;
unsafe impl ProcessRestartCapability for PRCapability {}

type AppSoftwareWatchdog = capsules_extra::app_software_watchdog::AppSoftwareWatchdog<
    'static,
    VirtualMuxAlarm<'static, stm32wle5jc::tim2::Tim2<'static>>,
    PRCapability,
>;

/// Resources for when a board panics used by io.rs.
static PANIC_RESOURCES: SingleThreadValue<PanicResources<ChipHw, ProcessPrinterInUse>> =
    SingleThreadValue::new();

// How should the kernel respond when a process faults. Conditionally compiled
// to restart or halt the system on panic. `halt-on-panic` is a makefile flag.
#[cfg(feature = "halt-on-panic")]
const FAULT_RESPONSE: capsules_system::process_policies::PanicFaultPolicy =
    capsules_system::process_policies::PanicFaultPolicy {};

#[cfg(not(feature = "halt-on-panic"))]
const FAULT_RESPONSE: capsules_system::process_policies::RestartFaultPolicy =
    capsules_system::process_policies::RestartFaultPolicy {};

const LORA_SPI_DRIVER_NUM: usize = capsules_core::driver::NUM::LoRaPhySPI as usize;
const LORA_GPIO_DRIVER_NUM: usize = capsules_core::driver::NUM::LoRaPhyGPIO as usize;

/// Dummy buffer that causes the linker to reserve enough space for the stack when
/// building the development version.
#[cfg(any(
    feature = "process-console",
    feature = "debug-macro",
    feature = "halt-on-panic"
))]
#[no_mangle]
#[link_section = ".stack_buffer"]
pub static mut STACK_MEMORY: [u8; 0x1500] = [0; 0x1500];

/// Dummy buffer that causes the linker to reserve enough space for the stack when
/// building the release/deploy version.
#[cfg(not(any(
    feature = "process-console",
    feature = "debug-macro",
    feature = "halt-on-panic"
)))]
#[no_mangle]
#[link_section = ".stack_buffer"]
pub static mut STACK_MEMORY: [u8; 0x1000] = [0; 0x1000];

/// A structure representing this platform that holds references to all
/// capsules for this platform.
struct LoraE5Mini {
    scheduler: &'static SchedulerInUse,
    systick: cortexm4::systick::SysTick,
    #[cfg(feature = "process-console")]
    console: &'static capsules_core::console::Console<'static>,
    ipc: kernel::ipc::IPC<{ NUM_PROCS as u8 }>,
    led: &'static capsules_core::led::LedDriver<
        'static,
        LedLow<'static, stm32wle5jc::gpio::Pin<'static>>,
        1,
    >,
    alarm: &'static capsules_core::alarm::AlarmDriver<
        'static,
        VirtualMuxAlarm<'static, stm32wle5jc::tim2::Tim2<'static>>,
    >,
    lora_spi_controller: &'static capsules_core::spi_controller::Spi<
        'static,
        capsules_core::virtualizers::virtual_spi::VirtualSpiMasterDevice<
            'static,
            stm32wle5jc::spi::Spi<'static>,
        >,
    >,
    lora_gpio: &'static capsules_core::gpio::GPIO<
        'static,
        stm32wle5jc::subghz_radio::SubGhzRadioVirtualGpio<'static>,
    >,
    i2c_master: &'static capsules_core::i2c_master::I2CMasterDriver<
        'static,
        stm32wle5jc::i2c::I2C<'static>,
    >,
    date_time: &'static capsules_extra::date_time::DateTimeCapsule<
        'static,
        stm32wle5jc::rtc::Rtc<'static>,
    >,
    eui64: &'static capsules_extra::eui64::Eui64,
    gpio: &'static capsules_core::gpio::GPIO<'static, stm32wle5jc::gpio::Pin<'static>>,
    sdi12_ents: &'static Sdi12Ents<
        'static,
        stm32wle5jc::sdi12::Sdi12<
            'static,
            stm32wle5jc::usart::Usart<'static>,
            VirtualMuxAlarm<'static, stm32wle5jc::tim2::Tim2<'static>>,
        >,
    >,
    app_software_watchdog: &'static AppSoftwareWatchdog,
}

/// Mapping of integer syscalls to objects that implement syscalls.
impl SyscallDriverLookup for LoraE5Mini {
    fn with_driver<F, R>(&self, driver_num: usize, f: F) -> R
    where
        F: FnOnce(Option<&dyn kernel::syscall::SyscallDriver>) -> R,
    {
        match driver_num {
            #[cfg(feature = "process-console")]
            capsules_core::console::DRIVER_NUM => f(Some(self.console)),
            capsules_core::led::DRIVER_NUM => f(Some(self.led)),
            capsules_core::alarm::DRIVER_NUM => f(Some(self.alarm)),
            LORA_SPI_DRIVER_NUM => f(Some(self.lora_spi_controller)),
            LORA_GPIO_DRIVER_NUM => f(Some(self.lora_gpio)),
            capsules_core::i2c_master::DRIVER_NUM => f(Some(self.i2c_master)),
            kernel::ipc::DRIVER_NUM => f(Some(&self.ipc)),
            capsules_extra::date_time::DRIVER_NUM => f(Some(self.date_time)),
            capsules_extra::eui64::DRIVER_NUM => f(Some(self.eui64)),
            capsules_core::gpio::DRIVER_NUM => f(Some(self.gpio)),
            capsules_extra::sdi12_ents::DRIVER_NUM => f(Some(self.sdi12_ents)),
            capsules_extra::app_software_watchdog::DRIVER_NUM => {
                f(Some(self.app_software_watchdog))
            }
            _ => f(None),
        }
    }
}

impl
    KernelResources<
        stm32wle5jc::chip::Stm32wle5xx<
            'static,
            stm32wle5jc::interrupt_service::Stm32wle5jcDefaultPeripherals<'static>,
        >,
    > for LoraE5Mini
{
    type SyscallDriverLookup = Self;
    type SyscallFilter = ();
    type ProcessFault = ();
    type Scheduler = SchedulerInUse;
    type SchedulerTimer = cortexm4::systick::SysTick;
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

/// Helper function for miscellaneous peripheral functions
unsafe fn setup_peripherals(tim2: &stm32wle5jc::tim2::Tim2, subghz_spi: &stm32wle5jc::spi::Spi) {
    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::USART1).enable();
    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::USART2).enable();

    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::RADIO_IRQ).enable();
    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::SUBGHZ_SPI).enable();
    subghz_spi.enable_clock();

    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::TIM2).enable();
    tim2.enable_clock();
    tim2.start().expect("Failure starting stm32wle5jc TIM2.");

    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::I2C2_EV).enable();
    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::I2C2_ER).enable();

    // RTC interrupts
    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::RTC_WKUP).enable();
    cortexm4::nvic::Nvic::new(stm32wle5jc::nvic::RTC_Alarm).enable();
}

/// Configure system clocks, regulator voltage scaling, oscillators, and peripheral
/// kernel clock sources to match `ENTS-node-firmware` v2.3.7 (hardware ~v2):
/// - SYSCLK: MSI Range 6 (4 MHz, default calibration trim 0), PLL disabled (`board.c`)
/// - Voltage scaling: PWR Range 2 (1.0 V, up to 16 MHz) (`board.c`)
/// - Bus prescalers: AHB = /1, AHB3 = /1, APB1 = /1, APB2 = /1 (all 4 MHz) (`board.c`)
/// - Stop wakeup clock: MSI (`sys_app.c`)
/// - Peripheral kernel clocks (`CCIPR`): `USART1`, `USART2`, and `I2C2` clocked from PCLK (`usart.c`, `i2c.c`)
/// - LSE: enabled with low drive capability (32.768 kHz, used for RTC); panics if startup fails (`board.c`, `rtc.c`)
/// - Flash: 0 wait states (`FLASH_LATENCY_0`), instruction/data caches enabled, prefetch disabled
///   (`stm32wlxx_hal_conf.h`; Flash driver is not yet implemented in `stm32wle5xx`, reset defaults match).
fn setup_clocks(peripherals: &Stm32wle5jcDefaultPeripherals) {
    let clocks = peripherals.stm32wle.clocks;

    // Ensure MSI is enabled and explicitly locked to Range 6 (4 MHz) with default trim (0).
    clocks.msi.enable().expect("Failure enabling MSI clock.");
    clocks.msi.set_calibration_trim(0);
    clocks.msi.set_range(MsiRange::Range6);

    // Select MSI as SYSCLK before lowering voltage scaling to Range 2.
    clocks
        .set_sys_clock_source(SysClockSource::MSI)
        .expect("Failure selecting MSI as SYSCLK.");

    if clocks.pll.is_enabled() {
        clocks.pll.disable().expect("Failure disabling PLL.");
    }

    // Flash stub: `stm32wle5xx` does not implement a Flash driver yet.
    // On reset, FLASH_ACR has LATENCY = 0 (0 wait states, valid for <= 6 MHz in VOS Range 2),
    // ICEN = 1, DCEN = 1, PRFTEN = 0, matching ENTS-node-firmware v2.3.7 HAL_Init/FLASH_LATENCY_0.

    // Set main internal regulator to Voltage Range 2 (1.0 V, low power).
    clocks
        .configure_voltage_scaling(VoltageScale::Range2)
        .expect("Failure setting PWR voltage scaling Range 2.");

    // Configure AHB/APB/AHB3 bus dividers to /1 (4 MHz) and Stop wakeup clock to MSI.
    clocks
        .set_ahb_prescaler(AHBPrescaler::DivideBy1)
        .expect("Failure setting AHB prescaler.");
    clocks
        .set_ahb3_prescaler(AHBPrescaler::DivideBy1)
        .expect("Failure setting AHB3 prescaler.");
    clocks
        .set_apb1_prescaler(APBPrescaler::DivideBy1)
        .expect("Failure setting APB1 prescaler.");
    clocks
        .set_apb2_prescaler(APBPrescaler::DivideBy1)
        .expect("Failure setting APB2 prescaler.");
    clocks.set_wakeup_stop_clock(WakeupStopClock::MSI);

    // Explicitly route v2 peripherals (USART1, USART2, I2C2) to PCLK per v2.3.7.
    clocks.set_usart1_clock_source(UsartClockSource::PCLK);
    clocks.set_usart2_clock_source(UsartClockSource::PCLK);
    clocks.set_i2c2_clock_source(I2cClockSource::PCLK);

    // Enable backup domain access and start LSE (32.768 kHz) with low drive;
    // panics if LSE fails to stabilize.
    clocks
        .enable_lse(LseDrive::Low)
        .expect("Failure enabling LSE clock.");
}

/// Statically initialize the core peripherals for the chip.
///
/// This is in a separate, inline(never) function so that its stack frame is
/// removed when this function returns. Otherwise, the stack space used for
/// these static_inits is wasted.
#[inline(never)]
unsafe fn create_peripherals() -> &'static mut Stm32wle5jcDefaultPeripherals<'static> {
    let rcc = static_init!(stm32wle5jc::rcc::Rcc, stm32wle5jc::rcc::Rcc::new());

    let clocks = static_init!(
        stm32wle5jc::clocks::Clocks<Stm32wle5jcSpecs>,
        stm32wle5jc::clocks::Clocks::new(rcc)
    );

    let syscfg = static_init!(
        stm32wle5jc::syscfg::Syscfg,
        stm32wle5jc::syscfg::Syscfg::new()
    );

    let exti = static_init!(
        stm32wle5jc::exti::Exti,
        stm32wle5jc::exti::Exti::new(syscfg)
    );

    let pwr = static_init!(stm32wle5jc::pwr::Pwr, stm32wle5jc::pwr::Pwr::new());

    let peripherals = static_init!(
        Stm32wle5jcDefaultPeripherals,
        Stm32wle5jcDefaultPeripherals::new(clocks, exti, syscfg, pwr)
    );

    peripherals
}

/// Main function
///
/// This is called after RAM initialization is complete.
#[no_mangle]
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

    stm32wle5jc::init();

    let peripherals = create_peripherals();
    peripherals.init();
    setup_clocks(peripherals);
    let base_peripherals = &peripherals.stm32wle;

    // Create an array to hold process references.
    let processes = components::process_array::ProcessArrayComponent::new()
        .finalize(components::process_array_component_static!(NUM_PROCS));
    PANIC_RESOURCES.get().map(|resources| {
        resources.processes.put(processes.as_slice());
    });

    // Setup space to store the core kernel data structure.
    let board_kernel = static_init!(kernel::Kernel, kernel::Kernel::new(processes.as_slice()));

    let chip = static_init!(
        stm32wle5jc::chip::Stm32wle5xx<Stm32wle5jcDefaultPeripherals>,
        stm32wle5jc::chip::Stm32wle5xx::new(peripherals)
    );
    PANIC_RESOURCES.get().map(|resources| {
        resources.chip.put(chip);
    });

    setup_peripherals(&base_peripherals.tim2, &base_peripherals.subghz_spi);

    // Create capabilities that the board needs to call certain protected kernel
    // functions.
    let main_loop_capability = create_capability!(capabilities::MainLoopCapability);
    let memory_allocation_capability = create_capability!(capabilities::MemoryAllocationCapability);
    let process_management_capability =
        create_capability!(capabilities::ProcessManagementCapability);

    // Clock to all GPIO Ports is enabled in `set_pin_primary_functions()`
    let gpio_ports = &base_peripherals.gpio_ports;
    gpio_ports.get_port_from_port_id(PortId::B).enable_clock();
    gpio_ports.get_port_from_port_id(PortId::A).enable_clock();
    gpio_ports.get_port_from_port_id(PortId::C).enable_clock();

    //--------------------------------------------------------------------
    // Usart
    //--------------------------------------------------------------------
    base_peripherals.usart1.enable_clock();
    // base_peripherals.usart2.enable_clock();

    // USART1: PB6=TX , PB7=RX
    gpio_ports.get_pin(PinId::PB06).map(|pin| {
        pin.set_mode(stm32wle5jc::gpio::Mode::AlternateFunctionMode);
        pin.set_alternate_function(stm32wle5jc::gpio::AlternateFunction::AF7);
    });

    gpio_ports.get_pin(PinId::PB07).map(|pin| {
        pin.set_mode(stm32wle5jc::gpio::Mode::AlternateFunctionMode);
        pin.set_alternate_function(stm32wle5jc::gpio::AlternateFunction::AF7);
    });

    #[cfg(any(feature = "process-console", feature = "debug-macro"))]
    let uart_mux = components::console::UartMuxComponent::new(&base_peripherals.usart1, 115200)
        .finalize(components::uart_mux_component_static!());

    #[cfg(feature = "debug-macro")]
    (*addr_of_mut!(io::WRITER)).set_initialized();

    //--------------------------------------------------------------------
    // Alarm
    //--------------------------------------------------------------------
    let tim2 = &base_peripherals.tim2;
    let mux_alarm = components::alarm::AlarmMuxComponent::new(tim2).finalize(
        components::alarm_mux_component_static!(stm32wle5jc::tim2::Tim2),
    );

    let alarm = components::alarm::AlarmDriverComponent::new(
        board_kernel,
        capsules_core::alarm::DRIVER_NUM,
        mux_alarm,
    )
    .finalize(components::alarm_component_static!(stm32wle5jc::tim2::Tim2));

    //--------------------------------------------------------------------
    // Console.
    //--------------------------------------------------------------------
    #[cfg(feature = "process-console")]
    let console = components::console::ConsoleComponent::new(
        board_kernel,
        capsules_core::console::DRIVER_NUM,
        uart_mux,
    )
    .finalize(components::console_component_static!());

    // Create the debugger object that handles calls to `debug!()`.
    #[cfg(feature = "debug-macro")]
    components::debug_writer::DebugWriterComponent::new::<
        <ChipHw as kernel::platform::chip::Chip>::ThreadIdProvider,
    >(
        uart_mux,
        create_capability!(capabilities::SetDebugWriterCapability),
    )
    .finalize(components::debug_writer_component_static!());

    #[cfg(any(feature = "halt-on-panic", feature = "process-console"))]
    let process_printer = components::process_printer::ProcessPrinterTextComponent::new()
        .finalize(components::process_printer_text_component_static!());

    #[cfg(feature = "halt-on-panic")]
    PANIC_RESOURCES.get().map(|resources| {
        resources.printer.put(process_printer);
    });

    //--------------------------------------------------------------------
    // LED
    //--------------------------------------------------------------------
    let led = components::led::LedsComponent::new().finalize(components::led_component_static!(
        LedLow<'static, stm32wle5jc::gpio::Pin>,
        LedLow::new(gpio_ports.get_pin(stm32wle5jc::gpio::PinId::PB05).unwrap()),
    ));

    //--------------------------------------------------------------------
    // SPI
    //--------------------------------------------------------------------
    let chip_select =
        kernel::hil::spi::cs::IntoChipSelect::<_, kernel::hil::spi::cs::ActiveLow>::into_cs(
            gpio_ports.get_pin(stm32wle5jc::gpio::PinId::PB08).unwrap(),
        );

    base_peripherals.subghz_spi.set_nss(base_peripherals.pwr);

    let lora_spi_mux = components::spi::SpiMuxComponent::new(&base_peripherals.subghz_spi)
        .finalize(components::spi_mux_component_static!(
            stm32wle5jc::spi::Spi<'static>
        ));

    let lora_spi_controller = components::spi::SpiSyscallComponent::new(
        board_kernel,
        lora_spi_mux,
        chip_select,
        LORA_SPI_DRIVER_NUM,
    )
    .finalize(components::spi_syscall_component_static!(
        stm32wle5jc::spi::Spi<'static>
    ));

    //--------------------------------------------------------------------
    // LoRa
    //--------------------------------------------------------------------
    // reset lora module
    base_peripherals.clocks.reset_subghzradio();

    let lora_interrupt_pin = static_init!(
        stm32wle5jc::subghz_radio::SubGhzRadioVirtualGpio,
        stm32wle5jc::subghz_radio::SubGhzRadioVirtualGpio::new(
            &base_peripherals.subghz_radio_interrupt
        )
    );

    let lora_busy_base = static_init!(
        stm32wle5jc::subghz_radio::SubGhzRadioBusy,
        stm32wle5jc::subghz_radio::SubGhzRadioBusy::new(base_peripherals.pwr)
    );
    let lora_busy_pin = static_init!(
        stm32wle5jc::subghz_radio::SubGhzRadioVirtualGpio,
        stm32wle5jc::subghz_radio::SubGhzRadioVirtualGpio::new(lora_busy_base)
    );

    let lora_gpio = components::gpio::GpioComponent::new(
        board_kernel,
        LORA_GPIO_DRIVER_NUM,
        components::gpio_component_helper!(
            SubGhzRadioVirtualGpio<'static>,
            1 => lora_busy_pin,
            2 => lora_interrupt_pin,
        ),
    )
    .finalize(components::gpio_component_static!(
        stm32wle5jc::subghz_radio::SubGhzRadioVirtualGpio
    ));

    //--------------------------------------------------------------------
    // I2C2
    //--------------------------------------------------------------------

    // SDA
    gpio_ports.get_pin(PinId::PA15).map(|pin| {
        pin.set_mode_output_opendrain();
        pin.set_mode(stm32wle5jc::gpio::Mode::AlternateFunctionMode);
        pin.set_floating_state(kernel::hil::gpio::FloatingState::PullNone);
        pin.set_alternate_function(stm32wle5jc::gpio::AlternateFunction::AF4);
    });

    // SCL
    gpio_ports.get_pin(PinId::PB15).map(|pin| {
        pin.set_mode_output_opendrain();
        pin.set_mode(stm32wle5jc::gpio::Mode::AlternateFunctionMode);
        pin.set_floating_state(kernel::hil::gpio::FloatingState::PullNone);
        pin.set_alternate_function(stm32wle5jc::gpio::AlternateFunction::AF4);
    });

    base_peripherals.i2c2.enable_clock();
    base_peripherals
        .i2c2
        .set_speed(stm32wle5jc::i2c::I2CSpeed::Speed400k);
    let i2c_master = components::i2c::I2CMasterDriverComponent::new(
        board_kernel,
        capsules_core::i2c_master::DRIVER_NUM,
        &base_peripherals.i2c2,
    )
    .finalize(components::i2c_master_driver_component_static!(
        stm32wle5jc::i2c::I2C
    ));

    // temporary code for setting GPIO powerdown pin for board peripherals
    gpio_ports.get_pin(PinId::PA09).map(|pin| {
        pin.set_mode(stm32wle5jc::gpio::Mode::GeneralPurposeOutputMode);
        pin.set();
    });

    // Uncomment to run I2C scan test
    //  test::i2c_dummy::i2c_scan_slaves(&base_peripherals.i2c2);

    //--------------------------------------------------------------------
    // RTC
    //--------------------------------------------------------------------
    if let Err(e) = base_peripherals.rtc.rtc_init() {
        panic!("RTC init failed: {:?}", e);
    }

    let rtc = &base_peripherals.rtc;

    let date_time = components::date_time::DateTimeComponent::new(
        board_kernel,
        capsules_extra::date_time::DRIVER_NUM,
        rtc,
    )
    .finalize(components::date_time_component_static!(
        stm32wle5jc::rtc::Rtc<'static>
    ));

    // Note: this replaces date_time as the RTC client — comment out the `DateTimeComponent``
    // block above when testing. Uncomment to run RTC test sequence.
    // test::rtc_dummy::run_complete_rtc_test(rtc);

    //--------------------------------------------------------------------
    // EUI64 (MAC Address for LoRaWAN)
    //--------------------------------------------------------------------
    let uid64 = Uid64::new();
    let device_eui64 = uid64.get_device_uid64();

    let eui64 = components::eui64::Eui64Component::new(device_eui64)
        .finalize(components::eui64_component_static!());

    //--------------------------------------------------------------------
    // GPIO
    //--------------------------------------------------------------------

    // ordering was done by going counterclockwise around available pins on the Wio-E5 from
    // KiCAD

    let gpio = GpioComponent::new(
        board_kernel,
        capsules_core::gpio::DRIVER_NUM,
        components::gpio_component_helper!(
            stm32wle5jc::gpio::Pin,
            // wakeup pin
            1 => gpio_ports.get_pin(PinId::PA00).unwrap(),
            // ADC_DRDY
            2 => gpio_ports.get_pin(PinId::PC00).unwrap(),
            // PG
            3 => gpio_ports.get_pin(PinId::PA10).unwrap(),
            // CHG
            4 => gpio_ports.get_pin(PinId::PB14).unwrap(),
            // VBAT/2
            5 => gpio_ports.get_pin(PinId::PB13).unwrap(),
            // ESP32_EN
            6 => gpio_ports.get_pin(PinId::PB10).unwrap(),
            // POWERDOWN
            7 => gpio_ports.get_pin(PinId::PA09).unwrap()

        ),
    )
    .finalize(components::gpio_component_static!(stm32wle5jc::gpio::Pin));

    //--------------------------------------------------------------------
    // SDI12
    //--------------------------------------------------------------------

    // Setup USART2 GPIO pins: PA2=TX, PA3=RX
    gpio_ports.get_pin(PinId::PA02).map(|pin| {
        pin.make_output();
        pin.set_floating_state(kernel::hil::gpio::FloatingState::PullNone);
        pin.set_mode(stm32wle5jc::gpio::Mode::AlternateFunctionMode);
        pin.set_alternate_function(stm32wle5jc::gpio::AlternateFunction::AF7);
    });

    gpio_ports.get_pin(PinId::PA03).map(|pin| {
        pin.make_input();
        pin.set_mode(stm32wle5jc::gpio::Mode::AlternateFunctionMode);
        pin.set_alternate_function(stm32wle5jc::gpio::AlternateFunction::AF7);
    });

    // setup usart2 peripheral
    // NOTE: This configuration is contrary to 7E1 specified by SDI12. The STM32 peripheral
    // includes the parity bit as part of the width. So by a width of 8E1, the 8th bit is the
    // parity bit. Also needs to be cleared in software, go figure...
    base_peripherals.usart2.enable_clock();
    let _ = base_peripherals.usart2.configure(uart::Parameters {
        baud_rate: 1200,
        width: uart::Width::Eight,
        stop_bits: uart::StopBits::One,
        parity: uart::Parity::Even,
        hw_flow_control: false,
    });

    // Pin to control direction (default low)
    let sdi12_command_pin = gpio_ports.get_pin(PinId::PC01).unwrap();
    sdi12_command_pin.make_output();
    sdi12_command_pin.set_floating_state(kernel::hil::gpio::FloatingState::PullNone);
    sdi12_command_pin.clear();

    // Alarm for SDI-12 timing
    let virtual_alarm = static_init!(
        VirtualMuxAlarm<'static, stm32wle5jc::tim2::Tim2<'static>>,
        VirtualMuxAlarm::new(mux_alarm)
    );
    virtual_alarm.setup();

    // Pin for breaking signal (need to pass directly to SDI-12 driver)
    let sdi12_usart_pin = gpio_ports.get_pin(PinId::PA02).unwrap();

    let sdi12_driver = static_init!(
        stm32wle5jc::sdi12::Sdi12<
            'static,
            stm32wle5jc::usart::Usart<'static>,
            VirtualMuxAlarm<'static, stm32wle5jc::tim2::Tim2<'static>>,
        >,
        stm32wle5jc::sdi12::Sdi12::new(
            &base_peripherals.usart2,
            sdi12_usart_pin,
            sdi12_command_pin,
            virtual_alarm,
        )
    );

    virtual_alarm.set_alarm_client(sdi12_driver);
    base_peripherals.usart2.set_transmit_client(sdi12_driver);
    base_peripherals.usart2.set_receive_client(sdi12_driver);

    let sdi12_ents = components::sdi12::init_sdi12_ents(
        board_kernel,
        capsules_extra::sdi12_ents::DRIVER_NUM,
        sdi12_driver,
        components::sdi12_ents_static!(
            stm32wle5jc::sdi12::Sdi12<
                'static,
                stm32wle5jc::usart::Usart<'static>,
                VirtualMuxAlarm<'static, stm32wle5jc::tim2::Tim2<'static>>,
            >,
        ),
    );

    //--------------------------------------------------------------------
    // PROCESS CONSOLE
    //--------------------------------------------------------------------
    #[cfg(feature = "process-console")]
    let process_console = components::process_console::ProcessConsoleComponent::new(
        board_kernel,
        uart_mux,
        mux_alarm,
        process_printer,
        Some(cortexm4::support::reset),
    )
    .finalize(components::process_console_component_static!(
        stm32wle5jc::tim2::Tim2
    ));

    #[cfg(feature = "process-console")]
    let _ = process_console.start();

    //--------------------------------------------------------------------
    // App Software Watchdog
    //--------------------------------------------------------------------
    let app_software_watchdog =
        components::app_software_watchdog::AppSoftwareWatchdogComponent::new(
            mux_alarm,
            board_kernel,
            PRCapability,
        )
        .finalize(components::app_softare_watchdog_component_static!(
            stm32wle5jc::tim2::Tim2,
            PRCapability
        ));

    let scheduler = components::sched::round_robin::RoundRobinComponent::new(processes)
        .finalize(components::round_robin_component_static!(NUM_PROCS));

    let lora_e5_mini = LoraE5Mini {
        scheduler,
        systick: cortexm4::systick::SysTick::new_with_calibration(
            base_peripherals.clocks.get_ahb_frequency() as u32,
        ),
        #[cfg(feature = "process-console")]
        console,
        ipc: kernel::ipc::IPC::new(
            board_kernel,
            kernel::ipc::DRIVER_NUM,
            &memory_allocation_capability,
        ),
        led,
        alarm,
        lora_spi_controller,
        lora_gpio,
        i2c_master,
        date_time,
        eui64,
        gpio,
        sdi12_ents,
        app_software_watchdog,
    };

    assert!(base_peripherals.subghz_spi.is_enabled_clock());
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

    //Uncomment to run multi alarm test
    /*components::test::multi_alarm_test::MultiAlarmTestComponent::new(mux_alarm)
    .finalize(components::multi_alarm_test_component_buf!(stm32f429zi::tim2::Tim2))
    .run();*/

    board_kernel.kernel_loop(
        &lora_e5_mini,
        chip,
        Some(&lora_e5_mini.ipc),
        &main_loop_capability,
    );
}
