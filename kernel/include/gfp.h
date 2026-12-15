#ifndef KOSIX_GFP_H
#define KOSIX_GFP_H

typedef unsigned int gfp_t;

#define __GFP_ZERO 0x1U
#define __GFP_DMA32 0x2U
#define GFP_KERNEL 0x0U
#define GFP_ATOMIC 0x0U
#define GFP_ZERO __GFP_ZERO

#endif
