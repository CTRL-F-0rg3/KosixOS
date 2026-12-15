#ifndef KOSIX_UI_HPP
#define KOSIX_UI_HPP

#include "kosix/draw.h"
#include "kosix/sys.h"
#include "kosix/ui.h"

namespace kx {

using Event = kx_event;

class Canvas {
public:
	explicit Canvas(kx_canvas *raw) : raw_(raw) {}

	int width() const { return raw_->width; }
	int height() const { return raw_->height; }
	uint32_t *row(int y) { return raw_->pixels + y * raw_->stride; }

	void clear(uint32_t color) { kx_clear(raw_, color); }
	void pixel(int x, int y, uint32_t color) { kx_pixel(raw_, x, y, color); }
	void fill(int x, int y, int w, int h, uint32_t color) { kx_fill_rect(raw_, x, y, w, h, color); }
	void rect(int x, int y, int w, int h, uint32_t color) { kx_rect(raw_, x, y, w, h, color); }
	void line(int x0, int y0, int x1, int y1, uint32_t color) { kx_line(raw_, x0, y0, x1, y1, color); }
	void circle(int x, int y, int r, uint32_t color) { kx_fill_circle(raw_, x, y, r, color); }
	int text(int x, int y, const char *s, uint32_t color, int scale = 1) { return kx_text(raw_, x, y, s, color, scale); }
	static int text_width(const char *s, int scale = 1) { return kx_text_width(s, scale); }

private:
	kx_canvas *raw_;
};

class Window {
public:
	Window(int width, int height, const char *title) { open_ = kx_window_open(&raw_, width, height, title); }
	~Window()
	{
		if (open_ && !raw_.closed)
			kx_window_close(&raw_);
	}
	Window(const Window &) = delete;
	Window &operator=(const Window &) = delete;

	bool ok() const { return open_; }
	bool closed() const { return raw_.closed; }
	Canvas canvas() { return Canvas(&raw_.canvas); }
	int width() const { return raw_.canvas.width; }
	int height() const { return raw_.canvas.height; }
	void title(const char *t) { kx_window_set_title(&raw_, t); }
	void present() { kx_window_present(&raw_); }
	bool next_event(Event &ev, uint64_t timeout_ms = 0) { return kx_ui_next_event(&raw_, &ev, timeout_ms); }

private:
	kx_window raw_{};
	bool open_ = false;
};

inline uint64_t now_ms() { return kx_time_ms(); }
inline void sleep_ms(uint64_t ms) { kx_sleep_ms(ms); }

}

#endif
