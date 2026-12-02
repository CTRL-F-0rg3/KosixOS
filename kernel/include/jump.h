#ifndef JUMP_H
#define JUMP_H

#include <stdint.h>
#include <stddef.h>


typedef struct {
    uintptr_t entry;      
    uintptr_t user_sp;    
    uintptr_t kernel_sp;
    uintptr_t arg;        
} jump_ctx_t;

void jump_set_kernel_stack(uintptr_t top);

__attribute__((noreturn)) void jump_to_user(const jump_ctx_t *ctx);

extern const uint8_t jump_test_code[];
extern const size_t  jump_test_code_size;

#endif
