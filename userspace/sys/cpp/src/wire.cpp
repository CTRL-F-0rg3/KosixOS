#include <stdio.h>

#include "kosix/sys.h"
#include "sys/wire.hpp"

namespace sys::wire {

enum : uint64_t {
	RQ_HELLO = 1, RQ_CREATE, RQ_COMMIT, RQ_TITLE, RQ_DESTROY, RQ_GRAB, RQ_CURSOR, RQ_DECOR, RQ_AREA, RQ_BIND, RQ_WM, RQ_INFO, RQ_INPUT, RQ_WINDOWS
};
enum : uint64_t { EV_CONFIGURE = 1, EV_POINTER, EV_KEY, EV_CLOSE, EV_STATE, EV_BIND, EV_SUPER, EV_WINDOWS };
enum : uint64_t { PTR_MOVE = 0, PTR_DOWN, PTR_UP, PTR_SCROLL, PTR_LEAVE };

static uint64_t pair(int a, int b) { return (uint64_t)(uint32_t)a | (uint64_t)(uint32_t)b << 32; }

static void pack_text(const char *s, uint64_t *out, int words)
{
	char bytes[48] = {};
	size_t len = min(strlen(s), (size_t)words * 8);
	while (len > 0 && (s[len] & 0xC0) == 0x80)
		len--;
	memcpy(bytes, s, len);
	memcpy(out, bytes, (size_t)words * 8);
}

static Str unpack_text(const uint64_t *regs, int words)
{
	char bytes[49] = {};
	memcpy(bytes, regs, (size_t)words * 8);
	return Str(bytes);
}

bool Connection::request(uint64_t label, const uint64_t *regs, int n, kx_msg *reply)
{
	kx_msg msg{}, local;
	msg.label = label;
	for (int i = 0; i < n && i < KX_MSG_REGS; i++)
		msg.regs[i] = regs[i];
	if (!reply)
		reply = &local;
	return kx_call(server_, &msg, reply) && reply->label == 0;
}

bool Connection::connect(bool shell)
{
	if (server_)
		return true;
	char name[32];
	snprintf(name, sizeof name, "wc%ld", kx_pid());
	events_ = kx_endpoint_create(name);
	if (!events_)
		return false;
	server_ = kx_endpoint_wait("wire");
	uint64_t hello = shell ? 1 : 0;
	kx_msg reply;
	if (!request(RQ_HELLO, &hello, 1, &reply)) {
		kx_endpoint_destroy(events_);
		server_ = 0;
		return false;
	}
	width_ = (int)reply.regs[0];
	height_ = (int)reply.regs[1];
	return true;
}

bool Connection::create(Surface &s, Role role, int w, int h, int min_w, int min_h)
{
	if (!kx_shm_create(&s.shm, (size_t)width_ * height_ * 4))
		return false;
	uint64_t regs[] = {role, s.shm.id, (uint64_t)w, (uint64_t)h, pair(min_w, min_h)};
	kx_msg reply;
	if (!request(RQ_CREATE, regs, 5, &reply)) {
		kx_shm_unmap(&s.shm);
		return false;
	}
	s.id = reply.regs[0];
	s.width = w;
	s.height = h;
	s.stride = width_;
	return true;
}

void Connection::commit(Surface &s, Rect r)
{
	uint64_t regs[] = {s.id, (uint64_t)r.x, (uint64_t)r.y, (uint64_t)r.w, (uint64_t)r.h, pair(s.width, s.height)};
	request(RQ_COMMIT, regs, 6);
}

void Connection::title(Surface &s, const char *t)
{
	uint64_t regs[6] = {s.id};
	pack_text(t, regs + 1, 5);
	request(RQ_TITLE, regs, 6);
}

void Connection::destroy(Surface &s)
{
	request(RQ_DESTROY, &s.id, 1);
	kx_shm_unmap(&s.shm);
	s.id = 0;
}

void Connection::grab(Surface &s, int level)
{
	uint64_t regs[] = {s.id, (uint64_t)level};
	request(RQ_GRAB, regs, 2);
}

void Connection::cursor(Surface &s, Cursor c)
{
	uint64_t regs[] = {s.id, c};
	request(RQ_CURSOR, regs, 2);
}

void Connection::decor(const Decor &d)
{
	uint32_t w[12] = {d.glass, d.surface, d.border, d.text, d.text_dim, d.shadow, d.close, d.minimize, d.maximize, d.accent, d.idle,
			  (uint32_t)d.radius | (uint32_t)d.blur << 8 | (uint32_t)d.flags << 16};
	uint64_t regs[6];
	for (int i = 0; i < 6; i++)
		regs[i] = (uint64_t)w[2 * i] | (uint64_t)w[2 * i + 1] << 32;
	request(RQ_DECOR, regs, 6);
}

void Connection::area(Rect r, int gap)
{
	uint64_t regs[] = {(uint64_t)r.x, (uint64_t)r.y, (uint64_t)r.w, (uint64_t)r.h, (uint64_t)gap};
	request(RQ_AREA, regs, 5);
}

void Connection::bind(uint64_t index, uint8_t mods, uint16_t usage)
{
	uint64_t regs[] = {index, mods, usage};
	request(RQ_BIND, regs, 3);
}

void Connection::wm(Wm op, uint64_t window, uint64_t arg)
{
	uint64_t regs[] = {op, window, arg};
	request(RQ_WM, regs, 3);
}

Str Connection::title_of(uint64_t window)
{
	kx_msg reply;
	return request(RQ_INFO, &window, 1, &reply) ? unpack_text(reply.regs + 1, 5) : Str();
}

Vec<WindowInfo> Connection::windows()
{
	Vec<WindowInfo> out;
	for (uint64_t index = 0;; index++) {
		kx_msg r;
		if (!request(RQ_WINDOWS, &index, 1, &r))
			break;
		WindowInfo w;
		w.id = r.regs[0];
		w.owner = r.regs[1];
		w.workspace = (int)r.regs[2];
		w.focused = r.regs[3] & 1;
		w.minimized = r.regs[3] & 2;
		w.maximized = r.regs[3] & 4;
		w.title = title_of(w.id);
		out.push(static_cast<WindowInfo &&>(w));
		if (index + 1 >= r.regs[4])
			break;
	}
	return out;
}

bool Connection::next(Event &e, uint64_t timeout_ms)
{
	kx_msg m;
	e = Event{};
	bool got = timeout_ms == 0 ? kx_try_recv(events_, &m) : kx_recv(events_, &m, timeout_ms);
	if (!got)
		return false;
	const uint64_t *r = m.regs;
	e.surface = r[0];
	switch (m.label) {
	case EV_CONFIGURE:
		e.type = EventType::Configure;
		e.width = (int)r[1], e.height = (int)r[2], e.flags = r[3];
		break;
	case EV_POINTER:
		e.x = (int32_t)r[2], e.y = (int32_t)r[3];
		switch (r[1]) {
		case PTR_DOWN:
			e.type = EventType::PointerDown, e.button = (int)r[4], e.double_click = r[5] & 1;
			break;
		case PTR_UP:
			e.type = EventType::PointerUp;
			break;
		case PTR_SCROLL:
			e.type = EventType::Scroll, e.scroll = (int32_t)r[4];
			break;
		case PTR_LEAVE:
			e.type = EventType::Leave;
			break;
		default:
			e.type = EventType::PointerMove, e.held = r[5] & 2;
		}
		break;
	case EV_KEY:
		e.type = EventType::Key;
		e.key = (uint16_t)r[1], e.pressed = r[2] & 1, e.repeat = r[2] & 2;
		e.text = r[3] == UINT64_MAX ? 0 : (uint32_t)r[3];
		e.mods = (uint8_t)r[4];
		break;
	case EV_CLOSE:
		e.type = EventType::Close;
		break;
	case EV_STATE:
		e.type = EventType::State;
		state_ = {r[0], (int)r[1], (uint32_t)r[2], r[3] != 0, (int)r[4]};
		break;
	case EV_BIND:
		e.type = EventType::Bind, e.bind = r[0];
		break;
	case EV_SUPER:
		e.type = EventType::Super;
		break;
	case EV_WINDOWS:
		e.type = EventType::Windows;
		break;
	}
	return true;
}

}
