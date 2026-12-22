#!/bin/bash
# Boots a test disk in QEMU with UEFI firmware, saves the serial log and a screenshot.
#   ./run.sh aarch64|riscv64|x86_64|bios [seconds]   ->  ../build/test-aarch64/serial-<cpu>.txt, screen-<cpu>.ppm
set -e
cd "$(dirname "$0")"
cpu=${1:-x86_64}
seconds=${2:-15}
# "bios" boots the x86_64 test disk through SeaBIOS instead of OVMF
out=../build/test-${cpu/bios/x86_64}
disk=$out/disk.img
monitor=$out/monitor.sock
rm -f "$monitor" "$out/serial-$cpu.txt" "$out/screen-$cpu.ppm"
case $cpu in
    bios)
        machine=(qemu-system-x86_64 -M q35 -m 2G $([ -w /dev/kvm ] && echo -enable-kvm -cpu host)
            -drive format=raw,file="$disk") ;;
    x86_64)
        cp /usr/share/edk2/x64/OVMF_VARS.4m.fd "$out/vars.fd"
        machine=(qemu-system-x86_64 -M q35 -m 2G $([ -w /dev/kvm ] && echo -enable-kvm -cpu host)
            -drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/x64/OVMF_CODE.4m.fd
            -drive if=pflash,format=raw,file="$out/vars.fd"
            -drive format=raw,file="$disk") ;;
    aarch64)
        machine=(qemu-system-aarch64 -M virt -cpu cortex-a72 -m 2G -bios /usr/share/edk2/aa64/QEMU_EFI.fd
            -device ramfb -device qemu-xhci -device usb-kbd
            -drive if=none,id=disk,format=raw,file="$disk" -device virtio-blk-pci,drive=disk) ;;
    riscv64)
        cp /usr/share/edk2/riscv64/RISCV_VIRT_VARS.fd "$out/vars.fd"
        machine=(qemu-system-riscv64 -M virt,pflash0=code,pflash1=vars -m 2G
            -blockdev node-name=code,driver=file,filename=/usr/share/edk2/riscv64/RISCV_VIRT_CODE.fd,read-only=on
            -blockdev node-name=vars,driver=file,filename="$out/vars.fd"
            -device ramfb -device qemu-xhci -device usb-kbd
            -drive if=none,id=disk,format=raw,file="$disk" -device virtio-blk-pci,drive=disk) ;;
esac
"${machine[@]}" -display none -serial file:"$out/serial-$cpu.txt" -monitor unix:"$monitor",server,nowait -no-reboot "${@:3}" &
pid=$!
sleep "$seconds"
/usr/bin/python3 - "$monitor" "$PWD/$out/screen-$cpu.ppm" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); time.sleep(0.3)
s.sendall(f"screendump {sys.argv[2]}\n".encode()); time.sleep(1.5)
s.sendall(b"quit\n"); time.sleep(0.5)
PY
wait $pid 2>/dev/null || true
tr -d '\r' < "$out/serial-$cpu.txt" | sed 's/\x1b\[[0-9;=?]*[a-zA-Z]//g' | grep -a -v '^$' | tail -25
