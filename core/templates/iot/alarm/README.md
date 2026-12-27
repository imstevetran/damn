# {Title}

A door alarm for a Raspberry Pi or an ESP32, made with Elysium from the
`iot/alarm` template. A reed switch on the door, a button to arm and disarm
it, a buzzer and an LED. When it's armed and the door opens, it gives you a
few seconds to disarm, then sounds.

## Wiring

| Part | Pin | How |
| --- | --- | --- |
| Reed switch (door) | `door` (4) | between the pin and ground; the pin pulls up, so closed reads `false` |
| Button | `button` (5) | between the pin and ground |
| Buzzer | `buzzer` (18) | through a transistor (an NPN and a 1 kΩ resistor) |
| LED | `led` (2) | with a 330 Ω resistor to ground |

## Run it

    ELYSIUM_GPIO=sim elysium run src/main.ely                          # no board: each pin change is printed
    elysium run src/main.ely                                           # on a Raspberry Pi
    elysium run --target arduino --port /dev/ttyUSB0 src/main.ely      # on an ESP32
    elysium test src/main.ely                                          # the specs

## Make it yours

- **The timing** is at the top: `checksPerSecond`, `holdChecks` (how long a change must hold before it counts; raise it for a noisy switch) and `graceSeconds`.
- **The rules** are `step` (off, armed, warning, sounding) and `settle` (the debounce). Change them with their specs.
- **Try it without a board** in a spec: `gpio.simulate(door, true)` opens the door, `gpio.simulate(button, false)` presses the button.
- **Tell a phone** when it sounds: `mqtt.publish(...)` or `http.post(...)` where `state` becomes `"sounding"`.
- **More doors or a motion sensor**: an `Input` each, read and settled the same way.

Keep the specs at the bottom passing when you change the rules.
