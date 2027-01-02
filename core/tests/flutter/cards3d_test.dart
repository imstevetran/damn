import 'dart:ui' show Size;
import 'package:flutter_test/flutter_test.dart';
import 'package:cards3d/main.dart' as app;
import 'package:cards3d/elysium_ui.dart' as ui;

const frame = Duration(microseconds: 16667);

int triangles() => int.parse(ui.gameDrawn.firstWhere((d) => d.startsWith('3d ')).split(' ')[1]);

void main() {
  testWidgets('cards and puffs are drawn once their picture has loaded', (tester) async {
    tester.view.physicalSize = const Size(640, 400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    app.main();
    await tester.pump(frame);
    await tester.pump(frame);
    expect(ui.gameDrawn, contains('card cards.png 0 0 64 64 -2 0 1 2.4'));
    final before = triangles();
    for (var i = 0; i < 40 && triangles() == before; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
      await tester.pump(frame);
    }
    // The near tree, the trees of the wood in sight and nine puffs, two
    // triangles each.
    expect(triangles() - before, greaterThan(300));
    // The near tree stands up, 2.4 m tall, 6 m from the eye.
    final tree = ui.gameTriangles3d.where((t) {
      final ys = [t[1], t[3], t[5]], xs = [t[0], t[2], t[4]];
      final tall = ys.reduce((a, b) => a > b ? a : b) - ys.reduce((a, b) => a < b ? a : b);
      return tall > 120 && tall < 160 && xs.every((x) => x > 100 && x < 300);
    });
    expect(tree, isNotEmpty);
  });
}
