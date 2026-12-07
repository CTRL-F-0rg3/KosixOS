#ifndef KOSIX_MEMPOLICY_H
#define KOSIX_MEMPOLICY_H

enum mempolicy_mode {
	MPOL_DEFAULT = 0,
	MPOL_PREFERRED,
	MPOL_BIND,
	MPOL_INTERLEAVE,
};

struct mempolicy {
	enum mempolicy_mode mode;
};

#endif /* KOSIX_MEMPOLICY_H */
