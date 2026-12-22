; kboot, sektor startowy (MBR) dla BIOS-u. Zajmuje tylko pierwsze 440 bajtów sektora 0:
; podpis dysku i tablica partycji zostają nietknięte. Wczytuje etap 2 (kboot-bios.sys)
; spod LBA zapisanego przez kboot-install i skacze do niego pod 0x8000.

format binary
org 0x7C00
use16

BOOT_INFO = 0x0500
LOAD_SEGMENT = 0x0800
CHUNK = 64

start:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    sti
    cld
    jmp 0:.flat
.flat:
    mov [boot_drive], dl

    ; rozszerzony odczyt int 13h (LBA) jest konieczny
    mov ah, 0x41
    mov bx, 0x55AA
    int 0x13
    jc no_extensions
    cmp bx, 0xAA55
    jne no_extensions

    mov eax, dword [stage_lba]
    mov dword [dap_lba], eax
    mov eax, dword [stage_lba + 4]
    mov dword [dap_lba + 4], eax
    mov word [dap_segment], LOAD_SEGMENT
    mov cx, [stage_sectors]
    test cx, cx
    jz not_installed

.next:
    test cx, cx
    jz .done
    mov bx, cx
    cmp bx, CHUNK
    jbe .count
    mov bx, CHUNK
.count:
    mov [dap_count], bx
    push cx
    push bx
    mov si, dap
    mov dl, [boot_drive]
    mov ah, 0x42
    int 0x13
    pop bx
    pop cx
    jc read_error
    sub cx, bx
    movzx eax, bx
    add dword [dap_lba], eax
    adc dword [dap_lba + 4], 0
    shl bx, 5
    add [dap_segment], bx
    jmp .next

.done:
    mov dl, [boot_drive]
    jmp 0:0x8000

no_extensions:
    mov si, message_extensions
    jmp fail
not_installed:
    mov si, message_install
    jmp fail
read_error:
    mov si, message_read
fail:
    lodsb
    test al, al
    jz .halt
    mov ah, 0x0E
    mov bx, 7
    int 0x10
    jmp fail
.halt:
    cli
    hlt
    jmp .halt

message_extensions db 'kboot: BIOS bez odczytu LBA', 0
message_install db 'kboot: uruchom kboot-install', 0
message_read db 'kboot: blad odczytu dysku', 0

boot_drive db 0

align 4
dap:
    db 0x10, 0
dap_count dw 0
dap_offset dw 0
dap_segment dw 0
dap_lba dq 0

; Pola uzupełniane przez kboot-install (stałe przesunięcia w sektorze).
times 0x1A0 - ($ - $$) db 0
stage_lba dq 0
stage_sectors dw 0

times 440 - ($ - $$) db 0
