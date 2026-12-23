#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#include "kosix/sys.h"
#include "kosix/ui.h"

#define SERVER_ENDPOINT "wire"

enum {
	RQ_HELLO = 1,
	RQ_CREATE = 2,
	RQ_COMMIT = 3,
	RQ_TITLE = 4,
	RQ_DESTROY = 5,
	RQ_GRAB = 6,
	RQ_ICON = 20,
};

enum {
	EV_CONFIGURE = 1,
	EV_POINTER = 2,
	EV_KEY = 3,
	EV_CLOSE = 4,
};

enum {
	PTR_MOVE = 0,
	PTR_DOWN = 1,
	PTR_UP = 2,
	PTR_SCROLL = 3,
	PTR_LEAVE = 4,
	PTR_RELATIVE = 5,
};

#define REPLY_OK 0
#define ROLE_TOPLEVEL 0
#define KEY_PRESSED 1
#define KEY_REPEAT 2
#define NO_TEXT UINT64_MAX
#define TITLE_REGS 5
#define MIN_WINDOW_SIZE 64

static struct {
	kx_endpoint server;
	kx_endpoint events;
	int width;
	int height;
} conn;

static uint64_t pack_pair(int a, int b)
{
	return (uint64_t)(uint32_t)a | (uint64_t)(uint32_t)b << 32;
}

static bool request(uint64_t label, const uint64_t *regs, int count, struct kx_msg *reply)
{
	struct kx_msg msg;
	struct kx_msg local;
	memset(&msg, 0, sizeof msg);
	msg.label = label;
	for (int i = 0; i < count && i < KX_MSG_REGS; i++)
		msg.regs[i] = regs[i];
	if (reply == NULL)
		reply = &local;
	return kx_call(conn.server, &msg, reply) && reply->label == REPLY_OK;
}

bool kx_ui_connect(void)
{
	if (conn.server != 0)
		return true;
	char name[32];
	/* the window server finds this endpoint by the id of the calling thread */
	snprintf(name, sizeof name, "wc%ld", kx_tid());
	conn.events = kx_endpoint_create(name);
	if (conn.events == 0)
		return false;
	conn.server = kx_endpoint_wait(SERVER_ENDPOINT);
	uint64_t hello = 0;
	struct kx_msg reply;
	if (!request(RQ_HELLO, &hello, 1, &reply)) {
		kx_endpoint_destroy(conn.events);
		conn.server = 0;
		return false;
	}
	conn.width = (int)reply.regs[0];
	conn.height = (int)reply.regs[1];
	return true;
}

int kx_ui_screen_width(void)
{
	return conn.width;
}

int kx_ui_screen_height(void)
{
	return conn.height;
}

bool kx_window_open(struct kx_window *w, int width, int height, const char *title)
{
	memset(w, 0, sizeof *w);
	if (!kx_ui_connect())
		return false;
	if (!kx_shm_create(&w->shm, (size_t)conn.width * conn.height * 4))
		return false;
	uint64_t regs[5] = {ROLE_TOPLEVEL, w->shm.id, (uint64_t)width, (uint64_t)height,
			    pack_pair(MIN_WINDOW_SIZE, MIN_WINDOW_SIZE)};
	struct kx_msg reply;
	if (!request(RQ_CREATE, regs, 5, &reply)) {
		kx_shm_unmap(&w->shm);
		return false;
	}
	w->surface = reply.regs[0];
	w->canvas = (struct kx_canvas){w->shm.addr, width, height, conn.width};
	if (title != NULL)
		kx_window_set_title(w, title);
	return true;
}

void kx_window_close(struct kx_window *w)
{
	uint64_t id = w->surface;
	request(RQ_DESTROY, &id, 1, NULL);
	kx_shm_unmap(&w->shm);
	w->closed = true;
}

void kx_window_set_title(struct kx_window *w, const char *title)
{
	uint64_t regs[1 + TITLE_REGS] = {w->surface};
	size_t len = strlen(title);
	if (len > TITLE_REGS * 8)
		len = TITLE_REGS * 8;
	memcpy(&regs[1], title, len);
	request(RQ_TITLE, regs, 1 + TITLE_REGS, NULL);
}

void kx_window_set_icon(struct kx_window *w, const char *path)
{
	uint64_t regs[1 + TITLE_REGS] = {w->surface};
	size_t len = strlen(path);
	if (len > TITLE_REGS * 8)
		return;
	memcpy(&regs[1], path, len);
	request(RQ_ICON, regs, 1 + TITLE_REGS, NULL);
}

/* QOI with every pixel as a literal RGBA op: no compression, a few lines. */
static bool write_qoi(const char *path, const uint32_t *argb, int width, int height)
{
	FILE *f = fopen(path, "wb");
	if (!f)
		return false;
	unsigned char head[14] = {'q', 'o', 'i', 'f',
				  (unsigned char)(width >> 24), (unsigned char)(width >> 16), (unsigned char)(width >> 8), (unsigned char)width,
				  (unsigned char)(height >> 24), (unsigned char)(height >> 16), (unsigned char)(height >> 8), (unsigned char)height,
				  4, 0};
	fwrite(head, 1, sizeof(head), f);
	for (long i = 0; i < (long)width * height; i++) {
		uint32_t c = argb[i];
		unsigned char op[5] = {0xFF, (unsigned char)(c >> 16), (unsigned char)(c >> 8), (unsigned char)c, (unsigned char)(c >> 24)};
		fwrite(op, 1, sizeof(op), f);
	}
	static const unsigned char end[8] = {0, 0, 0, 0, 0, 0, 0, 1};
	fwrite(end, 1, sizeof(end), f);
	return fclose(f) == 0;
}

void kx_window_set_icon_pixels(struct kx_window *w, const uint32_t *argb, int width, int height)
{
	if (width <= 0 || height <= 0 || width > 1024 || height > 1024)
		return;
	char path[40];
	mkdir("/tmp/ikony", 0777);
	snprintf(path, sizeof(path), "/tmp/ikony/%d-%llu.qoi", (int)getpid(), (unsigned long long)w->surface);
	if (write_qoi(path, argb, width, height))
		kx_window_set_icon(w, path);
}

void kx_window_present_rect(struct kx_window *w, int x, int y, int width, int height)
{
	uint64_t regs[6] = {w->surface, (uint64_t)x, (uint64_t)y, (uint64_t)width, (uint64_t)height,
			    pack_pair(w->canvas.width, w->canvas.height)};
	request(RQ_COMMIT, regs, 6, NULL);
}

void kx_window_grab(struct kx_window *w, enum kx_grab mode)
{
	uint64_t regs[2] = {w->surface, (uint64_t)mode};
	request(RQ_GRAB, regs, 2, NULL);
}

void kx_window_present(struct kx_window *w)
{
	kx_window_present_rect(w, 0, 0, w->canvas.width, w->canvas.height);
}

static void decode_pointer(const struct kx_msg *m, struct kx_event *ev)
{
	ev->x = (int32_t)m->regs[2];
	ev->y = (int32_t)m->regs[3];
	switch (m->regs[1]) {
	case PTR_DOWN:
		ev->type = KX_EVENT_POINTER_DOWN;
		ev->button = (int)m->regs[4];
		break;
	case PTR_UP:
		ev->type = KX_EVENT_POINTER_UP;
		ev->button = (int)m->regs[4];
		break;
	case PTR_SCROLL:
		ev->type = KX_EVENT_SCROLL;
		ev->scroll = (int32_t)m->regs[4];
		ev->scroll_x = (int32_t)m->regs[5];
		break;
	case PTR_RELATIVE:
		ev->type = KX_EVENT_POINTER_RELATIVE;
		break;
	case PTR_MOVE:
		ev->type = KX_EVENT_POINTER_MOVE;
		break;
	default:
		ev->type = KX_EVENT_NONE;
	}
}

static void decode_key(const struct kx_msg *m, struct kx_event *ev)
{
	ev->type = KX_EVENT_KEY;
	ev->key = (uint16_t)m->regs[1];
	ev->pressed = (m->regs[2] & KEY_PRESSED) != 0;
	ev->repeat = (m->regs[2] & KEY_REPEAT) != 0;
	ev->text = m->regs[3] == NO_TEXT ? 0 : (uint32_t)m->regs[3];
	ev->mods = (uint8_t)m->regs[4];
}

static void apply_resize(struct kx_window *w, struct kx_event *ev, const struct kx_msg *m)
{
	int width = (int)m->regs[1];
	int height = (int)m->regs[2];
	if (width <= 0 || height <= 0 || width > conn.width || height > conn.height) {
		ev->type = KX_EVENT_NONE;
		return;
	}
	w->canvas.width = width;
	w->canvas.height = height;
	ev->type = KX_EVENT_RESIZE;
	ev->width = width;
	ev->height = height;
}

bool kx_ui_next_event(struct kx_window *w, struct kx_event *ev, uint64_t timeout_ms)
{
	struct kx_msg m;
	memset(ev, 0, sizeof *ev);
	bool got = timeout_ms == 0 ? kx_try_recv(conn.events, &m) : kx_recv(conn.events, &m, timeout_ms);
	if (!got || m.regs[0] != w->surface)
		return false;
	switch (m.label) {
	case EV_CONFIGURE:
		apply_resize(w, ev, &m);
		break;
	case EV_POINTER:
		decode_pointer(&m, ev);
		break;
	case EV_KEY:
		decode_key(&m, ev);
		break;
	case EV_CLOSE:
		ev->type = KX_EVENT_CLOSE;
		w->closed = true;
		break;
	default:
		ev->type = KX_EVENT_NONE;
	}
	return ev->type != KX_EVENT_NONE;
}
