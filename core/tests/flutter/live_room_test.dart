import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
import 'package:live_room/main.dart';
import 'package:live_room/elysium_rt.dart' as ely;
import 'package:live_room/elysium_ui.dart' as ui;

// `websocket` in a Flutter app: the room's words come to listen, what the
// app says before it has connected goes once it does, and either end can
// close it.
void main() {
  testWidgets('joins a room over a WebSocket', (tester) async {
    await tester.runAsync(() => HttpOverrides.runZoned(() async {
      final heard = <String>[];
      final server = await HttpServer.bind('127.0.0.1', 0);
      server.listen((req) async {
        final ws = await WebSocketTransformer.upgrade(req);
        ws.add('welcome');
        ws.listen((m) {
          heard.add('$m');
          ws.add('you: $m');
        }, onDone: () => heard.add('(left)'));
      });
      Future<void> until(bool Function() done) async {
        for (var i = 0; i < 200 && !done(); i++) {
          await Future<void>.delayed(const Duration(milliseconds: 20));
          await tester.pump();
        }
      }

      bool shows(String t) => find.text(t).evaluate().isNotEmpty;
      ely.call('nav', 'go', ['/?port=${server.port}']);
      await tester.pumpWidget(ui.ElysiumApp(home: Room()));
      await tester.pump();
      await tester.tap(find.text('Say hello'));
      await until(() => shows('welcome') && shows('you: hello from the page'));
      expect(find.text('welcome'), findsOneWidget);
      expect(find.text('you: hello from the page'), findsOneWidget);
      await tester.tap(find.text('Leave'));
      await until(() => heard.contains('(left)') && shows('(the room closed)'));
      expect(heard, ['hello from the page', '(left)']);
      expect(find.text('(the room closed)'), findsOneWidget);
      await server.close(force: true);
    }, createHttpClient: null));
  });
}
