// Game controllers for game.pad* and `input` (issue 22): each platform's own
// API (Android's input devices, GameController on iOS and macOS, the
// browser's Gamepad API, XInput on Windows, evdev on Linux) through the
// gamepads plugin (MIT), normalised to the standard layout. Damn adds
// this file, and the plugin, only to apps that read controllers.
import 'package:flutter/widgets.dart';
import 'package:gamepads/gamepads.dart';
import 'elysium_ui.dart' as ui;

class AppPads implements ui.GamePads {
  /// Controllers in the order they were first seen, by the plugin's id.
  final List<String> ids = [];
  final Map<String, String> names = {};
  final Map<String, List<double>> axes = {};
  final Map<String, Map<int, double>> buttons = {};

  AppPads() {
    // The app's main() makes this before the game starts Flutter: the plugin
    // needs Flutter's binding to listen, so start it here.
    WidgetsFlutterBinding.ensureInitialized();
    Gamepads.list().then((list) {
      for (final c in list) {
        _add(c.id, c.name);
      }
    }, onError: (Object _) {});
    Gamepads.normalizedEvents.listen(_event, onError: (Object _) {});
    Gamepads.connectionEvents.listen((e) {
      if (e.type == GamepadConnectionEventType.connected) {
        _add(e.gamepadId, e.name);
      } else {
        // A controller that went away holds nothing, and keeps its place
        // until the app restarts, as the web's indices do.
        axes[e.gamepadId] = [0, 0, 0, 0];
        buttons[e.gamepadId] = {};
      }
    }, onError: (Object _) {});
  }

  void _add(String id, String? name) {
    if (!ids.contains(id)) ids.add(id);
    if (name != null && name.isNotEmpty) names[id] = name;
    axes.putIfAbsent(id, () => [0, 0, 0, 0]);
    buttons.putIfAbsent(id, () => {});
  }

  static const _axisAt = {
    GamepadAxis.leftStickX: 0, GamepadAxis.leftStickY: 1,
    GamepadAxis.rightStickX: 2, GamepadAxis.rightStickY: 3,
  };

  static const _buttonAt = {
    GamepadButton.a: 0, GamepadButton.b: 1, GamepadButton.x: 2, GamepadButton.y: 3,
    GamepadButton.leftBumper: 4, GamepadButton.rightBumper: 5,
    GamepadButton.leftTrigger: 6, GamepadButton.rightTrigger: 7,
    GamepadButton.back: 8, GamepadButton.start: 9,
    GamepadButton.leftStick: 10, GamepadButton.rightStick: 11,
    GamepadButton.dpadUp: 12, GamepadButton.dpadDown: 13,
    GamepadButton.dpadLeft: 14, GamepadButton.dpadRight: 15,
    GamepadButton.home: 16, GamepadButton.touchpad: 17,
  };

  void _event(NormalizedGamepadEvent e) {
    _add(e.gamepadId, null);
    final axis = e.axis;
    if (axis == GamepadAxis.leftTrigger || axis == GamepadAxis.rightTrigger) {
      // Triggers are buttons 6 and 7 of the standard layout, held as far as pressed.
      buttons[e.gamepadId]![axis == GamepadAxis.leftTrigger ? 6 : 7] = e.value.clamp(0.0, 1.0);
    } else if (axis != null) {
      final i = _axisAt[axis]!;
      // The plugin's sticks are up-positive; Damn's (as the web's) are down-positive.
      final v = e.value.clamp(-1.0, 1.0);
      axes[e.gamepadId]![i] = i == 1 || i == 3 ? -v : v;
    } else if (e.button != null) {
      // A button past the standard layout's is left out.
      final i = _buttonAt[e.button!];
      if (i != null) buttons[e.gamepadId]![i] = e.value.clamp(0.0, 1.0);
    }
  }

  String? _id(int pad) => pad >= 0 && pad < ids.length ? ids[pad] : null;

  @override
  int count() => ids.length;

  @override
  String name(int pad) => names[_id(pad)] ?? (_id(pad) == null ? '' : 'Game controller');

  @override
  double axis(int pad, int axis) {
    final a = axes[_id(pad)];
    return a != null && axis >= 0 && axis < a.length ? a[axis] : 0.0;
  }

  @override
  double button(int pad, int button) => buttons[_id(pad)]?[button] ?? 0.0;

  @override
  Set<int> held(int pad) => {for (final e in (buttons[_id(pad)] ?? const <int, double>{}).entries) if (e.value > 0.5) e.key};
}
