import 'dart:ui' show Size;
import 'package:flutter_test/flutter_test.dart';
import 'package:dialog/main.dart' as app;
import 'package:dialog/elysium_ui.dart' as ui;

void main() {
  testWidgets("a game's dialog is centred, with a soft shadow", (tester) async {
    tester.view.physicalSize = const Size(400, 300);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    app.main();
    await tester.pump(const Duration(microseconds: 16667));
    expect(tester.takeException(), isNull);
    // 200 wide, and 16 + 20 + 12 + 36 + 16 tall, in the middle.
    expect(ui.gameDrawn, contains('shadow 100 108 200 100 #000000/60 24'));
    expect(ui.gameDrawn, contains('rrect 100 100 200 100 12 #ffffff null null'));
    // The title in the middle of its line (6 letters of 12).
    expect(ui.gameDrawn, contains('text "Ready?" 164 116'));
    expect(ui.gameDrawn, contains('text "No" 140 158'));
    expect(ui.gameDrawn, contains('text "Go" 240.8 158'));
  });
}
