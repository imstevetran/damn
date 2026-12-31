# Glowfall

A 2D game written in [Damn](https://damnlang.org). Its menu and score are components the game draws itself.

```sh
damn run src/game.dnx                                   # a window (wgpu: Metal, Vulkan or DirectX)
damn dev src/game.dnx                                   # in the browser, reloading on save
damn build --target webgpu src/game.dnx -o build/web    # a web page drawn with WebGPU
damn build --target flutter src/game.dnx -o build/app   # iOS and Android
damn build --target windows src/game.dnx                # a Windows .exe, from any computer
damn test src/game.dnx                                  # the spec blocks
```

Esc or a controller's Start button pauses it (the `pause` action, bound in `setUp`).
Pictures, sounds and videos go in `assets/`.
