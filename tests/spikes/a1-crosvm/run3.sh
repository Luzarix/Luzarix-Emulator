#!/bin/bash
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Spike boot 2: Cuttlefish hvc layout (lvb/1 rev 1), 2D GPU. Usage: run2.sh <seconds> <boot_devices>
DEV=${LUZARIX_DEV_ROOT:-$HOME/LuzarixDev}             # the dev root (ADR 0025)
HERE=$(cd "$(dirname "$0")" && pwd)
S=$(cygpath -u "$DEV/spike/cf-16968706")
W=$(cygpath -m "$DEV/spike/cf-16968706")
CROSVM=${CROSVM:-$(cygpath -u "$DEV/cargo-target-crosvm-input/release/crosvm.exe")}
python "$HERE/make_initrd.py" "$2"
rm -f $S/serial.log $S/hvc0.log $S/logcat.log
HVC=()
for i in $(seq 0 19); do
  n=$((i + 1))
  case $i in
    0) HVC+=(--serial "type=file,hardware=virtio-console,num=$n,path=$W/hvc0.log") ;;
    2) HVC+=(--serial "type=file,hardware=virtio-console,num=$n,path=$W/logcat.log") ;;
    18|19) HVC+=(--serial "type=namedpipe,hardware=virtio-console,num=$n,path=\\\\.\\pipe\\luzspike-hvc$i") ;;
    *) HVC+=(--serial "type=sink,hardware=virtio-console,num=$n") ;;
  esac
done
python "$HERE/vsock_stub.py" luzspike 6900 6600 > $S/vsock_stub.log 2>&1 &
STUB=$!
python "$HERE/sensors_stub.py" '\\.\pipe\luzspike-hvc18' '\\.\pipe\luzspike-hvc19' > $S/sensors_stub.log 2>&1 &
SENSORS=$!
: > $S/console.in
python "$HERE/console_bridge.py" '\\.\pipe\luzspike-ttyS0' "$W/serial.log" "$W/console.in" &
CONSOLE=$!
: > $S/input.in
python "$HERE/input_feeder.py" '\\.\pipe\luzspike-touch' '\\.\pipe\luzspike-kbd' "$W/input.in" > $S/input_feeder.log 2>&1 &
FEEDER=$!
START=$(date +%s.%N)
timeout $1 "$CROSVM" --log-level info run-mp --hypervisor whpx --disable-sandbox \
  --cpus 2 --mem 2048 --no-balloon --host-guid luzspike \
  --serial "type=namedpipe,path=\\\\.\\pipe\\luzspike-ttyS0,num=1,console=true,earlycon=true" \
  "${HVC[@]}" \
  --block "path=$W/os_disk.img" \
  ${EXTRA_BLOCK:+--block "path=$EXTRA_BLOCK,ro=true"} \
  --gpu "backend=2d,width=720,height=1280" \
  --input 'multi-touch[path=\\.\pipe\luzspike-touch,width=720,height=1280,name=Luzarix Touchscreen]' \
  --input 'keyboard[path=\\.\pipe\luzspike-kbd]' \
  --initrd "$W/boot/initrd.img" \
  -p "$(cat $S/boot/cmdline.txt) console=ttyS0 earlycon=uart8250,io,0x3f8" \
  "$W/boot/kernel" > $S/crosvm.log 2>&1
echo "crosvm exit=$? started=$START"
kill $STUB $SENSORS $CONSOLE $FEEDER 2>/dev/null
