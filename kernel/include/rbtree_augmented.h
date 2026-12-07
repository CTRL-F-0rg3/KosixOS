#ifndef KOSIX_RBTREE_AUGMENTED_H
#define KOSIX_RBTREE_AUGMENTED_H

#include "rbtree.h"

struct rb_root_cached {
	struct rb_root rb_root;
	struct rb_node *rb_leftmost;
};

#define RB_ROOT_CACHED (struct rb_root_cached) { { NULL }, NULL }

static inline struct rb_node *rb_first_cached(const struct rb_root_cached *root) {
	return root->rb_leftmost;
}

#endif /* KOSIX_RBTREE_AUGMENTED_H */
