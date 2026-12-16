/* Licensed under the Apache License, Version 2.0 or the MIT License. */
/* SPDX-License-Identifier: Apache-2.0 OR MIT                         */
/* Copyright Tock Contributors 2023.                                  */

/* Memory Spaces Definitions, 448K flash, 64K ram */
/* Use bootloader starting at 0x0000 */
/* prog: leave 128KB at the end for nonvolatile storage (see main.rs). */
MEMORY
{
  rom (rx)  : ORIGIN = 0x00010000, LENGTH = 0x00030000
  prog (rx) : ORIGIN = 0x00040000, LENGTH = 0x00020000
  ram (rwx) : ORIGIN = 0x20000000, LENGTH = 0x00010000
}
