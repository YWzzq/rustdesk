import 'dart:async';
import 'dart:math' as math;

import 'display_fit.dart';

/// Fit only the virtual output explicitly selected in this session. The host
/// resolves its own driver modes and owns restoration after a lost connection.
class VirtualDisplayFit {
  VirtualDisplayFit(this._send);

  final void Function(int display, int fitId, DisplayMode? mode) _send;
  Timer? _timer;
  (int, int)? _target;
  DisplayMode? _sent;
  bool get enabled => _target != null;

  void start(int display, int fitId) {
    if (display < 0 || fitId <= 0) return;
    if (_target == (display, fitId)) return;
    stop();
    _target = (display, fitId);
  }

  void checkTarget(int display, int fitId) {
    if (enabled && _target != (display, fitId)) stop();
  }

  void pause() {
    _timer?.cancel();
    _timer = null;
  }

  void stop({bool restore = true}) {
    pause();
    final target = _target;
    final changed = _sent != null;
    _target = null;
    _sent = null;
    if (restore && target != null && changed) _send(target.$1, target.$2, null);
  }

  void schedule(DisplayMode? mode, bool Function() stillActive) {
    pause();
    final target = _target;
    if (target == null || mode == null || mode == _sent) return;
    _timer = Timer(const Duration(milliseconds: 600), () {
      _timer = null;
      if (!stillActive() || target != _target) return;
      _sent = mode;
      _send(target.$1, target.$2, mode);
    });
  }
}

DisplayMode? virtualCanvasMode(double width, double height, double dpr) {
  if (!width.isFinite || !height.isFinite || width < 320 || height < 320) {
    return null;
  }
  final pixels =
      displayModeForSize(width, height, localScale: dpr, remoteScale: 1);
  if (pixels == null) return null;
  final (w, h) = pixels;
  // Preserve aspect on very large desktops and use even 4:2:0 dimensions.
  final factor = math.min(
      1.0, math.min(8192 / math.max(w, h), math.sqrt(33177600 / w / h)));
  final x = (w * factor).floor() & ~1;
  final y = (h * factor).floor() & ~1;
  return x >= 320 && y >= 320 ? (x, y) : null;
}
