// The app going to the background and back (screen.hidden, screen.onShow),
// and storage.session.
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:away/elysium_rt.dart' as ely;
import 'package:away/main.dart' as app;

void main() {
  testWidgets('knows when it is away', (tester) async {
    SharedPreferences.setMockInitialValues({});
    await app.main();
    await tester.pumpAndSettle();
    expect(find.text('Step 1'), findsOneWidget);
    expect(find.text('Here'), findsOneWidget);
    await tester.tap(find.text('Next'));
    await tester.pumpAndSettle();
    expect(find.text('Step 2'), findsOneWidget);
    for (final s in [AppLifecycleState.inactive, AppLifecycleState.hidden]) {
      tester.binding.handleAppLifecycleStateChanged(s);
    }
    expect(ely.call('screen', 'hidden', const []), isTrue);
    for (final s in [AppLifecycleState.inactive, AppLifecycleState.resumed]) {
      tester.binding.handleAppLifecycleStateChanged(s);
    }
    await tester.pumpAndSettle();
    expect(find.text('Here'), findsOneWidget);
    expect(find.text('Back 1 times'), findsOneWidget);
  });
}
