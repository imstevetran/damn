# {Title}

A plant waterer, made with Elysium from the `iot/plant` template: it reads
a soil moisture sensor, waters in short doses when the soil is dry, never
pours more than a day's limit, and lights an LED when its tank may be
empty. One file, `src/main.ely`, runs on a Raspberry Pi and on an ESP32.

## Run it

    ELYSIUM_GPIO=sim elysium run src/main.ely               # without a board: pin changes printed
    elysium run src/main.ely                                # on a Raspberry Pi
    elysium run --target arduino --port /dev/ttyUSB0 src/main.ely   # on an ESP32: build, upload, show its output
    elysium test src/main.ely                               # the specs

## Wire it

- A capacitive soil moisture sensor into the analog pin `sensor` (an ESP32's ADC; a Pi needs an ADC such as the ADS1115, `@elysium/ads1115`).
- A small pump through a relay module or a MOSFET on `pump`, a warning LED on `led`.

## Make it yours

- **Calibrate** `dryReading` (the sensor in the air) and `wetReading` (in a glass of water).
- **The plant** is `thirsty`, `doseSeconds` and `dailyDoses` at the top.
- **The rules** are `moisture`, `shouldWater` and `tankEmpty`. More plants: one sensor and pump each, in lists.
- Tell a phone when the tank is empty: `mqtt.publish(...)` from a Pi.

Keep the specs at the bottom passing when you change the rules.
