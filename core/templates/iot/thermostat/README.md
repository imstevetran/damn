# {Title}

A thermostat, made with Elysium from the `iot/thermostat` template: it
reads a thermistor, switches a heater's relay to keep the room near a set
temperature (with a gap, so the relay doesn't click on and off), and shows
how hard it's working on an LED. One file, `src/main.ely`, runs on a
Raspberry Pi and on an ESP32.

## Run it

    ELYSIUM_GPIO=sim elysium run src/main.ely               # without a board: pin changes printed
    elysium run src/main.ely                                # on a Raspberry Pi
    elysium run --target arduino --port /dev/ttyUSB0 src/main.ely   # on an ESP32: build, upload, show its output
    elysium test src/main.ely                               # the specs

## Wire it

- A 10 kΩ NTC thermistor and a 10 kΩ resistor as a divider into the analog pin `sensor` (an ESP32's ADC; a Pi needs an ADC such as the ADS1115, `@elysium/ads1115`).
- The heater's relay module on `relay`, an LED (with a resistor) on `led`.

## Make it yours

- **The room** is `target` and `gap` at the top; the pins are `sensor`, `relay` and `led`.
- **The sensor** is `celsius`: another thermistor needs its own B value; a digital sensor (`@elysium/bme280`, `@elysium/aht20`) replaces it with one call.
- **The rules** are `decide` (when the heat is on) and `effort` (the LED). A schedule (warmer in the morning) is a `target` that depends on `datetime.hour(datetime.now())`.
- Try it with readings of your own, without a board: `gpio.simulate(sensor, 3000)` in a spec gives the pin that reading.
- Report to a phone: `mqtt.publish(...)` each reading, from a Pi.

Keep the specs at the bottom passing when you change the rules.
