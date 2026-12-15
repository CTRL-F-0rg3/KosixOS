#ifndef KOSIX_PGALLOC_TAG_H
#define KOSIX_PGALLOC_TAG_H

/* Allocation tagging is not implemented: the hooks compile to nothing. */
#define pgalloc_tag_add(phys, pages) ((void)(phys), (void)(pages))
#define pgalloc_tag_sub(phys, pages) ((void)(phys), (void)(pages))

#endif
