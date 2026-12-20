#!/usr/bin/env bash
set -u
cd "$(dirname "$0")"

PORT=18765
BASE="http://127.0.0.1:$PORT"
TMP=$(mktemp -d)
DIR="$TMP/files"
mkdir -p "$DIR"

python3 dropx.py --dir "$DIR" --port "$PORT" --key t >"$TMP/server.log" 2>&1 &
PID=$!
FAIL=0

cleanup() {
  kill "$PID" 2>/dev/null
  wait "$PID" 2>/dev/null
  rm -rf "$TMP"
}
trap cleanup EXIT

for _ in $(seq 1 100); do
  curl -s -o /dev/null "$BASE/api/ls?key=t" && break
  sleep 0.1
done

check() {
  if [ "$2" -eq 0 ]; then
    echo "PASS $1"
  else
    echo "FAIL $1"
    FAIL=1
  fi
}

head -c 3145728 /dev/urandom > "$TMP/src.bin"
head -c 1048576 "$TMP/src.bin" > "$TMP/p1"
tail -c +1048577 "$TMP/src.bin" > "$TMP/p2"

code=$(curl -s -o /dev/null -w '%{http_code}' "$BASE/api/ls")
[ "$code" = 401 ]
check "a: request without key -> 401" $?

curl -s -o /dev/null -X PUT --data-binary @"$TMP/p1" "$BASE/api/up?name=sample.bin&offset=0&total=3145728&key=t"
resp=$(curl -s -X PUT --data-binary @"$TMP/p2" "$BASE/api/up?name=sample.bin&offset=1048576&total=3145728&key=t")
echo "$resp" | grep -q '"done": true'
done_ok=$?
cmp -s "$TMP/src.bin" "$DIR/sample.bin"
cmp_ok=$?
[ $done_ok -eq 0 ] && [ $cmp_ok -eq 0 ]
check "b: two-part upload completes and is byte-identical" $?

curl -s -o /dev/null -X PUT --data-binary @"$TMP/p1" "$BASE/api/up?name=other.bin&offset=0&total=3145728&key=t"
curl -s "$BASE/api/stat?name=other.bin&key=t" | grep -q '"partial": 1048576'
check "c: stat reports partial size 1048576" $?

code=$(curl -s -o /dev/null -w '%{http_code}' -X PUT --data-binary '0123456789' "$BASE/api/up?name=other.bin&offset=10&total=3145728&key=t")
[ "$code" = 409 ]
check "d: wrong offset -> 409" $?

resp=$(curl -s -X PUT --data-binary @"$TMP/src.bin" "$BASE/api/up?name=sample.bin&offset=0&total=3145728&key=t")
echo "$resp" | grep -q '"name": "sample (1).bin"'
name_ok=$?
cmp -s "$TMP/src.bin" "$DIR/sample (1).bin"
dup_ok=$?
[ $name_ok -eq 0 ] && [ $dup_ok -eq 0 ]
check "e: duplicate name saved as sample (1).bin" $?

ls_json=$(curl -s "$BASE/api/ls?key=t")
echo "$ls_json" | grep -q '"name": "sample.bin"' &&
  echo "$ls_json" | grep -q '"name": "sample (1).bin"' &&
  ! echo "$ls_json" | grep -q '\.part'
check "f: ls lists uploads and hides .part files" $?

curl -s -D "$TMP/hdr" -o "$TMP/slice" -H 'Range: bytes=10-19' "$BASE/f/sample.bin?key=t"
head -n1 "$TMP/hdr" | grep -q ' 206 '
is_206=$?
dd if="$TMP/src.bin" bs=1 skip=10 count=10 2>/dev/null > "$TMP/exp"
cmp -s "$TMP/exp" "$TMP/slice"
slice_ok=$?
[ $is_206 -eq 0 ] && [ $slice_ok -eq 0 ] && [ "$(wc -c < "$TMP/slice")" -eq 10 ]
check "g: range request -> 206 and exact 10-byte slice" $?

code=$(curl -s -o /dev/null -w '%{http_code}' -X PUT --data-binary '0123456789' "$BASE/api/up?name=../evil&offset=0&total=10&key=t")
[ "$code" = 400 ]
check "h: name ../evil -> 400" $?

[ "$FAIL" -eq 0 ] || exit 1
