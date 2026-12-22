; kboot, etap 2 dla BIOS-u (ładowany przez MBR pod 0x8000, rdzeń xore leży zaraz za nim
; pod 0x10000). Włącza linię A20, mapuje 1:1 pierwsze 4 GiB stronami 2 MiB, przechodzi
; w tryb 64-bitowy i skacze do rdzenia. Rdzeń woła przerwania BIOS-u przez `bios_call`:
; procesor wraca na chwilę do trybu rzeczywistego, wykonuje `int` i wraca do trybu 64-bitowego.
;
; Pamięć poniżej 1 MiB:
;   0x0500  informacje startowe (dysk, stan przydziału pamięci)
;   0x0600  rejestry dla `bios_call`: eax ebx ecx edx esi edi ebp (po 4 B), ds es (po 2 B), eflags
;   0x0700  pakiet adresu dysku dla int 13h
;   0x1000  tablice stron (PML4, PDPT, 4 × PD)
;   0x7C00  stos trybu rzeczywistego (w dół), MBR
;   0x8000  ten etap (do 32 KiB)
;   0x10000 rdzeń kboot (xore)
;   0x70000 bufor wymiany 64 KiB (dysk, E820, VBE)
;   0x90000 wierzchołek stosu 64-bitowego

format binary
org 0x8000

BOOT_INFO = 0x0500
REGS = 0x0600
PML4 = 0x1000
PDPT = 0x2000
PD = 0x3000
CORE = 0x10000
STACK_TOP = 0x90000

use16

stage2:
    jmp near start16
    times 8 - ($ - stage2) db 0
; 0x8008: adres `bios_call` dla rdzenia
    dq bios_call
    db 'KBOOT-BIOS', 0

start16:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    cld
    mov di, BOOT_INFO
    mov cx, 0x300 / 2
    rep stosw
    mov [BOOT_INFO], dl
    sti

    ; A20: najpierw przez BIOS, potem przez port 0x92
    mov ax, 0x2401
    int 0x15
    in al, 0x92
    test al, 2
    jnz .a20
    or al, 2
    and al, 0xFE
    out 0x92, al
.a20:

    ; tablice stron: 0..4 GiB 1:1 stronami 2 MiB
    mov di, PML4
    mov cx, 0x6000 / 4
    xor eax, eax
    rep stosd
    mov dword [PML4], PDPT or 3
    mov di, PDPT
    mov eax, PD or 3
    mov cx, 4
.pdpt:
    mov [di], eax
    add eax, 0x1000
    add di, 8
    loop .pdpt
    mov di, PD
    xor eax, eax
    xor edx, edx
    mov cx, 2048
.pd:
    mov ebx, eax
    or ebx, 0x83
    mov [di], ebx
    mov [di + 4], edx
    add eax, 0x200000
    adc edx, 0
    add di, 8
    loop .pd

    ; SSE (kod z xore/LLVM go używa): CR0.MP=1, CR0.EM=0, CR4.OSFXSR i OSXMMEXCPT
    mov eax, cr0
    and eax, not (1 shl 2)
    or eax, 1 shl 1
    mov cr0, eax

    cli
    lgdt [gdtr]
    mov eax, cr4
    or eax, (1 shl 5) or (1 shl 9) or (1 shl 10)
    mov cr4, eax
    mov eax, PML4
    mov cr3, eax
    mov ecx, 0xC0000080
    rdmsr
    or eax, 1 shl 8
    wrmsr
    mov eax, cr0
    or eax, 0x80000001
    mov cr0, eax
    jmp 0x08:long_start

use64
long_start:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov fs, ax
    mov gs, ax
    mov rsp, STACK_TOP
    mov rax, [CORE]
    call rax
.halt:
    cli
    hlt
    jmp .halt

; bios_call(interrupt) — konwencja System V; rejestry dla przerwania leżą pod REGS.
bios_call:
    push rbx
    push rbp
    push r12
    push r13
    push r14
    push r15
    mov [saved_rsp], rsp
    sidt [saved_idt]
    mov [interrupt_number], dil
    push 0x18
    lea rax, [.compatibility]
    push rax
    retfq

use32
.compatibility:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov eax, cr0
    and eax, 0x7FFFFFFF
    mov cr0, eax
    mov ecx, 0xC0000080
    rdmsr
    and eax, not (1 shl 8)
    wrmsr
    jmp 0x20:.protected16

use16
.protected16:
    mov ax, 0x28
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov eax, cr0
    and eax, not 1
    mov cr0, eax
    jmp 0:.real

.real:
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    lidt [real_idt]
    mov eax, [REGS + 0]
    mov ebx, [REGS + 4]
    mov ecx, [REGS + 8]
    mov edx, [REGS + 12]
    mov esi, [REGS + 16]
    mov edi, [REGS + 20]
    mov ebp, [REGS + 24]
    push word [REGS + 28]
    push word [REGS + 30]
    pop es
    pop ds
    sti
    db 0xCD
interrupt_number db 0
    cli
    push ds
    push word 0
    pop ds
    mov [REGS + 0], eax
    mov [REGS + 4], ebx
    mov [REGS + 8], ecx
    mov [REGS + 12], edx
    mov [REGS + 16], esi
    mov [REGS + 20], edi
    mov [REGS + 24], ebp
    pop word [REGS + 28]
    mov [REGS + 30], es
    pushfd
    pop dword [REGS + 32]

    lgdt [gdtr]
    mov eax, cr0
    or eax, 1
    mov cr0, eax
    jmp dword 0x18:.protected32

use32
.protected32:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov ecx, 0xC0000080
    rdmsr
    or eax, 1 shl 8
    wrmsr
    mov eax, cr0
    or eax, 0x80000000
    mov cr0, eax
    jmp 0x08:.long

use64
.long:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov fs, ax
    mov gs, ax
    lidt [saved_idt]
    mov rsp, [saved_rsp]
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbp
    pop rbx
    ret

align 16
gdt:
    dq 0
    dq 0x00209A0000000000       ; 0x08 kod 64-bitowy
    dq 0x00CF92000000FFFF       ; 0x10 dane
    dq 0x00CF9A000000FFFF       ; 0x18 kod 32-bitowy
    dq 0x00009A000000FFFF       ; 0x20 kod 16-bitowy
    dq 0x000092000000FFFF       ; 0x28 dane 16-bitowe
gdt_end:

gdtr:
    dw gdt_end - gdt - 1
    dd gdt
    dd 0

real_idt:
    dw 0x3FF
    dd 0

align 8
saved_rsp dq 0
saved_idt:
    dw 0
    dq 0

if $ - $$ > 0x8000
    display 'stage2 is larger than 32 KiB'
    err
end if
