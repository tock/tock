# Licensed under the Apache License, Version 2.0 or the MIT License.
# SPDX-License-Identifier: Apache-2.0 OR MIT
# Copyright Tock Contributors 2022.

# Makefile for building the tock kernel for the OpenTitan platform

FLASHID=--dev-id="0403:6010"
RISC_PREFIX ?= riscv64-linux-gnu
QEMU_CMD ?= qemu-system-riscv32
# Override for the entry point
# This offset is calculated (from the linker file) as:
# ORIGIN(rom) + size_manifest = 0x20000000 + 0x400
QEMU_ENTRY_POINT=0x20000400
# OpenTitan commit edf5e35f5d50a5377641c90a315109a351de7635 is on the
# earlgrey_es branch. earlgrey_es is what is being taped out in the first
# Earlgrey chip.
OPENTITAN_SUPPORTED_SHA := edf5e35f5d50a5377641c90a315109a351de7635


include ../../Makefile.common

# Pass OpenTitan board configuration option in `BOARD_CONFIGURATION` through
# Cargo `--features`. Please see `Cargo.toml` for available options.
#
# Use `+=` rather than `=` so this extends (rather than clobbers) any
# `TOCK_CARGO_FLAGS` already inherited from the environment, e.g. the
# `--config` deny-warnings flag CI sets for `allboards`.
ifneq ($(BOARD_CONFIGURATION),)
	TOCK_CARGO_FLAGS += --no-default-features --features=$(BOARD_CONFIGURATION)
endif

.PHONY: check
check:
	$(Q)$(CARGO) check $(VERBOSE_FLAGS) $(TOCK_CARGO_FLAGS)

.PHONY: $(TARGET_PATH)/release/$(PLATFORM)
$(TARGET_PATH)/release/$(PLATFORM):
	$(Q)$(CARGO) build $(VERBOSE_FLAGS) $(TOCK_CARGO_FLAGS) --release
	$(Q)$(SIZE) $(SIZE_FLAGS) $@

.PHONY: $(TARGET_PATH)/debug/$(PLATFORM)
$(TARGET_PATH)/debug/$(PLATFORM):
	$(Q)$(CARGO) build $(VERBOSE_FLAGS) $(TOCK_CARGO_FLAGS)
	$(Q)$(SIZE) $(SIZE_FLAGS) $@

.PHONY: ot-check
ifneq ($(OPENTITAN_TREE),)
    OPENTITAN_ACTUAL_SHA := $(shell cd $(OPENTITAN_TREE); git show --pretty=format:"%H" --no-patch)
endif
# TODO: Theres mix and match of tab/space indenting in the block below,
# should be changed to using `RECIPEPREFIX` make syntax when CI supports
# make version > 3.81 (macos)
ot-check:
ifeq ($(OPENTITAN_TREE),)
	$(error "Please ensure that OPENTITAN_TREE is set")
endif
ifneq ($(OPENTITAN_ACTUAL_SHA), $(OPENTITAN_SUPPORTED_SHA))
    ifeq ($(SKIP_OT_VERSION_CHECK), yes)
		$(warning Skipping trivial version check)
    else
		$(error Please ensure to build the correct version \
		of OpenTitan, latest supported is <$(OPENTITAN_SUPPORTED_SHA)>, \
		you are on <$(OPENTITAN_ACTUAL_SHA)>)
    endif
endif


# Default target for installing the kernel.
.PHONY: install
install: flash

# The apps image `tockloader` packs for us. It holds apps only -- the kernel
# is loaded separately, by QEMU's `-kernel` -- so it is based at the start of
# the "prog" region rather than at the start of flash. Covered by the
# top-level `*.bin` .gitignore rule.
LOCAL_BOARD     := earlgrey_cw310
# Image of the apps. Overridden by the CI integration test harness.
LOCAL_BOARD_BIN ?= $(LOCAL_BOARD)_apps.bin
TOCKLOADER_ARCH := rv32imc

# Base address of the "prog" (app) flash region; must match layout.ld.
APP_ADDRESS := 0x20030000

QEMU_CMDLINE_EXTRA ?= \

QEMU_BASE_CMDLINE := \
  $(QEMU_CMD) \
    -M opentitan \
    -nographic \
    -global driver=riscv.lowrisc.ibex.soc,property=resetvec,value=${QEMU_ENTRY_POINT} \
    $(QEMU_CMDLINE_EXTRA)

# Kernel to run. Overridden by the CI integration test harness.
KERNEL ?= $(TARGET_PATH)/release/$(PLATFORM).elf

# Run the kernel inside a qemu-system-riscv32 "opentitan" machine simulation.
.PHONY: run
run: $(KERNEL)
	@echo
	@echo -e "Running $$($(QEMU_CMD) --version | head -n1) with\n"\
	  " - kernel $(KERNEL)\n"\
	  " - apps $(LOCAL_BOARD_BIN)"
	@echo "To exit type C-a x"
	@echo
	$(QEMU_BASE_CMDLINE) -kernel $(KERNEL) \
	  -device loader,file=$(LOCAL_BOARD_BIN),addr=$(APP_ADDRESS)

# Register this board's apps image as tockloader's "local board", so
# `tockloader install`/`list`/`uninstall` operate on it with no extra flags.
# tockloader stores a single local board for the whole user account, in its
# own user data directory rather than in this tree, so this replaces any
# board already registered. Re-run when switching boards.
.PHONY: init
init:
	tockloader local-board set $(LOCAL_BOARD) \
	  --binary-path $(LOCAL_BOARD_BIN) \
	  --arch $(TOCKLOADER_ARCH) \
	  --flash-address $(APP_ADDRESS) \
	  --app-address $(APP_ADDRESS)

flash: $(TARGET_PATH)/release/$(PLATFORM).bin
	$(OPENTITAN_TREE)/bazel-bin/sw/host/opentitantool/opentitantool.runfiles/lowrisc_opentitan/sw/host/opentitantool/opentitantool --interface=cw310 bootstrap $(TARGET_PATH)/release/$(PLATFORM).bin

flash-app: $(TARGET_PATH)/release/$(PLATFORM).elf
	$(RISC_PREFIX)-objcopy --set-section-flags .apps=LOAD,ALLOC $^ $(TARGET_PATH)/release/$(PLATFORM)-app.elf
	$(RISC_PREFIX)-objcopy --update-section .apps=$(APP) $(TARGET_PATH)/release/$(PLATFORM)-app.elf
	$(RISC_PREFIX)-objcopy --output-target=binary $(TARGET_PATH)/release/$(PLATFORM)-app.elf $(TARGET_PATH)/release/$(PLATFORM)-app.bin
	$(OPENTITAN_TREE)/bazel-bin/sw/host/opentitantool/opentitantool.runfiles/lowrisc_opentitan/sw/host/opentitantool/opentitantool --interface=cw310 bootstrap $(TARGET_PATH)/release/$(PLATFORM)-app.bin

verilator: $(TARGET_PATH)/release/$(PLATFORM).elf
	$(call check_defined, OPENTITAN_TREE)
#	Make a copy so we dont modify the original elf when linkng apps
	$(RISC_PREFIX)-objcopy $^ $(TARGET_PATH)/release/$(PLATFORM)_verilator.elf
ifneq ($(APP),)
		$(info [CW-130: Verilator]: Linking App)
		$(RISC_PREFIX)-objcopy --set-section-flags .apps=LOAD,ALLOC $(TARGET_PATH)/release/$(PLATFORM)_verilator.elf $(TARGET_PATH)/release/$(PLATFORM)_verilator.elf
		$(RISC_PREFIX)-objcopy --update-section .apps=$(APP) $(TARGET_PATH)/release/$(PLATFORM)_verilator.elf
endif
	$(info [CW-130: Verilator]: Starting)
	$(RISC_PREFIX)-objcopy --output-target=binary $(TARGET_PATH)/release/$(PLATFORM)_verilator.elf $(TARGET_PATH)/release/$(PLATFORM)_verilator.bin
	srec_cat $(TARGET_PATH)/release/$(PLATFORM)_verilator.bin \
		--binary --offset 0 --byte-swap 8 --fill 0xff \
		-within $(TARGET_PATH)/release/$(PLATFORM)_verilator.bin\
		-binary -range-pad 8 --output binary.64.vmem --vmem 64
	$(OPENTITAN_TREE)/bazel-out/k8-fastbuild/bin/hw/build.verilator_real/sim-verilator/Vchip_sim_tb \
		--meminit=rom,$(OPENTITAN_TREE)/bazel-out/k8-fastbuild-ST-2cc462681f62/bin/sw/device/lib/testing/test_rom/test_rom_sim_verilator.39.scr.vmem \
		--meminit=flash0,./binary.64.vmem \
		--meminit=otp,$(OPENTITAN_TREE)/bazel-out/k8-fastbuild/bin/hw/ip/otp_ctrl/data/img_rma.24.vmem

test:
ifneq ($(OPENTITAN_TREE),)
	$(error "Running on QEMU, use test-hardware to run on hardware")
endif
	$(Q)TOCK_ROOT_DIRECTORY=${TOCK_ROOT_DIRECTORY} QEMU_ENTRY_POINT=${QEMU_ENTRY_POINT} TARGET=${TARGET} LINKER_SCRIPT_OVERRIDE=test_layout.ld $(CARGO) test $(TOCK_CARGO_FLAGS) $(NO_RUN) --bin $(PLATFORM) --release

test-hardware: ot-check
	$(Q)OBJCOPY=$(RISC_PREFIX)-objcopy TOCK_ROOT_DIRECTORY=${TOCK_ROOT_DIRECTORY} TARGET=${TARGET} LINKER_SCRIPT_OVERRIDE=test_layout.ld $(CARGO) test $(TOCK_CARGO_FLAGS) $(NO_RUN) --bin $(PLATFORM) --release --features=hardware_tests

test-verilator: ot-check
	$(Q)VERILATOR="yes" OBJCOPY=$(RISC_PREFIX)-objcopy TOCK_ROOT_DIRECTORY=${TOCK_ROOT_DIRECTORY} TARGET=${TARGET} LINKER_SCRIPT_OVERRIDE=test_layout.ld $(CARGO) test $(TOCK_CARGO_FLAGS) $(NO_RUN) --bin $(PLATFORM) --release --features=hardware_tests,sim_verilator
