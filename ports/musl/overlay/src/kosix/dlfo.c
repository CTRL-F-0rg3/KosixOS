#define _GNU_SOURCE
#include <elf.h>
#include <link.h>
#include <stdint.h>

struct dl_find_object {
	unsigned long long dlfo_flags;
	void *dlfo_map_start;
	void *dlfo_map_end;
	void *dlfo_link_map;
	void *dlfo_eh_frame;
	unsigned long long reserved[7];
};

struct query {
	uintptr_t pc;
	struct dl_find_object *out;
	int found;
};

static int visit(struct dl_phdr_info *info, size_t size, void *data)
{
	(void)size;
	struct query *q = data;
	uintptr_t lo = UINTPTR_MAX, hi = 0, eh = 0;
	for (int i = 0; i < info->dlpi_phnum; i++) {
		const ElfW(Phdr) *ph = &info->dlpi_phdr[i];
		uintptr_t start = info->dlpi_addr + ph->p_vaddr;
		if (ph->p_type == PT_LOAD) {
			if (start < lo) lo = start;
			if (start + ph->p_memsz > hi) hi = start + ph->p_memsz;
		} else if (ph->p_type == PT_GNU_EH_FRAME) {
			eh = start;
		}
	}
	if (q->pc < lo || q->pc >= hi) return 0;
	*q->out = (struct dl_find_object){0};
	q->out->dlfo_map_start = (void *)lo;
	q->out->dlfo_map_end = (void *)hi;
	q->out->dlfo_eh_frame = (void *)eh;
	q->found = eh != 0;
	return 1;
}

int _dl_find_object(void *pc, struct dl_find_object *out)
{
	struct query q = {(uintptr_t)pc, out, 0};
	dl_iterate_phdr(visit, &q);
	return q.found ? 0 : -1;
}
