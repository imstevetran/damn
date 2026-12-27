# RFC: radio-control receivers as input

- Start date: 2026-12-27
- Issue: #23
- Status: accepted (decided by the maintainers while building it; change it with a new RFC)

## What it adds or changes

`input` reads an RC transmitter through its receiver, as drones and RC cars
do, on an ESP32 or a Raspberry Pi. Each channel is a control from -1 to 1:

```elysium
let rx = rc.receiver("crsf")

func main() {
    rc.use(rx)
    input.axis("throttle", [], ["rc:ch3"])
    input.axis("steer", [], ["rc:ch1"])
    input.bind("arm", ["rc:ch5"])
    let port = serial.open("/dev/serial0", 420000)     // a Raspberry Pi; on an ESP32, the pins (step 2)
    while true {
        rx.feed(serial.read(port), datetime.now())
        if !rx.connected() {
            stopMotors()                     // the signal is lost: the program decides what's safe
        } else if input.down("arm") {
            drive((input.value("throttle") + 1.0) / 2.0, input.value("steer"))
        }
        input.tick(0.01)
        wait 10
    }
}
```

## The names

| Control | Name | `value` | `down` |
| --- | --- | --- | --- |
| A channel | `rc:ch1` to `rc:ch16` | -1 to 1 (1000 µs to 2000 µs, 0 at 1500 µs) | above 0.5 (a switch up) |
| Link quality | `rc:lq` | 0 to 1 (CRSF's uplink LQ) | never |
| Signal strength | `rc:rssi` | 0 to 1 | never |

- **The order of channels** is the receiver's, which is the transmitter's
  setting. The common AETR order makes ch1 aileron/roll, ch2 elevator/pitch,
  ch3 throttle, ch4 rudder/yaw; Elysium doesn't rename them, as the order
  varies (Spektrum uses TAER).
- **A throttle** is a channel like the others, so it reads -1 at the bottom.
  `(v + 1) / 2` gives 0 to 1.
- **A switch** reads -1, 0 or 1 (two or three positions), so `down` (above
  0.5) is "switch up".

## A lost signal

When no valid frame has come for 250 ms (CRSF and SBUS receivers send at 50
to 500 Hz), or the receiver reports failsafe (SBUS's failsafe bit, CRSF's
link statistics at LQ 0):

- the device's `connected` is false;
- every channel's `value` is 0 and `down` is false.

The program decides what's safe: Elysium doesn't hold the last values,
because a stuck throttle is the dangerous failure. A 0 throttle channel is
half throttle in -1..1 terms, so the example above checks `connected` before
driving, and the docs say so first.

## How it works on each target

- **The protocols are parsed in Elysium** (`core/src/std/rc.ely`): CRSF
  (ExpressLRS, TBS Crossfire), SBUS (FrSky, Futaba) and iBus (FlySky). Each
  parser turns bytes into frames and is checked by specs against frames
  captured from receivers, so it's the same on every target and testable
  without hardware.
- **The bytes** come from a UART: `--target arduino` reads a hardware
  serial port on the ESP32 (CRSF 420000 baud, SBUS 100000 baud 8E2 inverted,
  iBus 115200); a Raspberry Pi reads `/dev/serial0` (SBUS needs an inverter
  there). A `serial` module (`serial.open(port, baud)`, `serial.read`,
  `serial.write`) gives the bytes, and is useful on its own (GPS modules,
  other boards). The program feeds them to its receiver, so it decides how
  often to read.
- **Step 1** (no hardware): the `rc` module's parsers, `rc:` controls in
  `input`, and specs, including frames captured from a real receiver
  (Betaflight's CRSF test data).
- **Step 2 (built):** the `serial` module, natively (termios on Linux and macOS, the
  COM API on Windows) and on `--target arduino` (`HardwareSerial`).
- **The web, phones and computers** have no receiver; the device isn't
  listed and the channels read 0. `input.simulate("rc:ch3", 1.0)` works
  everywhere, for specs.

## What it costs

No new syntax. The parsers are small Elysium code, included only when a
program calls `input.rc`.

## Other ways

- **Microseconds instead of -1 to 1:** matches what RC people see in their
  transmitter, but no other control works that way. `rc.micros(value)` gives
  them back for display.
- **Holding the last values on a lost signal**, as some flight controllers'
  "hold" failsafe does: rejected as the default for the reason above.

## Open questions

- Telemetry back to the transmitter (CRSF can send battery and GPS): later.
- PWM and PPM receivers (one pin per channel, or one pin for all): later,
  through `gpio` pulse timing.
