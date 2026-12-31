// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

#![no_std]
#![no_main]

mod io;

use core::ptr::addr_of_mut;

use capsules_aes_gcm::aes_gcm::Aes128Gcm;
use capsules_core::virtualizers::virtual_aes_ccm::VirtualAES128CCM;
use capsules_core::virtualizers::virtual_alarm::VirtualMuxAlarm;
use capsules_system::scheduler::round_robin::RoundRobinSched;
use components::led::LedsComponent;
use kernel::component::Component;
use kernel::debug::PanicResources;
use kernel::hil::led::LedLow;
use kernel::hil::symmetric_encryption::{AES_BLOCK_SIZE, AES128, AESCCM, AESGCM};
use kernel::hil::uart::{Configure, Parameters, Parity, StopBits, Width};
use kernel::platform::chip::Chip;
use kernel::platform::{KernelResources, SyscallDriverLookup};
use kernel::utilities::single_thread_value::SingleThreadValue;
use kernel::{capabilities, create_capability, static_init};
use lpc55s6x::chip::{Lpc55s69, Lpc55s69DefaultPeripherals};
use lpc55s6x::clocks::{self, Clock, FrgClockSource, FrgId};
use lpc55s6x::dma::{DMA0_CHANNELS, DMA1_CHANNELS, DmaDescriptorTable};
use lpc55s6x::flexcomm::{self};
use lpc55s6x::gpio::{GpioPin, LPCPin};
use lpc55s6x::iocon::{Config, Function, Pull, Slew};
use lpc55s6x::pint::Edge;
use lpc55s6x::pmc::Pmc;

kernel::stack_size! {0x4000}

/// Digest length of SHA-256, the algorithm exposed by the SHA syscall driver.
const SHA256_DIGEST_LEN: usize = 32;

fn system_init() {
    let clocks = Clock::new();
    clocks.start_gpio_clocks();
    clocks.start_timer_clocks();
    clocks.start_dma_clocks();
    Pmc::new().power_up_rng();
    clocks.start_rng_clock();
    clocks.start_hashcrypt_clock();
}

unsafe fn get_peripherals(
    clocks: &'static Clock,
    flexcomm: &'static flexcomm::Flexcomm,
) -> &'static Lpc55s69DefaultPeripherals<'static> {
    let dma0_descriptors =
        static_init!(DmaDescriptorTable<DMA0_CHANNELS>, DmaDescriptorTable::new());
    let dma1_descriptors =
        static_init!(DmaDescriptorTable<DMA1_CHANNELS>, DmaDescriptorTable::new());
    // SAFETY: `get_peripherals` is only called once, from `main`, and no other
    // code in this board accesses the DMA controllers or their descriptor
    // tables.
    let peripherals = unsafe {
        Lpc55s69DefaultPeripherals::new(clocks, flexcomm, dma0_descriptors, dma1_descriptors)
    };
    static_init!(Lpc55s69DefaultPeripherals, peripherals)
}

const FAULT_RESPONSE: capsules_system::process_policies::PanicFaultPolicy =
    capsules_system::process_policies::PanicFaultPolicy {};

// Number of concurrent processes this platform supports.
const NUM_PROCS: usize = 4;

/// Whether to send debug and panic output over UART or Segger RTT.
///
/// - Set to false to use UART.
/// - Set to true to use Segger RTT. Note that RTT output blocks once its
///   buffer is full, so a debugger must be attached and reading the RTT
///   channel, otherwise the kernel will hang when printing (e.g. on panic).
const RTT_DEBUGGING: bool = false;

type ChipHw = Lpc55s69<'static, Lpc55s69DefaultPeripherals<'static>>;

/// AES-128 with CCM and GCM, layered on the HASHCRYPT engine, as used by the
/// AES syscall driver.
type AesGcm =
    Aes128Gcm<'static, VirtualAES128CCM<'static, lpc55s6x::hashcrypt::Hashcrypt<'static>>>;

/// Static variables used by io.rs.
type ProcessPrinterInUse = capsules_system::process_printer::ProcessPrinterText;
type SchedulerTimerInUse = cortexm33::systick::SysTick<cortexm33::systick::FixedMhz<12>>;

static PANIC_RESOURCES: SingleThreadValue<PanicResources<ChipHw, ProcessPrinterInUse>> =
    SingleThreadValue::new();

pub struct Lpc55s69evk {
    console: &'static capsules_core::console::Console<'static>,
    alarm: &'static capsules_core::alarm::AlarmDriver<
        'static,
        VirtualMuxAlarm<'static, lpc55s6x::ctimer0::LPCTimer<'static>>,
    >,
    gpio: &'static capsules_core::gpio::GPIO<'static, lpc55s6x::gpio::GpioPin<'static>>,
    led: &'static capsules_core::led::LedDriver<'static, LedLow<'static, GpioPin<'static>>, 1>,
    button: &'static capsules_core::button::Button<'static, lpc55s6x::gpio::GpioPin<'static>>,
    rng: &'static components::rng::RngComponentType<lpc55s6x::rng::RNG<'static>>,
    sha: &'static components::sha::ShaDriverComponentType<
        lpc55s6x::hashcrypt::Hashcrypt<'static>,
        SHA256_DIGEST_LEN,
    >,
    aes: &'static capsules_extra::symmetric_encryption::aes::AesDriver<'static, AesGcm, AES128>,
    scheduler: &'static RoundRobinSched<'static>,
    systick: SchedulerTimerInUse,
}

impl SyscallDriverLookup for Lpc55s69evk {
    fn with_driver<F, R>(&self, driver_num: usize, f: F) -> R
    where
        F: FnOnce(Option<&dyn kernel::syscall::SyscallDriver>) -> R,
    {
        match driver_num {
            capsules_core::console::DRIVER_NUM => f(Some(self.console)),
            capsules_core::alarm::DRIVER_NUM => f(Some(self.alarm)),
            capsules_core::led::DRIVER_NUM => f(Some(self.led)),
            capsules_core::button::DRIVER_NUM => f(Some(self.button)),
            capsules_core::gpio::DRIVER_NUM => f(Some(self.gpio)),
            capsules_core::rng::DRIVER_NUM => f(Some(self.rng)),
            capsules_extra::sha256_driver::DRIVER_NUM => f(Some(self.sha)),
            capsules_extra::symmetric_encryption::aes::DRIVER_NUM => f(Some(self.aes)),
            _ => f(None),
        }
    }
}

impl KernelResources<Lpc55s69<'static, Lpc55s69DefaultPeripherals<'static>>> for Lpc55s69evk {
    type SyscallDriverLookup = Self;
    type SyscallFilter = ();
    type ProcessFault = ();
    type Scheduler = RoundRobinSched<'static>;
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

#[inline(never)]
unsafe fn start() -> (
    &'static kernel::Kernel,
    Lpc55s69evk,
    &'static Lpc55s69<'static, Lpc55s69DefaultPeripherals<'static>>,
) {
    ChipHw::init();

    // Initialize deferred calls very early.
    kernel::deferred_call::initialize_deferred_call_state::<
        <ChipHw as kernel::platform::chip::Chip>::ThreadIdProvider,
    >();

    // Bind global variables to this thread.
    let _ = PANIC_RESOURCES
        .bind_to_thread::<<ChipHw as kernel::platform::chip::Chip>::ThreadIdProvider>(
            PanicResources::new(),
        );

    system_init();

    let clock = static_init!(clocks::Clock, clocks::Clock::new());
    let flexcomm0 = static_init!(flexcomm::Flexcomm, flexcomm::Flexcomm::new_id(0).unwrap());
    let peripherals = get_peripherals(clock, flexcomm0);

    peripherals.pins.init();
    peripherals.dma0.init();
    peripherals.dma1.init();
    peripherals.init();

    let chip = static_init!(
        Lpc55s69<Lpc55s69DefaultPeripherals>,
        Lpc55s69::new(peripherals)
    );

    cortexm33::nvic::enable_all();

    let processes = components::process_array::ProcessArrayComponent::new()
        .finalize(components::process_array_component_static!(NUM_PROCS));
    PANIC_RESOURCES.get().map(|resources| {
        resources.processes.put(processes.as_slice());
    });

    // Create (and save for panic debugging) a chip object to setup low-level
    // resources (e.g. MPU, systick).
    PANIC_RESOURCES.get().map(|resources| {
        resources.chip.put(chip);
    });

    let board_kernel = static_init!(kernel::Kernel, kernel::Kernel::new(processes.as_slice()));

    peripherals.ctimer0.init(96_000_000);

    let mux_alarm = components::alarm::AlarmMuxComponent::new(&peripherals.ctimer0).finalize(
        components::alarm_mux_component_static!(lpc55s6x::ctimer0::LPCTimer),
    );

    let alarm = components::alarm::AlarmDriverComponent::new(
        board_kernel,
        capsules_core::alarm::DRIVER_NUM,
        mux_alarm,
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::alarm_component_static!(
        lpc55s6x::ctimer0::LPCTimer
    ));

    let gpio = components::gpio::GpioComponent::new(
        board_kernel,
        capsules_core::gpio::DRIVER_NUM,
        components::gpio_component_helper!(
            lpc55s6x::gpio::GpioPin,
            0 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_0),
            1 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_1),
            2 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_2),
            3 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_3),
            5 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_4),
            //ISP entry: 6 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_5),
            //Boot mode select: 7 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_6),
            8 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_7),
            //XTALIN: 9 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_8),
            //XTALOUT: 10 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_9),
            //SWCLK: 11 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_10),
            //SWDIO: 12 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_11),
            //SWO / trace: 13 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_12),
            //nRESET: 14 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_13),
            15 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_14),
            16 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_15),
            17 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_16),
            18 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_17),
            19 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_18),
            20 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_19),
            21 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_20),
            22 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_21),
            23 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_22),
            24 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_23),
            25 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_24),
            26 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_25),
            27 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_26),
            28 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_27),
            29 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_28),
            // UART
            // 30 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_29),
            // 31 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_30),
            32 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P0_31),
            33 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_0),
            34 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_1),
            35 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_2),
            36 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_3),
            // This is the blue LED: 37 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_4),
            38 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_5),
            // 39 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_6),
            40 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_7),
            41 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_8),
            //This is the button:  42 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_9),
            43 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_10),
            44 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_11),
            45 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_12),
            46 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_13),
            47 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_14),
            48 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_15),
            49 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_16),
            50 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_17),
            51 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_18),
            52 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_19),
            53 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_20),
            54 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_21),
            55 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_22),
            56 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_23),
            57 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_24),
            58 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_25),
            59 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_26),
            60 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_27),
            61 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_28),
            62 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_29),
            63 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_30),
            64 => peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_31),
        ),
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::gpio_component_static!(lpc55s6x::gpio::GpioPin));

    let button_pin = peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_9);

    let button = components::button::ButtonComponent::new(
        board_kernel,
        capsules_core::button::DRIVER_NUM,
        components::button_component_helper!(
            GpioPin,
            (
                button_pin,
                kernel::hil::gpio::ActivationMode::ActiveLow,
                kernel::hil::gpio::FloatingState::PullUp
            ),
        ),
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::button_component_static!(
        lpc55s6x::gpio::GpioPin
    ));

    let led_pin = peripherals.pins.get_pin(lpc55s6x::gpio::LPCPin::P1_4);

    let led = LedsComponent::new().finalize(components::led_component_static!(
        LedLow<'static, GpioPin>,
        LedLow::new(led_pin)
    ));

    let rng = components::rng::RngComponent::new(
        board_kernel,
        capsules_core::rng::DRIVER_NUM,
        &peripherals.rng,
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::rng_component_static!(lpc55s6x::rng::RNG));

    let sha = components::sha::ShaDriverComponent::new(
        board_kernel,
        capsules_extra::sha256_driver::DRIVER_NUM,
        &peripherals.hashcrypt,
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::sha_driver_component_static!(
        lpc55s6x::hashcrypt::Hashcrypt<'static>,
        SHA256_DIGEST_LEN,
    ));

    // AES: the HASHCRYPT engine provides ECB, CBC and CTR; CCM and GCM are
    // built on top of it in software. The CCM virtualizer and the GCM capsule
    // only support 128-bit keys, so the syscall driver offers AES-128.
    let aes_mux = components::aes::AesMuxComponent::new(&peripherals.hashcrypt).finalize(
        components::aes_mux_component_static!(lpc55s6x::hashcrypt::Hashcrypt<'static>),
    );
    let aes_ccm = components::aes::AesVirtualComponent::new(aes_mux).finalize(
        components::aes_virtual_component_static!(lpc55s6x::hashcrypt::Hashcrypt<'static>),
    );
    const GCM_CRYPT_SIZE: usize = 7 * AES_BLOCK_SIZE;
    let gcm_crypt_buf = static_init!([u8; GCM_CRYPT_SIZE], [0; GCM_CRYPT_SIZE]);
    let aes_gcm = static_init!(AesGcm, Aes128Gcm::new(aes_ccm, gcm_crypt_buf));
    // The GCM capsule forwards both plain AES and CCM completions upwards.
    kernel::hil::symmetric_encryption::AES::set_client(aes_ccm, aes_gcm);
    AESCCM::set_client(aes_ccm, aes_gcm);
    let aes = components::aes::AesDriverComponent::new(
        board_kernel,
        capsules_extra::symmetric_encryption::aes::DRIVER_NUM,
        aes_gcm,
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::aes_driver_component_static!(AesGcm, AES128));
    // The component only registers the driver for the AES and CCM callbacks.
    AESGCM::set_client(aes_gcm, aes);

    const INPUTMUX_SRC: u8 = 41;

    peripherals
        .pins
        .inputmux
        .set_pintsel(lpc55s6x::inputmux::PintChannel::Ch0, INPUTMUX_SRC);

    peripherals.pins.pint.configure_interrupt(0, Edge::Rising);

    clock.setup_uart_clock(FrgId::Frg0, FrgClockSource::Fro96Mhz);

    let uart = &peripherals.uart;

    uart.set_clock_source(FrgClockSource::Fro96Mhz);

    peripherals.pins.iocon.configure_pin(
        LPCPin::P0_29,
        Config {
            function: Function::Alt1,
            pull: Pull::None,
            digital_mode: true,
            slew: Slew::Standard,
            invert: false,
            open_drain: false,
        },
    );
    peripherals.pins.iocon.configure_pin(
        LPCPin::P0_30,
        Config {
            function: Function::Alt1,
            pull: Pull::None,
            digital_mode: true,
            slew: Slew::Standard,
            invert: false,
            open_drain: false,
        },
    );

    let params = Parameters {
        // USART initial configuration, using default settings
        baud_rate: 115200,
        width: Width::Eight,
        stop_bits: StopBits::One,
        parity: Parity::None,
        hw_flow_control: false,
    };
    uart.configure(params).unwrap();
    uart.enable_dma(&peripherals.dma0);

    (*addr_of_mut!(io::WRITER)).set_uart(&peripherals.uart);

    if RTT_DEBUGGING {
        let rtt_memory = components::segger_rtt::SeggerRttMemoryComponent::new()
            .finalize(components::segger_rtt_memory_component_static!());

        (*addr_of_mut!(io::WRITER)).set_rtt_memory(rtt_memory.rtt_memory);
    }

    let uart_mux = components::console::UartMuxComponent::new(uart, 115200)
        .finalize(components::uart_mux_component_static!());

    // Console
    let console = components::console::ConsoleComponent::new(
        board_kernel,
        capsules_core::console::DRIVER_NUM,
        uart_mux,
        create_capability!(capabilities::MemoryAllocationCapability),
    )
    .finalize(components::console_component_static!());

    // Process console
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

    kernel::create_typed_capability!(process_console_cap, ProcessConsoleCap:
        kernel::capabilities::ProcessManagementCapability,
        kernel::capabilities::ProcessStartCapability
    );
    let process_console = components::process_console::ProcessConsoleComponent::new(
        board_kernel,
        uart_mux,
        mux_alarm,
        process_printer,
        None,
        Some(|| {
            cortexm33::support::hardfault(&kernel::create_capability!(
                kernel::capabilities::CpuStateControlCapability
            ))
        }),
        process_console_cap,
    )
    .finalize(components::process_console_component_static!(
        lpc55s6x::ctimer0::LPCTimer,
        ProcessConsoleCap
    ));
    let _ = process_console.start();

    let scheduler = components::sched::round_robin::RoundRobinComponent::new(processes)
        .finalize(components::round_robin_component_static!(NUM_PROCS));

    let lpc55 = Lpc55s69evk {
        console,
        alarm,
        gpio,
        button,
        led,
        rng,
        sha,
        aes,
        scheduler,
        systick: cortexm33::systick::SysTick::new_fixed_mhz(),
    };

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

    let process_management_capability =
        create_capability!(capabilities::ProcessManagementCapability);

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
        kernel::debug!("Error loading processes!");
        kernel::debug!("{:?}", err);
    });
    kernel::debug!("LPC55S69-EVK Booting (Fixed Version)");

    // Initialize the RNG after the console is up, so that a failure is
    // reported instead of silently stalling boot.
    if let Err(e) = peripherals.rng.init() {
        kernel::debug!("RNG initialization failed: {:?}", e);
    }

    (board_kernel, lpc55, chip)
}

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
unsafe fn main() -> ! {
    let main_loop_capability = create_capability!(capabilities::MainLoopCapability);
    let (board_kernel, platform, chip) = start();

    board_kernel.kernel_loop(
        &platform,
        chip,
        None::<kernel::ipc::IPC<{ NUM_PROCS as u8 }>>.as_ref(),
        &main_loop_capability,
    );
}
