#!/usr/bin/env bash
# Smoke test of the PopBro APK on an Android emulator (CI): install, run the
# onboarding, open a page, open the tabs / menu / AI sheets and take
# screenshots. UI elements are found through `uiautomator dump` (the
# WebView exposes its buttons with their text), so no fixed coordinates.
set -u
APK="$1"
OUT="${2:-shots}"
mkdir -p "$OUT"
PKG=com.popbro.browser

# A slow software emulator can show "isn't responding"; answer "Wait".
dismiss_anr() {
  local xy
  xy=$(find_node "^Wait$")
  if [ -n "$xy" ]; then adb shell input tap $xy; echo "ANR dialog dismissed"; echo "$1" >> "$OUT/anr.txt"; sleep 2; fi
}

shot() { sleep "${2:-2}"; dismiss_anr "$1"; adb exec-out screencap -p > "$OUT/$1.png"; echo "shot $1"; }

# center of the first node whose text or content-desc matches $1 (regex)
find_node() {
  adb shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1
  adb shell cat /sdcard/ui.xml > "$OUT/.ui.xml"
  python3 - "$1" "$OUT/.ui.xml" <<'PY'
import re, sys
pat = re.compile(sys.argv[1])
xml = open(sys.argv[2], encoding="utf-8", errors="replace").read()
for m in re.finditer(r'<node [^>]*>', xml):
    n = m.group(0)
    t = re.search(r' text="([^"]*)"', n).group(1)
    d = re.search(r' content-desc="([^"]*)"', n).group(1)
    if pat.search(t) or pat.search(d):
        b = re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', n)
        x1, y1, x2, y2 = map(int, b.groups())
        if x2 > x1 and y2 > y1:
            print((x1 + x2) // 2, (y1 + y2) // 2)
            break
PY
}

tap() {
  local xy
  for _ in 1 2 3 4 5; do
    xy=$(find_node "$1")
    if [ -n "$xy" ]; then adb shell input tap $xy; echo "tap '$1' at $xy"; return 0; fi
    sleep 2
  done
  echo "NOT FOUND: $1"
  return 1
}

adb install -r "$APK" || exit 1
adb logcat -c
adb shell monkey -p $PKG -c android.intent.category.LAUNCHER 1 >/dev/null
shot 01-start 12

tap "Let.s go" ; shot 02-look 2
tap "^Next$" ; shot 03-pin 2
for d in 1 2 3 4 5 6; do tap "^$d\$" >/dev/null; done
shot 04-confirm 3
for d in 1 2 3 4 5 6; do tap "^$d\$" >/dev/null; done
shot 05-done 8
tap "Open browser" ; shot 06-browser 4
tap "Search privately or enter address|Search or address" ; sleep 2
adb shell input text "example.com"
adb shell input keyevent 66
shot 07-page 10
tap "^Tabs$" ; shot 08-tabs 3
adb shell input keyevent 4 ; sleep 2
tap "^Menu$" ; shot 09-menu 3
adb shell input keyevent 4 ; sleep 2
tap "^AI$" ; shot 10-ai 3
adb shell input keyevent 4 ; sleep 2
adb shell input keyevent 4 ; sleep 2
shot 11-after-back 2

# lock + unlock again (app restart)
adb shell am force-stop $PKG
adb shell monkey -p $PKG -c android.intent.category.LAUNCHER 1 >/dev/null
shot 12-lock 10
for d in 1 2 3 4 5 6; do tap "^$d\$" >/dev/null; done
shot 13-unlocked 10

adb logcat -d > "$OUT/logcat.txt"
grep -E "FATAL EXCEPTION|AndroidRuntime|popbro|Tauri|RustStdoutStderr" "$OUT/logcat.txt" | tail -200 > "$OUT/logcat-popbro.txt"
if grep -q "FATAL EXCEPTION" "$OUT/logcat.txt"; then echo "APP CRASHED"; grep -A 30 "FATAL EXCEPTION" "$OUT/logcat.txt" | head -60; fi
exit 0
