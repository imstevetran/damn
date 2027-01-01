import 'package:flutter_test/flutter_test.dart';
import 'package:frame_fails/main.dart' as app;

const frame = Duration(microseconds: 16667);

/// tests/screens/frame_fails.dnx: a frame that fails is told to app.onError.
void main() {
  testWidgets('a frame that fails is told, with its line', (tester) async {
    app.main();
    await tester.pump(frame);
    await tester.pump(frame);
    expect(find.text('Told: nothing yet'), findsOneWidget);
    await tester.tap(find.text('Break'));
    await tester.pump(frame);
    await tester.pump(frame);
    await tester.pump(frame);
    expect(find.text('Told: panic: position 7 is outside the list (it has 2 items), frame_fails.dnx 16'), findsOneWidget);
  });
}
