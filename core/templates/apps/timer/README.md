# {Title}

A focus timer, made with Elysium from the `apps/timer` template. Work for a
stretch, then take a break: it counts down, switches by itself, and keeps how
many stretches you finished today between visits. It runs on iPhone and
Android (Flutter, or native SwiftUI and Compose), the web and the desktop.

## Run it

    elysium dev src/app.elyx                                  # in the browser, reloading on save
    elysium run --target swiftui src/app.elyx                 # in the iOS Simulator
    elysium build --target flutter src/app.elyx -o build/app  # a Flutter app (iOS, Android, desktop)
    elysium test src/app.elyx                                 # the specs

## Make it yours

- **The rules** are plain functions at the top: `next` moves the timer on a second (and switches between work and a break), `breakSeconds` says how long a break is, `clock` writes the time. Change them and their specs together.
- **The lengths** to choose from are `lengths`, shown in the Picker.
- **What's kept**: today's count is `storage.set(today(), ...)`; keep a history the same way (`json.stringify` a list of days).
- **The look** is the `theme` blocks (and `theme dark`): `primary` is the Start button, `secondary` the Reset button.
- **A sound or a vibration** when time's up goes where `next` gives a new `onBreak`, in the `timer.every` handler.

Keep the specs at the bottom passing when you change the rules.
