#ifndef KOSIX_PAGE_KOSIXFS_H
#define KOSIX_PAGE_KOSIXFS_H

/* KosixFS uses 4 KiB blocks: one block per page, eight 512 B sectors. */
#define KOSIXFS_BLOCK_SIZE 4096U
#define KOSIXFS_SECTORS_PER_BLOCK (KOSIXFS_BLOCK_SIZE / 512U)

#endif
