import 'dart:typed_data';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:engine_sound/main.dart' as app;

const frame = Duration(microseconds: 16667);

void main() {
  testWidgets('samples loop, fade and stop through the plugin', (tester) async {
    final told = <(String, Map<dynamic, dynamic>)>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('elysium/game'), (call) async {
      told.add((call.method, call.arguments as Map));
      return null;
    });
    List<Map<dynamic, dynamic>> all(String what) => [for (final (m, a) in told) if (m == what) a];
    Future<void> key(LogicalKeyboardKey k) async {
      await tester.sendKeyDownEvent(k);
      for (var i = 0; i < 5; i++) {
        await tester.pump(frame);
      }
      await tester.sendKeyUpEvent(k);
      await tester.pump(frame);
    }

    app.main();
    for (var i = 0; i < 5; i++) {
      await tester.pump(frame);
    }
    expect([for (final a in all('load')) (a['samples'] as Float32List).length], [11025, 17640]);
    expect([for (final a in all('play')) (a['volume'], a['loop'], a['side'])], [(0.0, true, 0.0), (0.5, true, 0.0)]);
    final music = all('play')[1]['voice'];

    await key(LogicalKeyboardKey.space);
    expect(all('volume').where((a) => a['voice'] != music && (a['volume'] as double) > 0 && a['seconds'] == 0.05), isNotEmpty);
    await key(LogicalKeyboardKey.keyF);
    expect(all('volume').where((a) => a['voice'] == music).toList(), [
      {'voice': music, 'volume': 0.0, 'seconds': 2.0}
    ]);
    await key(LogicalKeyboardKey.keyS);
    expect(all('stop'), [
      {'voice': music}
    ]);

    // The same samples twice are sent once.
    await key(LogicalKeyboardKey.enter);
    await key(LogicalKeyboardKey.enter);
    expect(all('load').length, 3);
    expect([for (final a in all('play').skip(2)) (a['volume'], a['loop'])], [(0.6, false), (0.6, false)]);
  });
}
