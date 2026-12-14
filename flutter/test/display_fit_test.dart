import 'package:flutter_hbb/utils/display_fit.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('Retina points and Windows pixels target the same remote raster', () {
    expect(displayModeForSize(1512, 982, localScale: 2, remoteScale: 1),
        (3024, 1964));
    expect(displayModeForSize(3840, 2160, localScale: 1, remoteScale: 2),
        (1920, 1080));
    expect(displayModeForSize(1600, 900, localScale: 1.5, remoteScale: 2),
        (1200, 675));
    expect(displayModeForSize(0, 982, localScale: 2, remoteScale: 1), isNull);
    expect(displayModeForSize(800, 600, localScale: 1, remoteScale: 0), isNull);
  });

  test('nearest mode respects aspect, orientation and the supported list', () {
    const modes = [(3840, 2160), (2560, 1600), (1920, 1080), (0, 0)];
    DisplayMode? choose(DisplayMode target, {bool virtual = false}) =>
        bestDisplayMode(target, modes,
            virtualDisplay: virtual, allowNearest: true);
    expect(choose((3024, 1964)), (2560, 1600));
    expect(choose((1920, 1080)), (1920, 1080));
    expect(choose((3024, 1964), virtual: true), (3024, 1964));
    expect(choose((1080, 1920)), isNull);
    expect(
        bestDisplayMode((1512, 982), modes,
            virtualDisplay: false, allowNearest: false),
        isNull);
  });

  test('downscaled edges follow the picture inside the black bars', () {
    // 3840x2160 in 1600x1000 leaves 50 logical pixels above and below.
    const scale = 1600 / 3840;
    expect(remoteAxis(949 - 50, 2160, scale), 2159);
    expect(remoteAxis(500 - 50, 2160, scale), 1080);
    expect(remoteAxis(0, 3840, scale), 0);
    expect(remoteAxis(1599, 3840, scale), 3839);
    expect(remoteAxis(1600, 3840, scale), 3840);
    expect(remoteAxis(100, 3840, 2), 50);
    expect(remoteAxis(800, 3840, scale) - 3840, -1920);
  });
}
