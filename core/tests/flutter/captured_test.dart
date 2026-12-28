import 'package:flutter/widgets.dart' show Size;
import 'package:flutter_test/flutter_test.dart';
import 'package:captured/main.dart';
import 'package:captured/elysium_ui.dart' as ui;

void main() {
  testWidgets('screen.capture gives the app as a PNG', (tester) async {
    // The image module's tables are top-level values, which main sets up.
    elysiumInit();
    // A small screen: the PNG is decoded in Elysium, in the test's debug build.
    tester.view.physicalSize = const Size(500, 400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(ui.ElysiumApp(home: Captured()));
    await tester.pump();
    expect(find.text('Captured: not yet'), findsOneWidget);
    // The picture is taken after the next frame, on real time (not the
    // test's fake clock), so the tap is made in runAsync too.
    await tester.runAsync(() async {
      await tester.tap(find.text('Capture'));
      await tester.pump();
      for (var i = 0; i < 100 && find.text('Captured: not yet').evaluate().isNotEmpty; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 100));
        await tester.pump();
      }
    });
    await tester.pump();
    expect(find.text('Captured: #ff0000ff true'), findsOneWidget);
  });
}
