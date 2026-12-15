#ifndef KOSIX_RBTREE_H
#define KOSIX_RBTREE_H

#include <stddef.h>

struct rb_node {
  unsigned long rb_parent_color;
  struct rb_node *rb_right;
  struct rb_node *rb_left;
};

struct rb_root {
  struct rb_node *rb_node;
};

#define RB_ROOT (struct rb_root){NULL}
#define rb_entry(ptr, type, member) ((type *)((char *)(ptr) - offsetof(type, member)))

#endif
