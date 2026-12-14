import 'package:flutter_hbb/utils/display_fit.dart';
import 'package:flutter_hbb/utils/virtual_display_fit.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('Retina, portrait and ultrawide canvases stay even and within budget',
      () {
    expect(virtualCanvasMode(1512, 982, 2), (3024, 1964));
    expect(virtualCanvasMode(900, 1440, 2), (1800, 2880));
    expect(virtualCanvasMode(3441, 1441, 1), (3440, 1440));
    expect(virtualCanvasMode(7680, 4320, 2), (7680, 4320));
    expect(virtualCanvasMode(200, 100, 2), isNull);
    expect(virtualCanvasMode(0, 0, 1), isNull);
    expect(virtualCanvasMode(1024, 768, double.nan), isNull);
  });

  testWidgets('coalesce resizing and restore only the virtual target once',
      (tester) async {
    final sent = <(int, int, DisplayMode?)>[];
    final fit =
        VirtualDisplayFit((index, id, mode) => sent.add((index, id, mode)));
    fit.start(0, 0);
    fit.schedule((1920, 1080), () => true);
    await tester.pump(const Duration(seconds: 1));
    expect(sent, isEmpty);
    fit.start(1, 7);
    fit.schedule((1920, 1080), () => true);
    await tester.pump(const Duration(milliseconds: 500));
    fit.schedule((2560, 1600), () => true);
    await tester.pump(const Duration(milliseconds: 599));
    expect(sent, isEmpty);
    await tester.pump(const Duration(milliseconds: 1));
    fit.schedule((2560, 1600), () => true);
    await tester.pump(const Duration(seconds: 1));
    fit.schedule((3024, 1964), () => true);
    fit.checkTarget(1, 8);
    fit.stop();
    await tester.pump(const Duration(seconds: 1));
    expect(sent, [(1, 7, (2560, 1600)), (1, 7, null)]);
  });

  testWidgets(
      'inactive tab, minimize and manual selection cancel pending changes',
      (tester) async {
    final sent = <DisplayMode?>[];
    final fit = VirtualDisplayFit((_, __, mode) => sent.add(mode));
    fit.start(1, 7);
    fit.schedule((1920, 1080), () => false);
    await tester.pump(const Duration(seconds: 1));
    fit.schedule((1920, 1080), () => true);
    fit.pause();
    await tester.pump(const Duration(seconds: 1));
    expect(sent, isEmpty);
    fit.schedule((1920, 1080), () => true);
    await tester.pump(const Duration(seconds: 1));
    fit.schedule((3024, 1964), () => true);
    fit.stop(restore: false);
    await tester.pump(const Duration(seconds: 1));
    expect(sent, [(1920, 1080)]);
  });
}
