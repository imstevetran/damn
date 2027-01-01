import 'package:flutter_test/flutter_test.dart';
import 'package:pinch/main.dart' as app;
import 'package:pinch/elysium_ui.dart' as ui;

const frame = Duration(microseconds: 16667);

/// tests/screens/pinch.dnx: a `Game` inside an app sees two fingers.
void main() {
  testWidgets('a game in an app is pinched', (tester) async {
    app.main();
    await tester.pump(frame);
    await tester.pump(frame);
    final at = tester.getTopLeft(find.byType(ui.GameView));
    final one = await tester.startGesture(at + const Offset(50, 200), pointer: 1);
    final two = await tester.startGesture(at + const Offset(150, 200), pointer: 2);
    await tester.pump(frame);
    await tester.pump(frame);
    expect(find.text('Fingers seen: 2'), findsOneWidget);
    expect(ui.gameViewDrawn, contains('rect 0 0 100 20 #ff0000'));
    await two.moveTo(at + const Offset(250, 200));
    await tester.pump(frame);
    expect(ui.gameViewDrawn, contains('rect 0 0 200 20 #ff0000'));
    expect(ui.gameViewDrawn, contains('rect 0 40 50 20 #0000ff'));
    await two.up();
    await one.up();
    await tester.pump(frame);
    expect(ui.gameViewDrawn, contains('rect 0 40 50 20 #00ff00'));
  });
}
