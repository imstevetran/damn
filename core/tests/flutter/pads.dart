import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pads/elysium_pads.dart';

void main() {
  testWidgets('sticks go from -1 to 1, right and down positive', (tester) async {
    const channel = MethodChannel('xyz.luan/gamepads');
    final messenger = tester.binding.defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(channel, (call) async => <dynamic>[]);
    final pads = AppPads();
    await tester.pump();
    Future<void> tell(String method, Map<String, dynamic> what) async {
      await messenger.handlePlatformMessage(channel.name, channel.codec.encodeMethodCall(MethodCall(method, what)), (_) {});
      await tester.pump();
    }

    // As the plugin's Android side says them: its sticks are up-positive.
    Future<void> stick(String axis, double v) => tell('onGamepadEvent', {'gamepadId': '7', 'time': 1, 'type': 'analog', 'key': axis, 'value': v});
    await tell('onGamepadConnectionEvent', {'gamepadId': '7', 'name': 'Test Pad', 'type': 'connected'});
    expect(pads.count(), 1);
    expect(pads.name(0), 'Test Pad');
    await stick('AXIS_X', 1.0);
    await stick('AXIS_Y', -1.0);
    await stick('AXIS_Z', -0.5);
    await stick('AXIS_RZ', 1.0);
    expect([for (var i = 0; i < 4; i++) pads.axis(0, i)], [1.0, 1.0, -0.5, -1.0]);
    await stick('AXIS_X', 0.0);
    expect(pads.axis(0, 0), 0.0);
    await tell('onGamepadConnectionEvent', {'gamepadId': '7', 'name': 'Test Pad', 'type': 'disconnected'});
    expect(pads.axis(0, 1), 0.0);
  });
}
