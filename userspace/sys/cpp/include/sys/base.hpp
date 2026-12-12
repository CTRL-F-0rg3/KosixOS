#ifndef SYS_BASE_HPP
#define SYS_BASE_HPP

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#ifdef SYS_HOSTED
#include <new>
#else
inline void *operator new(size_t, void *where) noexcept { return where; }
#endif

namespace sys {

template <class T> T min(T a, T b) { return a < b ? a : b; }
template <class T> T max(T a, T b) { return a > b ? a : b; }
template <class T> T clamp(T v, T lo, T hi) { return v < lo ? lo : v > hi ? hi : v; }
template <class T> T abs(T v) { return v < 0 ? -v : v; }
template <class T> void swap(T &a, T &b)
{
	T t = static_cast<T &&>(a);
	a = static_cast<T &&>(b);
	b = static_cast<T &&>(t);
}

template <class T> class Vec {
public:
	Vec() = default;
	Vec(const Vec &o) { *this = o; }
	Vec(Vec &&o) noexcept : data_(o.data_), size_(o.size_), cap_(o.cap_) { o.data_ = nullptr, o.size_ = o.cap_ = 0; }
	~Vec() { reset(); }

	Vec &operator=(const Vec &o)
	{
		if (this != &o) {
			clear();
			reserve(o.size_);
			for (size_t i = 0; i < o.size_; i++)
				push(o.data_[i]);
		}
		return *this;
	}

	Vec &operator=(Vec &&o) noexcept
	{
		if (this != &o) {
			reset();
			data_ = o.data_, size_ = o.size_, cap_ = o.cap_;
			o.data_ = nullptr, o.size_ = o.cap_ = 0;
		}
		return *this;
	}

	void reserve(size_t n)
	{
		if (n <= cap_)
			return;
		T *fresh = static_cast<T *>(malloc(n * sizeof(T)));
		for (size_t i = 0; i < size_; i++) {
			new (&fresh[i]) T(static_cast<T &&>(data_[i]));
			data_[i].~T();
		}
		free(data_);
		data_ = fresh;
		cap_ = n;
	}

	void push(const T &v)
	{
		if (size_ == cap_)
			reserve(cap_ ? cap_ * 2 : 8);
		new (&data_[size_++]) T(v);
	}

	void push(T &&v)
	{
		if (size_ == cap_)
			reserve(cap_ ? cap_ * 2 : 8);
		new (&data_[size_++]) T(static_cast<T &&>(v));
	}

	void resize(size_t n, const T &fill = T())
	{
		reserve(n);
		while (size_ < n)
			push(fill);
		while (size_ > n)
			data_[--size_].~T();
	}

	void remove(size_t i)
	{
		for (size_t k = i; k + 1 < size_; k++)
			data_[k] = static_cast<T &&>(data_[k + 1]);
		data_[--size_].~T();
	}

	void pop()
	{
		if (size_ > 0)
			data_[--size_].~T();
	}

	void clear()
	{
		while (size_ > 0)
			data_[--size_].~T();
	}

	T &operator[](size_t i) { return data_[i]; }
	const T &operator[](size_t i) const { return data_[i]; }
	T &back() { return data_[size_ - 1]; }
	const T &back() const { return data_[size_ - 1]; }
	size_t size() const { return size_; }
	bool empty() const { return size_ == 0; }
	T *data() { return data_; }
	const T *data() const { return data_; }
	T *begin() { return data_; }
	T *end() { return data_ + size_; }
	const T *begin() const { return data_; }
	const T *end() const { return data_ + size_; }

private:
	void reset()
	{
		clear();
		free(data_);
		data_ = nullptr;
		cap_ = 0;
	}

	T *data_ = nullptr;
	size_t size_ = 0;
	size_t cap_ = 0;
};

class Str {
public:
	Str() { chars_.push('\0'); }
	Str(const char *s) : Str() { append(s); }
	Str(const char *s, size_t n) : Str() { append(s, n); }

	Str &append(const char *s) { return append(s, strlen(s)); }
	Str &append(const char *s, size_t n)
	{
		if (!chars_.empty())
			chars_.pop();
		for (size_t i = 0; i < n; i++)
			chars_.push(s[i]);
		chars_.push('\0');
		return *this;
	}
	Str &append(const Str &s) { return append(s.c_str(), s.size()); }
	Str &operator+=(const char *s) { return append(s); }
	Str &operator+=(const Str &s) { return append(s); }

	void pop_char()
	{
		size_t n = size();
		while (n > 0 && (chars_[n - 1] & 0xC0) == 0x80)
			n--;
		truncate(n > 0 ? n - 1 : 0);
	}
	void truncate(size_t n)
	{
		chars_.resize(min(n, size()));
		chars_.push('\0');
	}
	void clear() { truncate(0); }

	const char *c_str() const { return chars_.empty() ? "" : chars_.data(); }
	size_t size() const { return chars_.empty() ? 0 : chars_.size() - 1; }
	bool empty() const { return size() == 0; }
	bool operator==(const char *s) const { return strcmp(c_str(), s) == 0; }
	bool operator==(const Str &s) const { return strcmp(c_str(), s.c_str()) == 0; }
	bool contains_ci(const char *needle) const;

	static Str format(const char *fmt, ...) __attribute__((format(printf, 1, 2)));

private:
	Vec<char> chars_;
};

struct Rect {
	int x = 0, y = 0, w = 0, h = 0;

	constexpr Rect() = default;
	constexpr Rect(int x, int y, int w, int h) : x(x), y(y), w(w), h(h) {}

	constexpr int right() const { return x + w; }
	constexpr int bottom() const { return y + h; }
	constexpr bool empty() const { return w <= 0 || h <= 0; }
	constexpr bool contains(int px, int py) const { return px >= x && py >= y && px < x + w && py < y + h; }
	constexpr Rect inset(int d) const { return {x + d, y + d, w - 2 * d, h - 2 * d}; }
	constexpr Rect outset(int d) const { return inset(-d); }
	constexpr Rect offset(int dx, int dy) const { return {x + dx, y + dy, w, h}; }
	constexpr Rect centered(int cw, int ch) const { return {x + (w - cw) / 2, y + (h - ch) / 2, cw, ch}; }
	Rect intersect(const Rect &o) const
	{
		int l = max(x, o.x), t = max(y, o.y), r = min(right(), o.right()), b = min(bottom(), o.bottom());
		return r > l && b > t ? Rect{l, t, r - l, b - t} : Rect{};
	}
	Rect unite(const Rect &o) const
	{
		if (empty())
			return o;
		if (o.empty())
			return *this;
		int l = min(x, o.x), t = min(y, o.y);
		return {l, t, max(right(), o.right()) - l, max(bottom(), o.bottom()) - t};
	}
	bool operator==(const Rect &o) const { return x == o.x && y == o.y && w == o.w && h == o.h; }
};

using Color = uint32_t;

constexpr Color rgb(uint32_t hex) { return 0xFF000000u | (hex & 0xFFFFFFu); }
constexpr Color rgba(uint8_t r, uint8_t g, uint8_t b, uint8_t a) { return (uint32_t)a << 24 | (uint32_t)r << 16 | (uint32_t)g << 8 | b; }
constexpr uint8_t alpha(Color c) { return c >> 24; }
constexpr Color with_alpha(Color c, uint8_t a) { return (c & 0xFFFFFFu) | (uint32_t)a << 24; }
Color mix(Color a, Color b, int t255);
Color lighten(Color c, int t255);
Color darken(Color c, int t255);
int luma(Color c);
Color parse_color(const char *s, Color fallback);

uint64_t now_ms();
void sleep_ms(uint64_t ms);
Str read_file(const char *path, bool *ok = nullptr);
Vec<uint8_t> read_bytes(const char *path, bool *ok = nullptr);

struct KeyValue {
	Str key;
	Str value;
};
Vec<KeyValue> parse_config(const char *text);

}

#endif
