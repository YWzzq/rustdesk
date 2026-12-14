import 'dart:math' as math;

typedef DisplayMode = (int, int);

/// The window plugin reports Mac screen frames in points and Windows frames
/// in pixels. Flutter canvas sizes are always logical. macOS modes are points.
DisplayMode? displayModeForSize(double width, double height,
    {required double localScale, required double remoteScale}) {
  if (![width, height, localScale, remoteScale]
      .every((v) => v.isFinite && v > 0)) return null;
  final w = width * localScale / remoteScale;
  final h = height * localScale / remoteScale;
  if (!w.isFinite || !h.isFinite || w < 1 || h < 1) return null;
  return (w.round(), h.round());
}

/// Prefer filling the canvas without stretching, but avoid trading a large
/// loss of detail for a marginally better aspect ratio.
DisplayMode? bestDisplayMode(DisplayMode target, Iterable<DisplayMode> modes,
    {required bool virtualDisplay, required bool allowNearest}) {
  final (width, height) = target;
  if (width <= 0 || height <= 0) return null;
  if (virtualDisplay) return target;
  DisplayMode? best;
  var bestScore = double.infinity;
  for (final mode in modes) {
    if (mode == target) return mode;
    final (w, h) = mode;
    if (!allowNearest || w <= 0 || h <= 0) continue;
    if ((width - height).sign * (w - h).sign < 0) continue;
    final dx = math.log(w / width);
    final dy = math.log(h / height);
    // A 10% aspect mismatch costs about as much as a 33% linear resize.
    final score = 3 * (dx - dy).abs() + (dx + dy).abs() / 2;
    if (score < bestScore) {
      bestScore = score;
      best = mode;
    }
  }
  return best;
}

/// Account for the last physical pixel when a downscaled desktop has bars
/// on either side. [position] is relative to the image, after scrolling.
double remoteAxis(double position, double extent, double scale) {
  final remaining = extent * scale - position;
  if (scale < 1 && remaining > 0 && remaining <= 1) {
    return extent - 1;
  }
  return position / scale;
}
