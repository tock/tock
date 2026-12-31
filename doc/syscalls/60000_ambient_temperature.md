---
driver number: 0x60000
---

# Ambient Temperature

## Overview

The ambient temperature driver allows a process to read the ambient temperature
from a sensor. Temperature is reported in degrees centigrate at a precision of
hundredths of degrees

## Command

  * ### Command number: `0`

    **Description**: Does the driver exist?

    **Argument 1**: unused

    **Argument 2**: unused

    **Returns**: Success if it exists, otherwise NODEVICE

  * ### Command number: `1`

    **Description**: Initiate a sensor reading.  When a reading is ready, a
    callback will be delivered if the process has `subscribed`.

    **Argument 1**: unused

    **Argument 2**: unused

    **Returns**: `BUSY` if a reading is already pending, `NOMEM` if there
    isn't sufficient grant memory available, or `Ok(())` if the sensor reading
    was initiated successfully.

## Subscribe

  * ### Subscribe number: `0`

    **Description**: Subscribe to temperature readings. This callback is
    only called if the reading succeeded, so a failed reading results in no
    callback. New applications should use subscribe number `1` instead.

    **Callback signature**: The callback receives a single argument, the
    temperature in hundredths of degrees centigrate.

    **Returns**: Ok(()) if the subscribe was successful or NOMEM if the
    driver failed to allocate memory to store the callback.

  * ### Subscribe number: `1`

    **Description**: Subscribe to temperature readings, including failed
    readings.

    **Callback signature**: The first argument is a statuscode indicating
    whether the reading succeeded. The second argument is the temperature in
    hundredths of degrees centigrate, and is only valid if the reading
    succeeded. The third argument is unused.

    **Returns**: Ok(()) if the subscribe was successful or NOMEM if the
    driver failed to allocate memory to store the callback.

