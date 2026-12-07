#ifndef KOSIX_MMAP_LOCK_H
#define KOSIX_MMAP_LOCK_H

struct mm_struct;
static inline void mmap_read_lock(struct mm_struct *mm) { (void)mm; }
static inline void mmap_read_unlock(struct mm_struct *mm) { (void)mm; }

#endif /* KOSIX_MMAP_LOCK_H */
