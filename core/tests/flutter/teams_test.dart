import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:teams/main.dart' as app;
import 'package:teams/elysium_ui.dart' as ui;

/// examples/sprites/teams.dnx: how an Image fits, and sprites in a colour.
void main() {
  testWidgets('images fit their box, and sprites take a colour', (tester) async {
    app.main();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 17));
    final fits = tester.widgetList<Image>(find.byType(Image)).map((i) => i.fit).toList();
    expect(fits, [BoxFit.contain, BoxFit.cover, BoxFit.fill]);
    expect(ui.gameViewDrawn, contains('sprite walker.png 0 0 0 0'));
    expect(ui.gameViewDrawn, contains('sprite walker.png 0 0 64 0 #ff0000'));
    expect(ui.gameViewDrawn, contains('sprite walker.png 0 0 128 0 #0000ff'));
    expect(ui.gameViewDrawn, contains('sprite walker.png 16 0 192 0'));
    expect(ui.gameViewDrawn.any((d) => d.startsWith('sprite walker.png 0 0 320 0 turned 1.')), isTrue, reason: '${ui.gameViewDrawn}');
    expect(ui.gameViewDrawn, contains('sprite walker.png 0 0 384 0 added'));
  });
}
