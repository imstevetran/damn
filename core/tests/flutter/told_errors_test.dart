import 'package:flutter_test/flutter_test.dart';
import 'package:told_errors/main.dart';
import 'package:told_errors/elysium_ui.dart' as ui;

void main() {
  testWidgets('an error in a handler reaches app.onError', (tester) async {
    await tester.pumpWidget(ui.ElysiumApp(home: ToldErrors()));
    await tester.pump();
    expect(find.text('Told: nothing yet'), findsOneWidget);
    await tester.tap(find.text('Break'));
    expect(tester.takeException(), isNotNull);
    await tester.pump();
    expect(find.text('Told: panic: position 5 is outside the list (it has 3 items)'), findsOneWidget);
  });
}
