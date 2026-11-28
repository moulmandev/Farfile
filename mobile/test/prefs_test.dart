// The preferences file: saves that overlap must neither fail nor leave
// anything but the last one.

import 'dart:io';

import 'package:farfile/src/prefs.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('saves at the same moment all go through, the last one stays', () async {
    final dir = await Directory.systemTemp.createTemp('farfile-prefs-');
    addTearDown(() => dir.delete(recursive: true));
    await Future.wait([
      for (var index = 0; index < 20; index++) Prefs(lastSyncAt: index).save(dir),
    ]);
    expect((await Prefs.load(dir)).lastSyncAt, 19);
    final left = dir.listSync().map((entry) => entry.path.split(Platform.pathSeparator).last);
    expect(left, ['app-prefs.json'], reason: 'no temporary file left behind');
  });
}
