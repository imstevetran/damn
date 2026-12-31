import 'dart:ui' show Size;
import 'package:flutter_test/flutter_test.dart';
import 'package:lines/main.dart' as app;
import 'package:lines/elysium_ui.dart' as ui;

const frame = Duration(microseconds: 16667);

/// The colour (red, green, blue, 0 to 1) of the nearest triangle drawn over the point x, y.
List<double> colorAt(double x, double y) {
  double side(double ax, double ay, double bx, double by) => (bx - ax) * (y - ay) - (by - ay) * (x - ax);
  List<double>? color;
  for (final t in ui.gameTriangles3d) {
    final s = [side(t[0], t[1], t[2], t[3]), side(t[2], t[3], t[4], t[5]), side(t[4], t[5], t[0], t[1])];
    if (s.every((v) => v >= 0) || s.every((v) => v <= 0)) color = t.sublist(6, 9);
  }
  return color ?? const [-1, -1, -1];
}

void main() {
  testWidgets('lines in 3D are drawn, hidden and dashed as natively', (tester) async {
    tester.view.physicalSize = const Size(480, 320);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    app.main();
    await tester.pump(frame);
    await tester.pump(frame);
    List<int> px(double x, double y) => [for (final v in colorAt(x, y)) (v * 255).round()];
    // The same points as native_backend.rs's test.
    expect(px(240, 117), [255, 190, 11]);
    expect(px(100, 122), [255, 0, 0]);
    expect(px(240, 122)[2], greaterThan(120));
    expect(px(145, 256), [22, 163, 74]);
    expect(px(173, 256)[0], greaterThan(150));
  });
}
