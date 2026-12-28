---
title: Hardware and boards
description: hardware kinds with units, needs and when has, device profiles, GPIO pins on a Pi and an ESP32
modules: gpio, i2c, spi, serial
---

# Hardware and boards

- A `hardware` kind lists its figures, with units, and how to read them; it usually comes from the package that drives the hardware.
- A function that can't run without the hardware says `needs`.
- Its callers check with `when has`, which also gives the device's real figures.
- What the whole app needs goes in `elysium.json` (`"needs": {"gps": {"accuracy": "<= 10 m"}}`).

```elysium
/// Summary: A GPS receiver: how close its fixes are, and how often they come.
hardware gps {
    accuracy: m
    rate: Hz
    probe {
        {"accuracy": 3.1, "rate": 10.0}
    }
}

/// Summary: Speed from two fixes, in km/h.
func speedKmh(metres: Float, seconds: Float) -> Float needs gps(accuracy <= 10 m) {
    metres / seconds * 3.6
}

func main() {
    when has gps(accuracy <= 5 m) as g {
        print("GPS within " + g.accuracy + " m: " + speedKmh(25.0, 2.0) + " km/h")
    } else when has ram >= 256 KB {
        print("no precise GPS")
    } else {
        print("this device is too small")
    }
}
```

- A function that `needs` something can be called only inside a `when has` for it, unless `elysium.json` promises it.
- `elysium hardware Esp32S3` prints a device's profile.
- With `ELYSIUM_DEVICE=Esp32S3`, `elysium check app.ely` refuses a program the device can't run.
- Boards:
  - A Pi uses its pins through Linux's GPIO device.
  - An ESP32 gets an Arduino sketch: `elysium run --target arduino --port /dev/ttyUSB0 blink.ely`.
  - `ELYSIUM_GPIO=sim elysium run blink.ely` runs without the board and prints the pin changes.
- `gpio`, `i2c`, `spi` and `serial` talk to the hardware. There are no bit operators, so use `bits.*`.
